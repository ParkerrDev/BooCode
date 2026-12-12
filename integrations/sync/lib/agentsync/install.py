"""Installing what the hub has on this machine: each skill linked into every
agent's skills folder, each file put where it goes, and each project an MCP
server runs from copied into place and set up."""

from __future__ import annotations

import os
import time
from pathlib import Path
from typing import Any

from .core import (DATA_DIR, HUB, Machine, Report, SyncError, digest, expand,
                   manifest, run, write_text)
from .publish import CONTENT, mirror, remove

# Each agent's own skills folder. An agent that is not installed (its folder
# above the skills one is missing) is left alone.
SKILL_DIRS = {
    "claude": "~/.claude/skills",
    "codex": "~/.codex/skills",
    "opencode": "~/.config/opencode/skills",
    "grok": "~/.grok/skills",
    "cursor": "~/.cursor/skills",
    "pi": "~/.pi/agent/skills",
    "qwen": "~/.qwen/skills",
    "antigravity": "~/.gemini/config/skills",
}
# Apps that run an agent from a config folder of their own (T3 Code gives
# Antigravity one per account). Each listed entry there is made a symlink to
# the system's copy, so the agent reads the same rules, skills and MCP servers
# inside the app as outside it.
APP_HOMES = {
    "~/.t3/userdata/providers/antigravity/*/config": (
        "~/.gemini/config", ("AGENTS.md", "mcp_config.json", "hooks.json", "hooks", "plugins", "skills")),
}
PROJECT_MARK = ".agent-sync-project"
SETUP_TIMEOUT = 900


def present_skill_dirs() -> dict[str, Path]:
    found = {}
    for agent, folder in SKILL_DIRS.items():
        path = expand(folder)
        if path.parent.is_dir():
            found[agent] = path
    return found


def skill_source(name: str, entry: dict[str, Any], machine: Machine) -> Path | None:
    """Where the skill is on this machine, or None if it is not for here."""
    allowed = entry.get("machines")
    if isinstance(allowed, list) and machine.name not in allowed:
        return None
    if "each" in entry:
        own = entry["each"].get(machine.name)
        return expand(own) if own else None
    if entry.get("owner") == machine.name:
        return expand(entry["path"])
    published = CONTENT / "skills" / name
    return published if published.is_dir() else None


def link_skills(machine: Machine, state: dict[str, Any], report: Report) -> None:
    """Link every skill into every agent here, and take away the links an
    earlier run made for skills that are no longer listed."""
    made: dict[str, str] = dict(state.get("links", {}))
    wanted: dict[str, str] = {}
    folders = present_skill_dirs()
    for name, entry in manifest("skills").items():
        source = skill_source(name, entry, machine) if isinstance(entry, dict) else None
        if source is None or not (source / "SKILL.md").is_file():
            continue
        for folder in folders.values():
            dest = folder / name
            wanted[str(dest)] = str(source)
            place_link(dest, source, made, report)
    for dest, source in list(made.items()):
        if dest not in wanted:
            path = Path(dest)
            if path.is_symlink() and os.readlink(path) == source:
                path.unlink()
                report.did(f"unlinked {dest}")
            made.pop(dest)
    state["links"] = {d: s for d, s in made.items() if d in wanted}


def place_link(dest: Path, source: Path, made: dict[str, str], report: Report) -> None:
    """One skill into one agent's folder. What was there, if it is not the
    same skill, is moved aside rather than lost."""
    if dest.exists() or dest.is_symlink():
        if os.path.realpath(dest) == os.path.realpath(source):
            if dest.is_symlink():
                made[str(dest)] = os.readlink(dest)
            return
        if not (dest.is_symlink() and made.get(str(dest)) == os.readlink(dest)):
            aside = DATA_DIR / "displaced" / dest.parent.parent.name / f"{dest.name}-{time.strftime('%Y%m%d-%H%M%S')}"
            aside.parent.mkdir(parents=True, exist_ok=True)
            os.replace(dest, aside)
            report.did(f"moved what was at {dest} to {aside}")
        else:
            dest.unlink()
    dest.parent.mkdir(parents=True, exist_ok=True)
    dest.symlink_to(source)
    made[str(dest)] = str(source)
    report.did(f"linked {dest}")


def link_app_homes(report: Report) -> None:
    """Every app's own agent config folder pointed at the system's files."""
    for pattern, (system, names) in APP_HOMES.items():
        home = Path.home()
        relative = str(expand(pattern).relative_to(home))
        for folder in sorted(home.glob(relative)):
            if not folder.is_dir():
                continue
            for name in names:
                source = expand(system) / name
                if source.exists():
                    place_link(folder / name, source, {}, report)


def place_files(machine: Machine, report: Report) -> None:
    """Each published file, written where this machine keeps it."""
    for name, entry in manifest("files").items():
        to = entry.get("to", {}).get(machine.name) if isinstance(entry, dict) else None
        source = CONTENT / "files" / name
        if not to or entry.get("owner") == machine.name or not source.is_file():
            continue
        if write_text(expand(to), source.read_text()):
            report.did(f"wrote {to} from {entry.get('owner')}'s {name}")


def place_projects(machine: Machine, state: dict[str, Any], report: Report) -> None:
    """Each project here: the owner's own folder, or a copy of the published
    one that is kept in step and set up when what it needs changes."""
    setups: dict[str, str] = dict(state.get("setups", {}))
    for name, entry in manifest("projects").items():
        if not isinstance(entry, dict):
            continue
        if entry.get("owner") == machine.name:
            machine.projects[name] = str(expand(entry["path"]))
            continue
        allowed = entry.get("machines")
        if isinstance(allowed, list) and machine.name not in allowed:
            continue
        place = expand(entry.get("place", {}).get(machine.name, entry["path"]))
        try:
            copy_project(name, entry, place, report)
            setup_project(name, entry, place, machine, setups, report)
        except SyncError as error:
            report.problem(f"project {name}: {error}")
            continue
        machine.projects[name] = str(place)
    state["setups"] = setups


def copy_project(name: str, entry: dict[str, Any], place: Path, report: Report) -> None:
    source = CONTENT / "projects" / name
    if not source.is_dir():
        raise SyncError("not published yet")
    if place.exists() and any(place.iterdir()) and not (place / PROJECT_MARK).exists():
        raise SyncError(f"{place} is there and is not agent-sync's copy; left alone")
    keep = set(entry.get("keep", [])) | {PROJECT_MARK}
    count = mirror(source, place, set(), keep)
    (place / PROJECT_MARK).write_text(f"A copy of {entry.get('owner')}'s {name}, kept by agent-sync.\n"
                                      "Changes made here are replaced: make them there.\n")
    if count:
        report.did(f"project {name}: {count} file(s) brought to {place}")


def setup_project(name: str, entry: dict[str, Any], place: Path, machine: Machine,
                  setups: dict[str, str], report: Report) -> None:
    """Run the project's setup when the files it reads have changed."""
    steps = entry.get("setup", {}).get(machine.os)
    if not steps:
        return
    inputs = "".join((place / f).read_text() for f in entry.get("setup_inputs", [])
                     if (place / f).is_file())
    stamp = digest(inputs + repr(steps))
    if setups.get(name) == stamp:
        return
    for step in steps:
        run([os.path.expanduser(part) for part in step], cwd=place, timeout=SETUP_TIMEOUT)
    setups[name] = stamp
    report.did(f"project {name}: set up")


def hub_has_content() -> bool:
    return (HUB / "skills.json").is_file()
