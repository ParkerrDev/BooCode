"""agent-sync's commands. The work is in the other modules; this reads the
command line, holds the lock, and prints what happened."""

from __future__ import annotations

import fcntl
import os
import sys
import time
from pathlib import Path

from . import hub, install, instructions, mcp, publish
from .core import DATA_DIR, HUB, Report, SyncError, load_machine, load_state, save_state

USAGE = """omarchycode tool sync status    show the last synchronization report
omarchycode tool sync apply      synchronize with the configured trusted hub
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
            raise SyncError("no skills.json in the hub. Set OMARCHYCODE_SYNC_SEED to a trusted manifest folder to initialize it")
        hub.seed(Path(seed))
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
    print("Hubs reached:", ", ".join(reached) or "none")
    if report.problems:
        print(f"Conflicts or unavailable resources: {len(report.problems)}")


def status() -> int:
    last = load_state().get("last")
    if not last:
        print("agent-sync has not run here yet: omarchycode tool sync apply")
        return 0
    print(f"Last sync attempt {last['at']}. Hubs reached: {', '.join(last['reached']) or 'none'}")
    for line in last.get("problems", []):
        print(f"  ! {line}")
    print(f"hub clone: {HUB}")
    return 0


def main(argv: list[str]) -> int:
    try:
        return dispatch(argv)
    except (SyncError, OSError) as error:
        print(f"agent-sync: {error}", file=sys.stderr)
        return 1


def dispatch(argv: list[str]) -> int:
    command = argv[1] if len(argv) > 1 else ""
    if command not in {"sync", "status"} or len(argv) > 2:
        print(USAGE, file=sys.stderr if command not in {"-h", "--help", "help"} else sys.stdout)
        return 0 if command in {"-h", "--help", "help"} else 2
    if command == "status":
        return status()
    DATA_DIR.mkdir(parents=True, exist_ok=True)
    with open(DATA_DIR / "run.lock", "w") as lock:
        try:
            fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
        except BlockingIOError:
            print("agent-sync: another run is going on here; this one is left out")
            return 0
        return sync()
