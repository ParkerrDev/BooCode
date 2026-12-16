"""Bounded pipe adapters. The send task owns the queue and all transitions."""
from dataclasses import dataclass, field
from enum import IntEnum
import os
from pathlib import Path
import re
from struct import Struct
import subprocess
from time import monotonic, monotonic_ns

from delivery_preview import Preview
from delivery_review import MAX_RECORD, READ_SIZE, Reviews
from host import HERE, deadline
from recovery import finish, line

BIN = HERE / "build"
ERRORS = (OSError, ValueError, subprocess.SubprocessError)
HEX = rb'[a-f0-9]{32}'
HASH = rb'[a-f0-9]{64}'
PRESETS = ("Claude", "Codex", "Grok", "OpenCode")
PROVIDERS = b"|".join(name.encode("ascii") for name in PRESETS)
TARGET = re.compile(rb'"(' + PROVIDERS + rb')" "(' + HASH + rb')" (?:~|"(' + HASH + rb')")\n')
START = re.compile(rb'started (\d+) (' + HEX + rb') ([01])\n')
COMPLETION = Struct("<4sQ32sB")
OUTCOMES = {1: "idle", 2: "failed", 3: "stopped"}


class Phase(IntEnum):
    IDLE = 0
    SAVING = 1
    HELD = 2
    READY = 3
    RELEASED = 4
    ACTIVE = 5


@dataclass(frozen=True)
class Target:
    workspace: str
    project: int
    thread: int
    pane: int
    provider: str
    route: str
    predecessor: str | None


@dataclass(frozen=True)
class Entry:
    route: int
    predecessor: int
    text: str = field(repr=False)
    files: int = 0
    selection: bytes = field(default=b"", repr=False)


@dataclass(frozen=True)
class Pane:
    slot: int
    thread: int
    token: int
    phase: Phase
    left_ms: int
    seconds: int
    version: int
    running: int
    count: int
    selected: int
    stopping: int
    retry: int
    revision: int
    gate: int
    following: int
    draft: Entry
    job: Entry
    queue: tuple[Entry, ...]
    panel: bytes = field(default=b"", repr=False, compare=False)


def now_ms():
    return monotonic_ns() // 1_000_000


def store(directory, *args, data=b""):
    p = subprocess.run([BIN / "store", directory, *map(str, args)], input=data,
                       capture_output=True, timeout=15)
    if p.returncode or p.stderr or len(p.stdout) > 512:
        raise ValueError(p.stderr[:512].decode(errors="replace").strip() or "Invalid store response.")
    return p.stdout


def target(directory, workspace, editor):
    match = TARGET.fullmatch(store(directory, "desktop-target", editor.thread, workspace,
                                   editor.project, editor.pane, editor.parent))
    if not match:
        raise ValueError("Invalid send target.")
    provider, route, pred = match.groups()
    return Target(workspace, editor.project, editor.thread, editor.pane,
                  provider.decode(), route.decode(), pred.decode() if pred else None)


def exact(task, n, limit):
    if not 0 <= n <= limit:
        raise ValueError("Invalid delivery frame size.")
    body = task.stdout.read(n)
    if len(body) != n:
        raise ValueError("Truncated delivery frame.")
    return body


def entry(task):
    row = line(task)
    route, previous, n = map(int, row[:3])
    files, selection = 0, b""
    if len(row) != 3:
        if len(row) != 5 or not route or not 1 <= int(row[3]) <= 100 or not re.fullmatch(HASH, row[4]):
            raise ValueError("Invalid queue selection.")
        files, selection = int(row[3]), row[4]
    text = exact(task, n, 262145).decode()
    return Entry(route, previous, text, files, selection)


class Controller:
    def __init__(self, recovery, clock, *, excerpts=False):
        self.excerpts = excerpts
        mode = "bound-panel" if excerpts else "bound"
        self.clock = clock
        self.task = subprocess.Popen([BIN / "durable", *recovery.args, str(recovery.slot), mode],
                                     stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.PIPE)
        try:
            with deadline(self.task):
                ready, slot, *panes = line(self.task)
                if ready != b"ready" or int(slot) != recovery.slot or len(panes) != 4:
                    raise ValueError("Wrong private delivery window.")
                if any(not 0 <= int(thread) < 2**63 for thread in panes):
                    raise ValueError("Invalid saved pane identity.")
        except BaseException:
            self.close()
            raise

    def close(self):
        finish(self.task)

    def request(self, verb, slot, thread, *, key=0, arg=0, route=0, after=0, data=b""):
        fields = self.clock(), slot, thread, key, arg, route, after, len(data)
        if any(type(i) is not int or not 0 <= i < 2**63 for i in fields) or len(data) > 262145:
            raise ValueError("Invalid delivery request.")
        header = verb + " " + " ".join(map(str, fields)) + "\n"
        task = self.task
        with deadline(task):
            task.stdin.write(header.encode("ascii") + data)
            task.stdin.flush()
            word, *values = line(task)
            status = word.decode("ascii")
            if verb == "vacant":
                if values or status not in ("busy", "empty"):
                    raise ValueError("Invalid delivery occupancy.")
                return status == "empty"
            binding = verb in ("inspect", "bind", "attach+")
            if binding and not values and status == ("empty" if verb == "inspect" else "full"):
                return None
            if verb in ("dispatch", "probe"):
                if status != "packet" or len(values) != 1:
                    raise ValueError("Invalid release response.")
                packet = exact(task, int(values[0]), 131356)
                if len(packet) < 285 or int.from_bytes(packet[:4], "little") != len(packet)-4:
                    raise ValueError("No release packet available.")
                return packet
            if len(values) != 15:
                raise ValueError("Invalid send state.")
            numbers = list(map(int, values))
            expected = 0 if verb == "close" and status == "closed" else thread
            if (numbers[1] != expected or not 0 <= numbers[8] <= 9
                    or not 1 <= numbers[0] <= 4 or (not binding and numbers[0] != slot)):
                raise ValueError("Unexpected private pane binding.")
            refresh = verb.endswith("+")
            if not refresh and not binding and verb != "view":
                return status
            if not refresh and status != "view":
                raise ValueError("Private send state unavailable.")
            numbers[3] = Phase(numbers[3])
            pane = Pane(*numbers, entry(task), entry(task),
                        tuple(entry(task) for _ in range(numbers[8])),
                        exact(task, int.from_bytes(exact(task, 4, 4), "little"), 5092) if self.excerpts else b"")
            return (status, pane) if refresh else pane

    def bind(self, thread):
        pane = self.request("bind", 1, thread)
        if pane is None:
            raise ValueError("Close an empty send pane before opening another.")
        return pane

    def event(self, pane, verb, *, destination=None, data=b"", **args):
        route = after = b""
        if destination is not None:
            route = destination.route.encode("ascii")
            after = (destination.predecessor or "").encode("ascii")
        return self.request(verb + "+", pane.slot, pane.thread, route=len(route),
                            after=len(after), data=data + route + after, **args)

    def settle(self, pane, proof, watcher):
        if len(proof) != 160:
            return "incomplete", pane
        if watcher is None:
            return self.event(pane, "settle", key=pane.token, data=proof)
        turn = (watcher.turn or "").encode("ascii")
        return self.event(pane, "settle-watch", key=pane.token, data=proof + turn)

    def packet(self, pane, verb):
        return self.request(verb, pane.slot, pane.thread, key=pane.token)


class Watch:
    """The worker drains stdout on polls. Never wait for a provider on a tick."""

    def __init__(self, directory: Path, thread: int, provider: str, executable: Path,
                 timeout_ms: int, packet: bytes, *, preview=False, activity=False, review_ms=None, file_root=None,
                 picked=False, desktop=False):
        self.thread = thread
        self.started_ns = monotonic_ns()
        self.expires = monotonic() + timeout_ms / 1000 + 65
        self.output = b""
        self.turn = None
        self.preview = Preview(activity, desktop=desktop, decoder=BIN / "preview-wire")
        self.reviews = Reviews() if provider == "Grok" and review_ms is not None else None
        channel = "host" if file_root is None else "host-files"
        if picked:
            if file_root is None:
                raise ValueError("Missing private file copies")
            channel = "host-picked"
        args = [BIN / "watch", BIN, directory, str(thread), provider, executable, str(timeout_ms), channel]
        writer = self.preview.open() if preview else None
        if writer is not None:
            args.append("desktop" if desktop else "activity" if activity else "preview")
        if self.reviews:
            args.extend(("review", str(review_ms)))
        if file_root is not None:
            args.append(file_root)
        try:
            self.task = subprocess.Popen(args, stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                                         stderr=subprocess.DEVNULL if writer is None else writer)
        except BaseException:
            self.preview.close()
            raise
        finally:
            if writer is not None:
                os.close(writer)
        try:
            os.set_blocking(self.task.stdout.fileno(), False)
            with deadline(self.task):
                self.task.stdin.write(packet)
                self.task.stdin.flush()
            if self.reviews:
                os.set_blocking(self.task.stdin.fileno(), False)
        except BaseException:
            self.close()
            raise

    def stop(self):
        self.preview.close()
        if self.reviews:
            self.reviews.close()
        if self.task.poll() is not None or self.task.stdin.closed:
            return
        try:
            os.write(self.task.stdin.fileno(), b"!")
        except (BrokenPipeError, BlockingIOError):
            self.task.stdin.close()

    def close(self):
        self.preview.close()
        if self.reviews:
            self.reviews.close()
        if self.task.poll() is None:
            self.stop()
        with self.task:
            try:
                self.task.stdin.close()
            except BrokenPipeError:
                pass
            try:
                self.task.wait(timeout=15)
            except subprocess.TimeoutExpired:
                self.task.kill()
                self.task.wait()

    def elapsed_seconds(self):
        return (monotonic_ns() - self.started_ns) // 1_000_000_000

    def poll(self):
        exited = self.task.poll()
        chunk = b""
        try:
            chunk = os.read(self.task.stdout.fileno(), READ_SIZE if self.reviews else 2049)
        except BlockingIOError:
            pass
        self.output += chunk
        if len(self.output) > (READ_SIZE + MAX_RECORD if self.reviews else 2048) or monotonic() >= self.expires:
            raise ValueError("Invalid or overdue watcher response.")
        if self.turn is None:
            start = START.match(self.output)
            if start and int(start[1]) == self.thread:
                self.turn = start[2].decode()
                self.output = self.output[start.end():]
                return "started"
            if b"\n" in self.output or exited is not None:
                raise ValueError("Watcher start was interrupted.")
        if self.reviews and self.turn:
            self.output = self.reviews.consume(self.output, self.thread, self.turn)
            if self.output.startswith(b"P3D1"):
                self.reviews.close()
            if exited is not None and len(chunk) == READ_SIZE:
                self.reviews.close()
                return "waiting"
        if exited is None:
            return "waiting"
        if exited or len(self.output) != COMPLETION.size:
            raise ValueError("Watcher completion was interrupted.")
        magic, thread, turn, status = COMPLETION.unpack(self.output)
        if (magic != b"P3D1" or thread != self.thread or turn != self.turn.encode("ascii")
                or status not in OUTCOMES):
            raise ValueError("Watcher completion does not match the launch.")
        return OUTCOMES[status]
