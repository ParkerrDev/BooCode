"""Pipe transport for the private Kern session and its save timer."""
from contextlib import contextmanager
import os
from pathlib import Path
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
        if directory.is_symlink() or (directory.exists() and directory.stat().st_uid != os.getuid()):
            raise ValueError("Use a private directory owned by the current user.")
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
            self.timer = launch("timer")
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

    def delay(self, event):
        self.timer.stdin.write(f"{event} {monotonic_ns() // 1000000}\n".encode())
        self.timer.stdin.flush()
        delay, = line(self.timer)
        return int(delay)

    @contextmanager
    def request(self, verb, snapshot=None):
        try:
            if self.revision is None:
                if verb != "open" or self.task is None:
                    raise ValueError("Open the private editors before changing drafts.")
                header = b"open"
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
        with self.request("open" if self.revision is None else "match", snapshot) as task:
            revision, count = status(task, b"rows")
            if (not 0 <= revision < 2**63 or self.revision not in (None, revision)
                    or not 0 <= count <= 4 or (revision == 0 and count != 0)):
                raise ValueError("Invalid saved pane count or revision.")
            drafts = read_drafts(task, count, snapshot) if count else ()
            for row in drafts:
                window.send(31, *row)
            self.revision = revision


def read_drafts(task, count, snapshot):
    """Check the whole reply against the renderer before changing a pane."""
    from delivery_editor import editors
    panes = editors(snapshot)
    total = sum(len(e.text.encode()) for e in panes)
    drafts = []
    last = 0
    for _ in range(count):
        project, thread, parent, slot, anchor, caret, size = map(int, line(task))
        if not last < slot <= len(panes):
            raise ValueError("Invalid private pane order.")
        pane = panes[slot - 1]
        if pane.text or (pane.project, pane.thread, pane.parent) != (project, thread, parent):
            raise ValueError("Wrong private editor.")
        total += size
        if size <= 0 or total > 262144:
            raise ValueError("Saved drafts exceed the desktop text limit.")
        text = task.stdout.read(size)
        if len(text) != size or b"\0" in text or not 0 <= min(anchor, caret) <= max(anchor, caret) <= size:
            raise ValueError("Invalid saved draft or selection.")
        text[:anchor].decode()
        text[:caret].decode()
        drafts.append((slot, anchor, caret, text.decode()))
        last = slot
    return drafts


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
        self.writing = False
        self.continuation = None

    def cancel(self):
        if self.wakeup:
            self.glib.source_remove(self.wakeup)
            self.wakeup = 0

    def schedule(self, event):
        self.cancel()
        try:
            delay = self.recovery.delay(event)
        except ERRORS as error:
            self.notify(f"Private autosave timer stopped. {error}")
            return
        if delay >= 0 and not self.writing:
            self.wakeup = self.glib.timeout_add(max(1, delay), self.poll)

    def changed(self):
        # Focus clicks and caret keys can leave every editor byte and
        # selection intact. Keep a pending handoff valid in that case.
        if self.handoff_snapshot is not None:
            if self.snapshot() == self.handoff_snapshot:
                return
            self.handoff_snapshot = None
        self.generation += 1
        self.schedule(1)

    def poll(self):
        self.wakeup = 0
        try:
            delay = self.recovery.delay(0)
        except ERRORS as error:
            self.notify(f"Private autosave timer stopped. {error}")
            return False
        if delay == 0:
            self.start()
        elif delay > 0:
            self.wakeup = self.glib.timeout_add(delay, self.poll)
        return False

    def flush(self, continuation):
        if self.saved == self.generation:
            continuation(None)
        else:
            self.continuation = continuation
            self.start()

    def start(self):
        self.cancel()
        if self.writing:
            return
        generation = self.generation
        try:
            data = self.snapshot()
        except ERRORS as error:
            self.finish(error)
            return
        self.writing = True
        future = self.worker.submit(self.save, data)
        future.add_done_callback(lambda f: self.glib.idle_add(self.complete, generation, f))

    def complete(self, generation, future):
        self.writing = False
        try:
            future.result()
        except ERRORS as error:
            self.finish(error)
            return False
        self.saved = generation
        if self.generation == generation:
            self.finish(None)
        elif self.continuation:
            self.start()
        else:
            self.schedule(0)
        return False

    def finish(self, error):
        self.schedule(3 if error else 2)
        callback, self.continuation = self.continuation, None
        if callback:
            callback(error)
        elif error:
            self.notify(f"Private drafts could not be saved. {error}")
