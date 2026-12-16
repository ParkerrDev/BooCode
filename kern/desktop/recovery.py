"""Pipe transport for the private Kern session and its save timer."""
from contextlib import contextmanager
import os
import stat
from pathlib import Path
from struct import pack, unpack
import subprocess
from time import monotonic_ns

from host import HERE, Workspace, deadline

SESSION = HERE / "build/session"
ERRORS = (OSError, ValueError, subprocess.SubprocessError)


def launch(*args):
    return subprocess.Popen([SESSION, *args], stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                            stderr=subprocess.PIPE)


def finish(task):
    if task is None:
        return
    with task:
        try:
            task.stdin.close()
            task.wait(timeout=2)
        except (OSError, subprocess.TimeoutExpired):
            task.kill()


def line(task):
    row = task.stdout.readline(384)
    if not row.endswith(b"\n"):
        task.kill()
        message = task.stderr.read(4096).decode(errors="replace").strip()
        raise ValueError(message or "Private recovery stopped unexpectedly.")
    return row.strip().split()


def status(task, expected):
    answer, *fields = line(task)
    if answer == b"conflict":
        raise ValueError("The private session changed. Your edits are still in this window.")
    if answer != expected:
        raise ValueError("Unexpected private session response.")
    return tuple(map(int, fields))


class Recovery:
    """The timer runs on the UI thread. One worker owns session writes and reads."""

    def __init__(self, scene, directory, slot=0, *, opening=False):
        if not isinstance(scene, Workspace) or not scene.editable:
            raise ValueError("Private recovery requires a writable workspace.")
        directory = Path(directory).absolute()
        if directory.resolve().is_relative_to(scene.directory.resolve()):
            raise ValueError("Choose a private recovery directory outside the store.")
        # Requesting a workspace ID can write to the shared store.
        # Reject invalid paths first. The worker checks again on open.
        try:
            entry = directory.lstat()
        except FileNotFoundError:
            if not directory.parent.is_dir():
                raise ValueError("Choose an existing parent for the private directory.") from None
        else:
            if entry.st_uid != os.getuid() or entry.st_mode != (stat.S_IFDIR | 0o700):
                raise ValueError("Use a private directory you own with mode 0700.")
        result = subprocess.run([HERE / "build/store", scene.directory, "workspace-id"],
                                capture_output=True, timeout=15)
        if result.returncode:
            raise ValueError(result.stderr.decode(errors="replace").strip())
        self.args = (directory, result.stdout.decode("ascii").strip(), "desktop")
        self.slot = slot
        self.revision = None
        self.task = self.timer = None
        try:
            self.reserve(opening)
            self.timer = launch("autosave")
            self.schedule = bytes(56)
        except BaseException:
            self.close()
            raise

    def reserve(self, opening=False):
        option = ("panes",) if opening else ()
        self.task = launch(*self.args, str(self.slot), *option)
        with deadline(self.task):
            if opening:
                slot, = status(self.task, b"reserved")
                if not 1 <= slot <= 16 or self.slot not in (0, slot):
                    raise ValueError("Unexpected private session slot.")
                self.slot = slot
                return
            slot, revision, _ = status(self.task, b"ready")
        if self.revision is not None and (self.slot, self.revision) != (slot, revision):
            raise ValueError("Private recovery changed during an interrupted save. Keep this window open.")
        self.slot, self.revision = slot, revision

    def close(self):
        finish(self.task)
        finish(self.timer)
        self.task = self.timer = None

    def advance(self, event):
        request = pack("<qq", event, monotonic_ns() // 1000000) + self.schedule
        for attempt in range(2):
            try:
                self.timer.stdin.write(request)
                self.timer.stdin.flush()
                reply = self.timer.stdout.read(64)
                if len(reply) != 64:
                    raise ValueError("Invalid autosave decision.")
                result = unpack("<IIqq40x", reply)
                command, delay, current, saved = result
                if command > 2 or delay > 5000 or not 0 <= saved <= current:
                    raise ValueError("Invalid autosave state.")
                self.schedule = reply[8:]
                return result
            except ERRORS:
                if attempt:
                    raise
                finish(self.timer)
                self.timer = launch("autosave")

    @contextmanager
    def request(self, verb, snapshot=None):
        try:
            if self.revision is None:
                if verb != "open-editors" or self.task is None:
                    raise ValueError("Open the private editors before changing drafts.")
                header = b"open-editors"
            else:
                if self.task is None:
                    self.reserve()
                header = f"{verb} {self.revision}".encode()
            with deadline(self.task):
                tail = b"\n" if snapshot is None else b" " + snapshot
                self.task.stdin.write(header + tail)
                self.task.stdin.flush()
                yield self.task
        except ERRORS:
            finish(self.task)
            self.task = None
            raise

    def save(self, snapshot):
        with self.request("checkpoint", snapshot) as task:
            revision, _ = status(task, b"ok")
            if revision != self.revision + 1:
                raise ValueError("Invalid private session revision.")
            self.revision = revision

    def restore(self, window):
        snapshot = window.editors()
        verb = "open-editors" if self.revision is None else "match-editors"
        with self.request(verb, snapshot) as task:
            revision, size = status(task, b"editors")
            if (not 0 <= revision < 2**63 or self.revision not in (None, revision)
                    or not 0 <= size <= 262304 or (revision == 0 and size != 0)):
                raise ValueError("Invalid saved editor size or revision.")
            if size:
                block = task.stdout.read(size)
                if len(block) != size:
                    raise ValueError("Incomplete saved editors.")
                window.restore_editors(block)
            self.revision = revision


class Autosave:
    """Coalesce pending edits. A navigation or quit waits for the newest generation."""

    def __init__(self, recovery, worker, glib, snapshot, notify, *, save=None):
        self.recovery = recovery
        self.worker = worker
        self.glib = glib
        self.snapshot = snapshot
        self.notify = notify
        self.save = save or recovery.save
        self.generation = self.saved = self.wakeup = 0
        self.handoff_snapshot = None
        self.failure = None
        self.continuation = None

    def cancel(self):
        if self.wakeup:
            self.glib.source_remove(self.wakeup)
            self.wakeup = 0

    def changed(self):
        # Focus clicks and caret keys can leave every editor byte and
        # selection intact. Keep a pending handoff valid in that case.
        if self.handoff_snapshot is not None:
            if self.snapshot() == self.handoff_snapshot:
                return
            self.handoff_snapshot = None
        self.advance(1)

    def poll(self):
        self.wakeup = 0
        self.advance(0)
        return False

    def flush(self, continuation):
        self.continuation = continuation
        self.advance(4)

    def advance(self, event, error=None):
        self.cancel()
        if self.failure:
            if self.continuation:
                self.finish(self.failure)
            return
        try:
            command, delay, self.generation, self.saved = self.recovery.advance(event)
        except ERRORS as stopped:
            # A missing decision must never let close discard a dirty edit.
            self.saved = -1
            self.failure = ValueError(f"Private autosave timer stopped. {stopped}")
            self.finish(self.failure)
            return
        if delay:
            self.wakeup = self.glib.timeout_add(delay, self.poll)
        if command == 1:
            try:
                future = self.worker.submit(self.save, self.snapshot())
            except ERRORS as failed:
                self.advance(3, failed)
                return
            future.add_done_callback(lambda f: self.glib.idle_add(self.complete, f))
        elif command == 2:
            self.finish(error)

    def complete(self, future):
        try:
            future.result()
        except ERRORS as error:
            self.advance(3, error)
        else:
            self.advance(2)
        return False

    def finish(self, error):
        callback, self.continuation = self.continuation, None
        if callback:
            callback(error)
        elif error:
            self.notify(f"Private drafts could not be saved. {error}")
