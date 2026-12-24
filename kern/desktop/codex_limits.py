"""Host boundary for explicit, read-only Codex quota requests."""
from concurrent.futures import CancelledError, ThreadPoolExecutor
from dataclasses import dataclass, field
from enum import IntEnum
import json
import os
from pathlib import Path
from queue import Empty, SimpleQueue
import stat
import subprocess
from threading import Event
import time

from host import HERE

CHANGED = "Account settings changed. Press Ctrl+R to reload."


class State(IntEnum):
    UNLINKED = 0
    READING = 1
    READY = 2
    SIGNED_OUT = 3
    OTHER = 4
    UNAVAILABLE = 5
    FAILED = 6
    TIMEOUT = 7
    MOVED = 8


@dataclass(frozen=True)
class Link:
    number: int
    version: int
    name: str
    enabled: int
    home: str | None = field(repr=False)
    state: int


def split_profiles(data):
    private, _, public = data.partition(b"\n")
    if not public.startswith(b"id version name command enabled supported lean\n"):
        raise ValueError("Invalid profile list.")
    return private, public


def profiles(private):
    records = json.loads(private)
    if not isinstance(records, list) or len(records) > 64:
        raise ValueError("Invalid Codex profile list.")
    rows = []
    for number, version, name, enabled, home, state in records:
        if (not isinstance(name, str) or not name or enabled not in (0, 1)
                or state not in (0, 1, 8) or (state == 0) != (home is None)
                or home is not None and not isinstance(home, str)):
            raise ValueError("Invalid Codex profile.")
        rows.append(Link(number, version, name, enabled, home, state))
    return tuple(rows)


def identity(value, root):
    # Rust's account importer confines linked directories to the user's home.
    path = Path(value)
    if (not path.is_absolute() or not path.is_relative_to(root) or path == root
            or str(path.resolve(strict=True)) != str(value)):
        raise ValueError("Choose a folder inside your home without shortcuts.")
    info = path.stat()
    if (not stat.S_ISDIR(info.st_mode) or info.st_uid != os.getuid()
            or info.st_mode & 0o022):
        raise ValueError("Choose a personal directory writable only by you.")
    return info.st_dev, info.st_ino


def fingerprint(path):
    info = path.stat()
    if not stat.S_ISREG(info.st_mode) or not os.access(path, os.X_OK):
        raise ValueError("Choose an executable Codex program.")
    return info.st_dev, info.st_ino, info.st_size, info.st_mtime_ns


class Live:
    """Pin trusted workspace links on first open. Later additions require the chooser."""
    def __init__(self, program, *, home=None, timeout_ms=20000):
        if not program.is_absolute():
            raise ValueError("Supply an absolute Codex executable for Usage limits.")
        self.program = program.resolve(strict=True)
        self.file = fingerprint(self.program)
        self.root = (home or Path.home()).resolve(strict=True)
        self.homes = {}
        self.initial = True
        self.timeout = timeout_ms
        self.pool = ThreadPoolExecutor(max_workers=1, thread_name_prefix="limits")

    def state(self, row):
        if row.home is None:
            return State.UNLINKED
        try:
            current = identity(row.home, self.root)
            if self.initial:
                self.homes[row.name] = (row.home, current)
            if self.homes.get(row.name) != (row.home, current) or fingerprint(self.program) != self.file:
                return State.MOVED
        except (ValueError, OSError, RuntimeError):
            return State.MOVED
        return State(row.state)

    def close(self):
        self.pool.shutdown(wait=True, cancel_futures=True)


def request(live, row, cancel):
    # No inherited provider settings. The native reader sends display fields
    # only. Its watchdog owns the app-server group even if the host disappears.
    cmd = [HERE/"build/limits-live", row.name, str(row.enabled), live.program, str(live.timeout)]
    with subprocess.Popen(cmd, env={"CODEX_HOME": row.home}, cwd="/", stdin=subprocess.PIPE,
                          stdout=subprocess.PIPE, stderr=subprocess.DEVNULL) as child:
        while child.poll() is None:
            if cancel.wait(0.025):
                child.stdin.close()
                child.wait(timeout=22)
                raise CancelledError()
        data = child.stdout.read(4097)
    if child.returncode == 0 and 0 < len(data) <= 4096:
        return State.READY, data
    return {10: State.SIGNED_OUT, 11: State.OTHER, 13: State.FAILED,
            15: State.TIMEOUT}.get(child.returncode, State.UNAVAILABLE), b""


class Batch:
    """One cancellable read per linked home, outside the UI and delivery workers."""
    def __init__(self, live, lookup):
        self.live, self.lookup = live, lookup
        self.plan, _ = split_profiles(lookup())
        self.rows = profiles(self.plan)
        self.stop = Event()
        self.future = None
        self.updates = SimpleQueue()
        self.next_check = None
        self.results = [(live.state(row), b"") for row in self.rows]
        live.initial = False

    def start(self):
        if any(s == State.READING for s, _ in self.results):
            self.future = self.live.pool.submit(self._read)

    def ready(self):
        if self.stop.is_set():
            return False
        if self.future:
            return self.future.done() or not self.updates.empty()
        return self.next_check is not None and time.monotonic() >= self.next_check

    def validate(self):
        plan, public = split_profiles(self.lookup())
        if self.plan != plan:
            raise ValueError(CHANGED)
        return public

    def _read(self):
        values = list(self.results)
        for i, row in enumerate(self.rows):
            if self.stop.is_set():
                raise CancelledError()
            if values[i][0] != State.READING:
                continue
            self.validate()
            if self.live.state(row) != State.READING:
                raise ValueError(CHANGED)
            try:
                values[i] = request(self.live, row, self.stop)
            except (OSError, subprocess.SubprocessError):
                values[i] = (State.UNAVAILABLE, b"")
            self.updates.put((i, values[i]))
        return values

    def finish(self):
        if self.future.done():
            future, self.future = self.future, None
            self.results = future.result()
            self.next_check = time.monotonic() + 300
        else:
            # At most one update per row. Leave slower accounts in progress.
            for _ in self.rows:
                try:
                    index, value = self.updates.get_nowait()
                except Empty:
                    break
                self.results[index] = value
        self.validate()
        for row, (state, _) in zip(self.rows, self.results, strict=True):
            if state not in (State.UNLINKED, State.MOVED) and self.live.state(row) != State.READING:
                raise ValueError(CHANGED)
