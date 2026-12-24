"""What every part of agent-sync shares: where things are, this machine, the
manifests in the hub, and running a program with a time limit."""

from __future__ import annotations

import hashlib
import json
import os
import platform
import subprocess
import tempfile
from dataclasses import dataclass, field
from pathlib import Path
from typing import Any

HOME = Path.home()
CONFIG_DIR = HOME / ".config" / "agent-sync"
DATA_DIR = HOME / ".local" / "share" / "agent-sync"
HUB = DATA_DIR / "hub"
STATE_FILE = DATA_DIR / "state.json"
SECRETS_FILE = CONFIG_DIR / "secrets.json"
MACHINE_FILE = CONFIG_DIR / "config.json"
PREFERENCES_FILE = CONFIG_DIR / "preferences.json"

# Each program is given at most this long, so that a timer's run always ends.
TIMEOUT = 120


class SyncError(Exception):
    """Something agent-sync could not do, said in words for the person."""


def this_os() -> str:
    """'linux' or 'macos': the names the manifests use."""
    return "macos" if platform.system() == "Darwin" else "linux"


def expand(path: str, machine: "Machine | None" = None) -> Path:
    """A manifest's path on this machine: ~ is this home, {project:NAME} the
    folder that project has here."""
    text = path
    if machine is not None and "{project:" in text:
        text = machine.fill_projects(text)
    return Path(os.path.expanduser(text))


def run(args: list[str], cwd: Path | None = None, check: bool = True,
        timeout: int = TIMEOUT, env: dict[str, str] | None = None,
        stdin: str | None = None) -> subprocess.CompletedProcess[str]:
    """Run a program, never longer than the time given, and never with a
    display: a program that wants to open a browser fails here instead."""
    full_env = dict(os.environ)
    for name in ("DISPLAY", "WAYLAND_DISPLAY", "BROWSER"):
        full_env.pop(name, None)
    if env:
        full_env.update(env)
    try:
        done = subprocess.run(args, cwd=cwd, capture_output=True, text=True,
                              timeout=timeout, env=full_env, input=stdin,
                              check=False)
    except FileNotFoundError as error:
        raise SyncError(f"{args[0]} is not installed") from error
    except subprocess.TimeoutExpired as error:
        raise SyncError(f"{args[0]} took longer than {timeout}s") from error
    if check and done.returncode != 0:
        said = (done.stderr or done.stdout).strip().splitlines()[-3:]
        raise SyncError(f"{' '.join(args[:3])} failed: {' / '.join(said)}")
    return done


def read_json(path: Path, default: Any) -> Any:
    """A JSON file, or the default when there is none."""
    try:
        return json.loads(path.read_text())
    except FileNotFoundError:
        return default
    except json.JSONDecodeError as error:
        raise SyncError(f"{path} is not valid JSON: {error}") from error


def write_text(path: Path, text: str, mode: int | None = None) -> bool:
    """Write a file whole (a new file, then a rename), only if it changes.
    Through a symlink, the file it points at is written. True if written."""
    target = path.resolve() if path.is_symlink() else path
    try:
        if target.read_text() == text:
            return False
    except (FileNotFoundError, UnicodeDecodeError):
        pass
    target.parent.mkdir(parents=True, exist_ok=True)
    if mode is None:
        mode = target.stat().st_mode & 0o777 if target.exists() else 0o600
    with tempfile.NamedTemporaryFile(mode="w", dir=target.parent, delete=False) as stream:
        temporary = Path(stream.name)
        try:
            stream.write(text)
            stream.flush()
            os.fsync(stream.fileno())
            temporary.chmod(mode)
            temporary.replace(target)
        finally:
            temporary.unlink(missing_ok=True)
    return True


def write_json(path: Path, value: Any, mode: int | None = None) -> bool:
    """A JSON file in the layout these agents write: two-space indents."""
    return write_text(path, json.dumps(value, indent=2) + "\n", mode)


def digest(text: str) -> str:
    """A short fingerprint of some text."""
    return hashlib.sha256(text.encode()).hexdigest()[:16]


@dataclass
class Machine:
    """This machine: its name in the manifests, its system, and the hub's
    remotes it reaches."""

    name: str
    os: str
    remotes: dict[str, str]
    projects: dict[str, str] = field(default_factory=dict)

    def fill_projects(self, text: str) -> str:
        """Put each {project:NAME} in a path or argument."""
        for name, where in self.projects.items():
            text = text.replace("{project:" + name + "}", where)
        return text


def load_machine() -> Machine:
    """This machine's settings, shared with the existing sync service."""
    settings = read_json(MACHINE_FILE, None)
    if not isinstance(settings, dict) or "machine" not in settings:
        raise SyncError(f"no {MACHINE_FILE}: configure a trusted sync hub first")
    machine = settings["machine"]
    if not isinstance(machine, str) or machine in ("", ".", "..") or "/" in machine:
        raise SyncError("invalid local machine name")
    remotes = settings.get("remotes", {})
    if not isinstance(remotes, dict) or any(not name or name.startswith("-") for name in remotes):
        raise SyncError(f"remotes in {MACHINE_FILE} is not a table")
    return Machine(name=str(settings["machine"]), os=this_os(),
                   remotes={str(k): str(v) for k, v in remotes.items()})


def manifest(name: str) -> dict[str, Any]:
    """One of the hub's manifests (skills, mcp, projects, files)."""
    value = read_json(HUB / f"{name}.json", {})
    if not isinstance(value, dict):
        raise SyncError(f"{name}.json in the hub is not a table")
    entries = {k: v for k, v in value.items() if not k.startswith("//")}
    if any(key in ("", ".", "..") or "/" in key or "\x00" in key for key in entries):
        raise SyncError(f"invalid name in {name}.json")
    return entries


def load_state() -> dict[str, Any]:
    """What earlier runs did here: what they linked, wrote and registered."""
    state = read_json(STATE_FILE, {})
    return state if isinstance(state, dict) else {}


def save_state(state: dict[str, Any]) -> None:
    write_json(STATE_FILE, state)


def secrets() -> dict[str, str]:
    """The private key-value cache used to render this machine's MCP configurations."""
    value = read_json(SECRETS_FILE, {})
    return {str(k): str(v) for k, v in value.items()} if isinstance(value, dict) else {}


@dataclass
class Report:
    """What a run did and what it could not do, for the person to read."""

    done: list[str] = field(default_factory=list)
    problems: list[str] = field(default_factory=list)

    def did(self, line: str) -> None:
        self.done.append(line)

    def problem(self, line: str) -> None:
        self.problems.append(line)
