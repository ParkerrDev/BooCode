"""One OAuth grant per MCP endpoint, usable and refreshable from any enrolled host."""

from __future__ import annotations

import hashlib
import json
import os
import shutil
import subprocess
import sys
import tempfile
import time
import uuid
from pathlib import Path

from . import vault
from .core import CONFIG_DIR, HOME, SyncError, manifest, read_json, write_json
from .mcp import which

ROOT = Path(__file__).resolve().parents[2]
BRIDGE = ROOT / "bridge"
PROGRAM = ROOT / "agent-sync"


class RejectedGrant(SyncError):
    """The issuer definitively declined a client or its refresh token."""


def endpoints():
    return {name: entry["any"]["url"] for name, entry in manifest("mcp").items()
            if isinstance(entry, dict) and entry.get("shared_oauth") is True}


def node():
    command = which("node")
    if not command or not (BRIDGE / "node_modules/@modelcontextprotocol/sdk").is_dir():
        raise SyncError("install the MCP bridge with npm ci --prefix bridge")
    return command


def read_grant(folder, url):
    # mcp-remote keys its per-URL files this way when no header or resource override is used.
    prefix = hashlib.md5(url.encode(), usedforsecurity=False).hexdigest()
    path = folder / "mcp-remote-v1"
    tokens = read_json(path / (prefix + "_tokens.json"), {})
    client = read_json(path / (prefix + "_client_info.json"), {})
    if not tokens.get("access_token") or not client.get("client_id"):
        return None
    return {"url": url, "tokens": tokens, "client": client}


def claude_grant(url):
    entries = read_json(HOME / ".claude/.credentials.json", {}).get("mcpOAuth", {})
    candidates = [v for v in entries.values() if isinstance(v, dict) and v.get("serverUrl") == url
                  and all(v.get(k) for k in ("clientId", "accessToken", "issuer", "refreshToken"))]
    if not candidates:
        return None
    item = max(candidates, key=lambda v: v.get("expiresAt") or 0)
    client = {"client_id": item["clientId"], "issuer": item["issuer"]}
    if item.get("clientSecret"):
        client["client_secret"] = item["clientSecret"]
    tokens = {"access_token": item["accessToken"], "refresh_token": item["refreshToken"],
              "issuer": item["issuer"], "expires_at": item.get("expiresAt")}
    return {"url": url, "tokens": tokens, "client": client}


def login(name):
    url = endpoints().get(name)
    if not url or not vault.enabled():
        raise SyncError(f"{name} is not configured for shared OAuth")
    # Keep a completed interactive grant until publication succeeds, even after an outage.
    root = CONFIG_DIR / "oauth-login" / name
    root.mkdir(parents=True, mode=0o700, exist_ok=True)
    folder = Path(tempfile.mkdtemp(dir=root))
    client = BRIDGE / "node_modules/mcp-remote/dist/client.js"
    done = subprocess.run([node(), str(client), url, "--auth-timeout", "300"],
                          env={**os.environ, "MCP_REMOTE_CONFIG_DIR": str(folder)})
    if done.returncode:
        raise SyncError(f"{name} sign-in did not complete")
    grant = read_grant(folder, url)
    if not grant:
        raise SyncError(f"{name} did not issue a portable OAuth grant")
    vault.set_value("oauth-" + name, grant)
    shutil.rmtree(folder)
    print(f"{name} login shared")


def usable(grant, rejected):
    tokens = grant.get("tokens", {})
    token = tokens.get("access_token")
    expiry = tokens.get("expires_at")
    if not token or token == rejected or (expiry is not None and expiry <= time.time() * 1000 + 30000):
        return None
    # Recheck records without a provider-supplied expiry periodically.
    return {"access_token": token, "expires_at": expiry or (time.time() + 300) * 1000}


def check_grant(record, name, url):
    grant = record.get("value") or {}
    if grant.get("url") != url or not grant.get("tokens", {}).get("access_token"):
        raise SyncError(f"sign in once with agent-sync login {name}")
    return grant


def refresh(name, grant):
    if not grant["tokens"].get("refresh_token"):
        raise SyncError(f"the grant has expired; use agent-sync login {name}")
    result = vault.pipe([node(), str(BRIDGE / "mcp.mjs"), "refresh"], json.dumps(grant).encode(),
                        check=False, timeout=35)
    if result.returncode:
        if result.stderr.strip() in (b"invalid_grant", b"invalid_client"):
            raise RejectedGrant(f"{name} rejected its saved grant; sign in with agent-sync login {name}")
        raise SyncError(f"{name} could not renew its grant; use agent-sync login {name} if it was revoked")
    tokens = json.loads(result.stdout)
    if not tokens.get("access_token"):
        raise SyncError("OAuth refresh returned no access token")
    tokens["issuer"] = grant["tokens"]["issuer"]
    if tokens.get("expires_in"):
        tokens["expires_at"] = int((time.time() + tokens["expires_in"]) * 1000)
    return {**grant, "tokens": tokens}


def access(name, rejected="", endpoint=None):
    url = endpoints().get(name)
    if not url or not vault.enabled():
        raise SyncError("unknown shared OAuth service")
    if endpoint is not None and endpoint != url:
        raise SyncError("configured MCP endpoint changed; restart this session")
    key = "oauth-" + name
    with vault.locked():
        _, record = vault.read(key)
        if (record.get("value") or {}).get("url") == url:
            available = usable(record["value"], rejected)
            if available:
                return available
        deadline = time.monotonic() + 100
        while time.monotonic() < deadline:
            vault.fetch()
            oid, record = vault.read(key)
            grant = check_grant(record, name, url)
            pending = CONFIG_DIR / "renewals" / (key + ".json")
            recovery = read_json(pending, {})
            if recovery and recovery.get("lease") == oid:
                if vault.replace(key, oid, {"value": recovery["value"]}):
                    pending.unlink(missing_ok=True)
                    continue
            available = usable(grant, rejected)
            if available:
                return available
            if record.get("until", 0) > time.time():
                time.sleep(1)
                continue
            claim = vault.replace(key, oid, {"value": grant, "until": time.time() + 90,
                                              "lease": uuid.uuid4().hex})
            if not claim:
                continue
            try:
                updated = refresh(name, grant)
            except RejectedGrant:
                vault.replace(key, claim, {"value": None, "reason": "rejected"})
                raise
            write_json(pending, {"lease": claim, "value": updated}, mode=0o600)
            if vault.replace(key, claim, {"value": updated}):
                pending.unlink(missing_ok=True)
                return {"access_token": updated["tokens"]["access_token"],
                        "expires_at": updated["tokens"].get("expires_at", (time.time() + 300) * 1000)}
        raise SyncError(f"{name} refresh is busy; retry shortly")


def serve(name):
    url = endpoints().get(name)
    if not url:
        raise SyncError("unknown shared OAuth service")
    command = node()
    os.execv(command, [command, str(BRIDGE / "mcp.mjs"), name, url, sys.executable, str(PROGRAM)])
