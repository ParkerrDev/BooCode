"""The rules every agent reads first (CLAUDE.md, AGENTS.md): the same shared
rules on every machine, then a part for this machine alone. They can be
edited anywhere: in the hub, or in any agent's own file on any machine. An
edit made in an agent's file is read back into the hub on the next run, and
from there reaches the other agents and the other machine."""

from __future__ import annotations

import os
from pathlib import Path
from typing import Any

from .core import HUB, Machine, Report, digest, expand, write_text

SHARED = HUB / "instructions" / "shared.md"

# The one real file. Every agent's own file is a symlink to it, so an agent
# can never read rules that differ from another's.
CANONICAL = "~/.agents/AGENTS.md"
# Each agent's file of rules for every project. An agent that is not
# installed (its folder is missing) is left alone.
TARGETS = {
    "claude": "~/.claude/CLAUDE.md",
    "codex": "~/.codex/AGENTS.md",
    "opencode": "~/.config/opencode/AGENTS.md",
    "grok": "~/.grok/AGENTS.md",
    "pi": "~/.pi/agent/AGENTS.md",
    "qwen": "~/.qwen/AGENTS.md",
    "antigravity": "~/.gemini/config/AGENTS.md",
}
MARK_SHARED = ("<!-- agent-sync: the rules above are the same on every machine. Edit them "
               "here or anywhere and agent-sync carries the edit to the others. -->")
MARK_MACHINE = "<!-- agent-sync: what follows is for {name} alone. -->"


def machine_file(machine: Machine) -> Path:
    return HUB / "instructions" / f"{machine.name}.md"


def render(shared: str, own: str, machine: Machine) -> str:
    return (shared.rstrip() + "\n\n" + MARK_SHARED + "\n" +
            MARK_MACHINE.format(name=machine.name) + "\n\n" + own.strip() + "\n")


def parse(text: str, machine: Machine) -> tuple[str, str] | None:
    """The shared part and this machine's part of an agent's file, if it is
    still in agent-sync's layout."""
    mark = MARK_MACHINE.format(name=machine.name)
    if MARK_SHARED not in text or mark not in text:
        return None
    shared, rest = text.split(MARK_SHARED, 1)
    own = rest.split(mark, 1)[1]
    return shared.rstrip() + "\n", own.strip() + "\n"


def present_targets() -> dict[str, Path]:
    found = {}
    for agent, file in TARGETS.items():
        path = expand(file)
        if path.parent.is_dir():
            found[agent] = path
    return found


def import_edits(machine: Machine, state: dict[str, Any], report: Report) -> bool:
    """Read back into the hub an edit made in an agent's file since the last
    run wrote it. The most recently changed file wins if several were."""
    written: dict[str, str] = state.get("instructions", {})
    edited = []
    for agent, path in present_targets().items():
        if not path.is_file():
            continue
        text = path.read_text()
        if str(path) in written and written[str(path)] != digest(text):
            parts = parse(text, machine)
            if parts is None:
                report.problem(f"{path} was edited outside agent-sync's layout; "
                               "kept as it is and not read back")
                return False
            edited.append((path.stat().st_mtime, path, parts))
    if not edited:
        return True
    _, path, (shared, own) = max(edited)
    write_text(SHARED, shared)
    write_text(machine_file(machine), own)
    report.did(f"read the edit in {path} back into the hub")
    return True


def write_targets(machine: Machine, state: dict[str, Any], report: Report) -> None:
    """The canonical file, from the shared rules and this machine's part, and
    each agent's file a symlink to it. A real file found in an agent's place
    is kept once as a backup before the link replaces it."""
    if not SHARED.is_file():
        return
    own = machine_file(machine).read_text() if machine_file(machine).is_file() else ""
    text = render(SHARED.read_text(), own, machine)
    written: dict[str, str] = dict(state.get("instructions", {}))
    canonical = expand(CANONICAL)
    if canonical.is_symlink():
        report.problem(f"{canonical} must be a real file. No instruction links were changed")
        return
    if canonical.is_file() and not written and canonical.read_text() != text:
        backup = canonical.with_name(canonical.name + ".before-agent-sync")
        if backup.exists() or backup.is_symlink():
            report.problem(f"{backup} already exists. Original instructions kept")
            return
        backup.write_text(canonical.read_text())
    if write_text(canonical, text):
        report.did(f"wrote {canonical}")
    for agent, path in present_targets().items():
        link_target(path, canonical, written, report)
        written[str(path)] = digest(text)
    state["instructions"] = written


def link_target(path: Path, canonical: Path, written: dict[str, str], report: Report) -> None:
    """One agent's file made a direct symlink to the canonical one."""
    if path.is_symlink() and os.readlink(path) == str(canonical):
        return
    if path.is_file() and not path.is_symlink() and str(path) not in written:
        backup = path.with_name(path.name + ".before-agent-sync")
        if not backup.exists():
            backup.write_text(path.read_text())
            report.did(f"kept the old {path} as {backup}")
    if path.is_symlink() or path.exists():
        path.unlink()
    path.symlink_to(canonical)
    report.did(f"linked {path} to {canonical}")
