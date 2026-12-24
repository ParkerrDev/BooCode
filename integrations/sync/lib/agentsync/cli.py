"""agent-sync's commands. The work is in the other modules; this reads the
command line, holds the lock, and prints what happened."""

from __future__ import annotations

import fcntl
import getpass
import json
import os
import sys
import time
from pathlib import Path

from . import credentials, hub, install, instructions, mcp, oauth, publish, vault
from .core import (DATA_DIR, HUB, SECRETS_FILE, Report, SyncError, load_machine,
                   load_state, read_json, save_state, write_json)

USAGE = """BooCode's sync: the same skills, MCP servers and rules for every agent, on every machine

  boocode sync now               bring this machine and the hub into step, both ways
  boocode sync status            what the last run did, and what it could not
  boocode sync login SERVER      sign in once for the enrolled machines and harnesses
  boocode sync auth status       list shared MCP credentials by name and login state
  boocode sync auth rekey        encrypt existing credentials for the pinned recipient list
  boocode sync lazy on|off       start MCP servers when they are used, or with every agent
  boocode sync logout NAME       clear a shared key or OAuth login
  boocode sync secret set NAME   share a configured MCP API key (read from stdin)
  boocode sync secret list       the names of the secrets kept here
"""


def sync() -> int:
    machine = load_machine()
    report = Report()
    state = load_state()
    hub.ensure_clone(machine)
    hub.commit_local(machine, report)
    reached = hub.fetch_all(machine, report)
    for name in reached:
        hub.merge_from(name, report)
    if not install.hub_has_content():
        seed = os.environ.get("OMARCHYCODE_SYNC_SEED")
        if not seed:
            raise SyncError("no skills.json in the hub. Set OMARCHYCODE_SYNC_SEED to a trusted manifest folder to start it")
        hub.seed(Path(seed))
        report.did("started the hub from your manifests")
    publish.publish_all(machine, report)
    rules_ready = instructions.import_edits(machine, state, report)
    hub.commit_local(machine, report)
    hub.push_all(reached, report)
    install.place_projects(machine, state, report)
    install.link_skills(machine, state, report)
    install.place_files(machine, report)
    if rules_ready:
        instructions.write_targets(machine, state, report)
    install.link_app_homes(report)
    try:
        credentials.sync(report)
    except SyncError as error:
        report.problem(f"credential sync: {error}")
    mcp.register_all(machine, state, report)
    state["last"] = {"at": time.strftime("%Y-%m-%d %H:%M:%S"), "reached": reached,
                     "done": report.done, "problems": report.problems}
    save_state(state)
    show(report, reached)
    return 0


def show(report: Report, reached: list[str]) -> None:
    for line in report.done:
        print(f"  {line}")
    for line in report.problems:
        print(f"  ! {line}")
    print(f"sync: in step with {', '.join(reached) or 'nothing (no remote answered)'}"
          + (f"; {len(report.problems)} thing(s) to look at" if report.problems else ""))


def status(as_json: bool = False) -> int:
    last = load_state().get("last")
    if as_json:
        print(json.dumps({"last": last, "lazy": mcp.starts_lazily()}))
        return 0
    if not last:
        print("The sync has not run here yet: boocode sync now")
        return 0
    print(f"last run {last['at']}, in step with {', '.join(last['reached']) or 'nothing'}")
    for line in last.get("problems", []):
        print(f"  ! {line}")
    print(f"hub clone: {HUB}")
    return 0


def secret(args: list[str]) -> int:
    keys = read_json(SECRETS_FILE, {})
    if args[:1] == ["list"]:
        print("\n".join(sorted(keys)) or "no secrets here")
        return 0
    if len(args) != 2 or args[0] != "set":
        print(USAGE, file=sys.stderr)
        return 2
    value = getpass.getpass(f"{args[1]}: ") if sys.stdin.isatty() else sys.stdin.read().strip()
    if not value:
        print("sync: nothing was given; nothing kept", file=sys.stderr)
        return 1
    if vault.enabled() and args[1] in credentials.names():
        credentials.set_key(args[1], value)
        print(f"shared {args[1]}")
        return 0
    keys[args[1]] = value
    SECRETS_FILE.parent.mkdir(parents=True, exist_ok=True)
    write_json(SECRETS_FILE, keys, mode=0o600)
    print(f"kept {args[1]} in {SECRETS_FILE}")
    return 0


def main(argv: list[str]) -> int:
    try:
        return dispatch(argv)
    except (SyncError, OSError) as error:
        print(f"sync: {error}", file=sys.stderr)
        return 1


def dispatch(argv: list[str]) -> int:
    command = argv[1] if len(argv) > 1 else ""
    if argv[1:] == ["auth", "status"]:
        credentials.status()
        return 0
    if argv[1:] == ["auth", "rekey"]:
        vault.rekey()
        return 0
    if len(argv) == 3 and command in ("login", "logout", "serve", "_access"):
        name = vault.credential_name(argv[2])
        if not vault.enabled():
            raise SyncError("this machine has not been enrolled for credential sync")
        if command == "login":
            credentials.login(name)
        elif command == "serve":
            oauth.serve(name)
        elif command == "_access":
            if sys.stdout.isatty():
                raise SyncError("the MCP transport requires a private output pipe")
            try:
                request = json.loads(sys.stdin.read(65536))
            except ValueError as error:
                raise SyncError("invalid MCP transport token request") from error
            if not isinstance(request, dict) or not isinstance(request.get("endpoint"), str):
                raise SyncError("missing MCP endpoint")
            print(json.dumps(oauth.access(name, request.get("rejected", ""), request["endpoint"])))
        else:
            if name in oauth.endpoints():
                vault.set_value("oauth-" + name, None)
            elif name in credentials.names():
                credentials.set_key(name, None)
            else:
                raise SyncError("unknown shared credential")
            print(f"cleared shared {name} credential")
        return 0
    if command == "lazy" and argv[2:] in (["on"], ["off"]):
        mcp.start_lazily(argv[2] == "on")
        print("The next sync writes it into every agent's settings: boocode sync now")
        return 0
    if command not in {"sync", "status", "secret"}:
        print(USAGE, file=sys.stderr if command not in {"-h", "--help", "help"} else sys.stdout)
        return 0 if command in {"-h", "--help", "help"} else 2
    if command == "status":
        return status(argv[2:] == ["--json"])
    if command == "secret":
        return secret(argv[2:])
    DATA_DIR.mkdir(parents=True, exist_ok=True)
    with open(DATA_DIR / "run.lock", "w") as lock:
        try:
            fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
        except BlockingIOError:
            print("sync: another run is going on here; this one is left out")
            return 0
        try:
            return sync()
        except SyncError as error:
            print(f"sync: {error}", file=sys.stderr)
            return 1
