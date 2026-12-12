"""Publishing: the machine that owns a skill, a project or a file copies it into
the hub, so that the others can have it. Nothing else ever writes there."""

from __future__ import annotations

import filecmp
import os
import shutil
from pathlib import Path
from typing import Any

from .core import HUB, Machine, Report, SyncError, expand, manifest

CONTENT = HUB / "content"
MAX_FILES = 5000
MAX_BYTES = 200 * 1024 * 1024
ALWAYS_LEFT_OUT = {".git", "node_modules", ".venv", "__pycache__", "target",
                   ".pytest_cache", ".DS_Store", ".agent-sync-project"}


def listing(source: Path, exclude: set[str]) -> list[Path]:
    """Every file under a folder, relative to it, symlinked files followed and
    symlinked folders left alone (so a loop cannot run forever), bounded."""
    found: list[Path] = []
    total = 0
    for folder, dirs, files in os.walk(source):
        dirs[:] = sorted(d for d in dirs if d not in exclude and d not in ALWAYS_LEFT_OUT
                         and not os.path.islink(os.path.join(folder, d)))
        for name in sorted(files):
            if name in exclude or name in ALWAYS_LEFT_OUT:
                continue
            path = Path(folder) / name
            if not path.is_file():
                continue
            total += path.stat().st_size
            found.append(path.relative_to(source))
            if len(found) > MAX_FILES or total > MAX_BYTES:
                raise SyncError(f"{source} is too big to carry (over {MAX_FILES} "
                                f"files or {MAX_BYTES // 2**20} MB)")
    return found


def mirror(source: Path, target: Path, exclude: set[str], keep: set[str] = frozenset()) -> int:
    """Make target hold exactly what source does. Names in keep are left alone
    in the target (a project's own .venv on another machine). Returns how
    many files changed."""
    if not source.is_dir():
        raise SyncError(f"{source} is not there")
    wanted = listing(source, exclude)
    changed = 0
    for relative in wanted:
        to = target / relative
        if to.is_file() and not to.is_symlink() and filecmp.cmp(source / relative, to, shallow=False):
            continue
        to.parent.mkdir(parents=True, exist_ok=True)
        if to.is_symlink() or to.is_dir():
            remove(to)
        shutil.copy2(source / relative, to)
        changed += 1
    return changed + prune(target, set(wanted), exclude | keep)


def prune(target: Path, wanted: set[Path], keep: set[str]) -> int:
    """Take out of target what is no longer in the source."""
    if not target.is_dir():
        return 0
    removed = 0
    for path in listing(target, keep):
        if path not in wanted:
            (target / path).unlink()
            removed += 1
    for folder, dirs, _ in os.walk(target, topdown=False):
        for name in dirs:
            path = Path(folder) / name
            if name not in keep and path.is_dir() and not path.is_symlink() and not any(path.iterdir()):
                path.rmdir()
    return removed


def remove(path: Path) -> None:
    if path.is_dir() and not path.is_symlink():
        shutil.rmtree(path)
    else:
        path.unlink()


def owned(entries: dict[str, Any], machine: Machine) -> dict[str, dict[str, Any]]:
    """The entries of a manifest that this machine owns."""
    return {name: entry for name, entry in entries.items()
            if isinstance(entry, dict) and entry.get("owner") == machine.name}


def publish_all(machine: Machine, report: Report) -> None:
    """Copy into the hub every skill, project and file this machine owns."""
    for kind in ("skills", "projects"):
        for name, entry in owned(manifest(kind), machine).items():
            exclude = set(entry.get("exclude", []))
            try:
                count = mirror(expand(entry["path"]), CONTENT / kind / name, exclude)
            except SyncError as error:
                report.problem(f"{kind[:-1]} {name} not published: {error}")
                continue
            if count:
                report.did(f"published {kind[:-1]} {name} ({count} file(s))")
    for name, entry in owned(manifest("files"), machine).items():
        source = expand(entry["path"])
        if not source.is_file():
            report.problem(f"file {name} not published: {source} is not there")
            continue
        target = CONTENT / "files" / name
        if target.is_file() and filecmp.cmp(source, target, shallow=False):
            continue
        target.parent.mkdir(parents=True, exist_ok=True)
        shutil.copy2(source, target)
        report.did(f"published file {name}")
