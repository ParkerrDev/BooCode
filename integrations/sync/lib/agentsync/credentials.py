"""Enroll and distribute only credentials referenced by the shared MCP manifest."""

from __future__ import annotations

import hashlib
import subprocess

from . import oauth, vault
from .core import CONFIG_DIR, HOME, SECRETS_FILE, SyncError, manifest, read_json, secrets, write_json
from .mcp import which


def names():
    found = set()
    for entry in manifest("mcp").values():
        if not isinstance(entry, dict):
            continue
        for platform in ("any", "linux", "macos"):
            spec = entry.get(platform, {})
            for mapping in ("optional_env_secrets", "optional_header_secrets"):
                found.update(spec.get(mapping, {}).values())
            for mapping in ("env", "headers"):
                found.update(v["secret"] for v in spec.get(mapping, {}).values()
                             if isinstance(v, dict) and set(v) == {"secret"})
    return found


def netlify_token():
    for path in (HOME / ".config/netlify/config.json", HOME / "Library/Preferences/netlify/config.json"):
        config = read_json(path, {})
        active = config.get("users", {}).get(config.get("userId"), {})
        token = active.get("auth", {}).get("token")
        if token:
            return token
    return None


def set_key(name, value):
    ref = "key-" + name
    vault.set_value(ref, value)
    with vault.locked():
        _, record = vault.read(ref)
        keys = secrets()
        if record.get("value"):
            keys[name] = record["value"]
        else:
            keys.pop(name, None)
        write_json(SECRETS_FILE, keys, mode=0o600)


def sync(report):
    if not vault.enabled():
        return
    with vault.locked():
        vault.fetch()
        local = secrets()
        native = netlify_token() if "netlify" in names() else None
        source_file = CONFIG_DIR / "login-imports.json"
        imports = read_json(source_file, {})
        for name in sorted(names()):
            ref = "key-" + name
            oid, record = vault.read(ref)
            candidate = local.get(name) if not oid else None
            stamp = hashlib.sha256(native.encode()).hexdigest() if name == "netlify" and native else None
            if stamp and (not oid or (name in imports and stamp != imports[name])):
                candidate = native
            if candidate and record.get("value") != candidate:
                if not vault.replace(ref, oid, {"value": candidate}):
                    _, record = vault.read(ref)
                else:
                    record = {"value": candidate}
                    report.did(f"shared credential {name}")
            if stamp:
                imports[name] = stamp
            if record.get("value"):
                local[name] = record["value"]
            elif oid:
                local.pop(name, None)
        write_json(SECRETS_FILE, local, mode=0o600)
        write_json(source_file, imports, mode=0o600)
        for name, url in oauth.endpoints().items():
            key = "oauth-" + name
            oid, _ = vault.read(key)
            if not oid:
                grant = oauth.read_grant(HOME / ".mcp-auth", url) or oauth.claude_grant(url)
                if grant and vault.replace(key, oid, {"value": grant}):
                    report.did(f"shared existing {name} login")


def status():
    if not vault.enabled():
        raise SyncError("credential sync is not enrolled on this machine")
    with vault.locked():
        vault.fetch()
        for name in sorted(names()):
            _, record = vault.read("key-" + name)
            print(f"{name}: " + ("shared" if record.get("value") else "needs key"))
        for name in sorted(oauth.endpoints()):
            _, record = vault.read("oauth-" + name)
            print(f"{name}: " + ("grant stored" if record.get("value") else "needs login"))


def login(name):
    if name != "netlify":
        oauth.login(name)
        return
    npx = which("npx") or "npx"
    result = subprocess.run([npx, "-y", "--package=netlify-cli", "netlify", "login"])
    token = netlify_token()
    if result.returncode or not token:
        raise SyncError("Netlify sign-in did not complete")
    set_key("netlify", token)
    print("netlify login shared")
