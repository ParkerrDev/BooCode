"""Encrypted per-credential Git refs. A compare-and-swap also fences OAuth refreshes."""

from __future__ import annotations

import contextlib
import fcntl
import json
import os
import re
import subprocess
import time
from pathlib import Path

from .core import CONFIG_DIR, DATA_DIR, HUB, MACHINE_FILE, SyncError, read_json
from .mcp import which

PREFIX = "refs/agent-sync/credentials/"
CACHE = "refs/agent-sync/credential-cache/"
IDENTITY = CONFIG_DIR / "identity.age"
RECIPIENTS = CONFIG_DIR / "recipients.txt"


def enabled():
    return RECIPIENTS.is_file()


def credential_name(name):
    if not re.fullmatch(r"[a-z0-9][a-z0-9_-]{0,100}", name):
        raise SyncError("invalid shared credential name")
    return name


def pipe(args, data=None, *, check=True, timeout=45):
    # Never include the command's input, output, or provider error body in a diagnostic.
    try:
        result = subprocess.run(args, input=data, capture_output=True, timeout=timeout,
                                env={**os.environ, "GIT_TERMINAL_PROMPT": "0",
                                     "GIT_SSH_COMMAND": "ssh -o BatchMode=yes -o ConnectTimeout=8"})
    except (OSError, subprocess.TimeoutExpired) as error:
        raise SyncError(f"{Path(args[0]).name} unavailable during credential sync") from error
    if check and result.returncode:
        raise SyncError(f"{Path(args[0]).name} credential operation failed ({result.returncode})")
    return result


def git(*args, data=None, check=True):
    return pipe(["git", "-C", str(HUB), *args], data, check=check)


def remote():
    config = read_json(MACHINE_FILE, {})
    name = config.get("credential_remote")
    if name not in config.get("remotes", {}) or not name:
        raise SyncError("set credential_remote to the common hub remote on every enrolled machine")
    return name


@contextlib.contextmanager
def locked():
    DATA_DIR.mkdir(parents=True, exist_ok=True)
    with (DATA_DIR / "credentials.lock").open("a") as stream:
        fcntl.flock(stream, fcntl.LOCK_EX)
        yield


def fetch():
    args = ("fetch", "--quiet", "--no-tags", "--no-write-fetch-head", remote(),
            "+" + PREFIX + "*:" + CACHE + "*")
    if git(*args, check=False).returncode:
        time.sleep(1)
        git(*args)


def read(name):
    ref = CACHE + credential_name(name)
    result = git("rev-parse", "--verify", "--quiet", ref, check=False)
    if result.returncode == 1:
        return "", {}
    if result.returncode:
        raise SyncError("could not read the local credential ref")
    oid = result.stdout.decode().strip()
    cipher = git("cat-file", "blob", oid).stdout
    age = which("age") or "age"
    clear = pipe([age, "-d", "-i", str(IDENTITY)], cipher).stdout
    try:
        obj = json.loads(clear)
    except ValueError as error:
        raise SyncError("could not decode encrypted credential") from error
    if not isinstance(obj, dict) or obj.get("name") != name:
        raise SyncError("encrypted credential does not match its ref")
    return oid, obj


def replace(name, expected, obj):
    """Atomically publish a new encrypted record if the previously read ref still holds."""
    name = credential_name(name)
    data = json.dumps({**obj, "name": name}).encode()
    age = which("age") or "age"
    cipher = pipe([age, "-a", "-R", str(RECIPIENTS)], data).stdout
    oid = git("hash-object", "-w", "--stdin", data=cipher).stdout.decode().strip()
    ref = PREFIX + name
    result = git("push", "--quiet", "--force-with-lease=" + ref + ":" + expected,
                 remote(), oid + ":" + ref, check=False)
    if result.returncode:
        # The peer may have won the race, or the SSH acknowledgement may have been lost.
        fetch()
        current, _ = read(name)
        if current == oid:
            return oid
        if current != expected:
            return None
        raise SyncError("could not publish the encrypted credential to the primary hub")
    git("update-ref", CACHE + name, oid)
    return oid


def set_value(name, value):
    with locked():
        fetch()
        oid, record = read(name)
        if oid and record.get("value") == value:
            return
        if not replace(name, oid, {"value": value}):
            raise SyncError(f"{name} was changed on another machine; try again")


def rekey():
    """Re-encrypt existing records after a change to the pinned recipients."""
    with locked():
        fetch()
        refs = git("for-each-ref", "--format=%(refname)", CACHE).stdout.decode().splitlines()
        for ref in refs:
            name = ref[len(CACHE):]
            oid, record = read(name)
            if record.get("until", 0) > time.time() or not replace(name, oid, {"value": record.get("value")}):
                raise SyncError(f"{name} is being renewed; retry rekey after renewal")
