"""Host boundary for explicit, read-only Codex quota requests."""
from concurrent.futures import CancelledError, ThreadPoolExecutor
from dataclasses import dataclass, field
from enum import IntEnum
from select import select
from struct import pack, unpack_from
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
    size = int.from_bytes(data[:4], "little")
    if not 8 <= size <= 1048576 or not data.startswith(
            b"id version name command enabled supported lean\n", size):
        raise ValueError("Invalid profile list.")
    return data[:size], data[size:]


def profiles(private):
    count = int.from_bytes(private[4:8], "little")
    if len(private) < 8 or count > 64 or int.from_bytes(private[:4], "little") != len(private):
        raise ValueError("Invalid Codex profile list.")
    rows, pos = [], 8
    for _ in range(count):
        if pos + 28 > len(private):
            raise ValueError("Incomplete Codex profile.")
        number, version, enabled, state, n, m = unpack_from("<IqIIII", private, pos)
        pos += 28
        if (not 1 <= number <= 64 or version < 0 or rows and number <= rows[-1].number
                or enabled > 1 or state not in (0, 1, 8) or (state == 0) != (m == 0)
                or not 1 <= n <= 48 or pos + n + m > len(private)):
            raise ValueError("Invalid Codex profile.")
        name = private[pos:pos+n].decode()
        home = private[pos+n:pos+n+m].decode() if m else None
        rows.append(Link(number, version, name, enabled, home, state))
        pos += n + m
    if pos != len(private):
        raise ValueError("Unexpected Codex profile data.")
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


def approved(live, rows, results):
    device, inode, size, stamp = live.file
    seconds, nanos = divmod(stamp, 1000000000)
    packet = bytearray(pack("<QQQQqQ", os.major(device), os.minor(device), inode, size, seconds, nanos))
    for row, (state, _) in zip(rows, results, strict=True):
        if state == State.READING:
            device, inode = live.homes[row.name][1]
            packet.extend(pack("<QQQQ", 1, os.major(device), os.minor(device), inode))
        else:
            packet.extend(bytes(32))
    return packet


def receive(child, stop, size):
    data = bytearray()
    while len(data) < size:
        if stop.is_set():
            raise CancelledError()
        if select([child.stdout], [], [], 0.025)[0]:
            part = os.read(child.stdout.fileno(), size - len(data))
            if not part:
                raise ValueError(CHANGED)
            data.extend(part)
    return bytes(data)


class Batch:
    """One cancellable read per linked home, outside the UI and delivery workers."""
    def __init__(self, live, lookup, directory):
        self.directory = Path(directory).absolute()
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
            pins = approved(self.live, self.rows, self.results)
            self.future = self.live.pool.submit(self._read, pins)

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

    def _read(self, pins):
        if self.stop.is_set():
            raise CancelledError()
        tools = HERE / "build"
        cmd = [tools/"limits-batch", tools/"accounts", self.directory, tools/"limits-live",
               self.live.program, str(self.live.timeout)]
        values = list(self.results)
        with subprocess.Popen(cmd, env={}, cwd="/", stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                              stderr=subprocess.DEVNULL) as child:
            try:
                child.stdin.write(self.plan + pins)
                child.stdin.flush()
                for index, (state, _) in enumerate(values):
                    if state != State.READING:
                        continue
                    i, code, n = unpack_from("<III", receive(child, self.stop, 12))
                    if i != index or not 2 <= code <= 7 or n > 4096 or (code == 2) != bool(n):
                        raise ValueError(CHANGED)
                    values[i] = (State(code), receive(child, self.stop, n))
                    self.updates.put((i, values[i]))
                if child.wait(timeout=5) or child.stdout.read(1):
                    raise ValueError(CHANGED)
            finally:
                child.stdin.close()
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
