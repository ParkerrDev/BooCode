"""Exercise local checkpoints through the real desktop, store and session tasks."""
from concurrent.futures import Future, ThreadPoolExecutor
from contextlib import closing, contextmanager
from pathlib import Path
from shutil import copytree
import os
import subprocess
import sys
import tempfile
from threading import Event

from gi.repository import GLib

from host import Display, HERE, Workspace
from recovery import Autosave, Recovery

STORE = HERE / "build/store"
ORIGINAL = HERE.parent / "store/reference/store"


def store(scene, *args):
    result = subprocess.run([STORE, scene.directory, *map(str, args)],
                            check=True, capture_output=True, timeout=5)
    assert not result.stderr
    return result.stdout


def prompts(w):
    return [n.text for n in w.tree if n.role == 5]


@contextmanager
def refused(reason):
    try:
        yield
    except ValueError as error:
        assert reason in str(error), str(error)
    else:
        raise AssertionError(f"expected {reason}")


def rejected_directories(root):
    scene = Workspace(copytree(ORIGINAL, root / "untouched"), editable=True)
    public = root / "shared"
    public.mkdir()
    public.chmod(0o755)
    regular = root / "file"
    regular.write_bytes(b"")
    alias = root / "alias"
    alias.symlink_to(scene.directory)
    dangling = root / "dangling"
    dangling.symlink_to(root / "absent")
    for path, reason in ((public, "0700"), (regular, "0700"), (dangling, "0700"),
                         (root / "missing" / "drafts", "existing parent"),
                         (alias / "drafts", "outside the store")):
        for opening in (False, True):
            with refused(reason):
                Recovery(scene, path, opening=opening)
            assert not (scene.directory / "sync-id").exists()
            assert not (scene.directory / "lock").exists()
    assert not (scene.directory / "drafts").exists() and not any(public.iterdir())


def identities(root):
    scene = Workspace(copytree(ORIGINAL, root / "identity"), editable=True)
    with ThreadPoolExecutor(max_workers=4) as pool:
        ids = list(pool.map(lambda _: store(scene, "workspace-id"), range(4)))
    path = scene.directory / "sync-id"
    assert ids == [(path.read_bytes().hex() + "\n").encode()] * 4
    assert path.stat().st_mode & 0o777 == 0o600 and path.stat().st_size == 16
    raw = bytes(range(16))
    path.write_bytes(raw)
    assert store(scene, "workspace-id").strip() == raw.hex().encode()
    with refused("outside the store"):
        Recovery(scene, scene.directory / "inside")
    for bad in (raw[:-1], raw + b"0"):
        path.write_bytes(bad)
        with refused("invalid workspace identity"):
            Recovery(scene, root / "bad")
        assert path.read_bytes() == bad
    assert not (root / "bad").exists()


def open_window(scene, rec):
    return closing(Display(scene, recovery=rec))


def restart(root):
    scene = Workspace(copytree(ORIGINAL, root / "restart"), editable=True)
    directory = root / "saved"
    first = "private🌍\nrecovery"
    second = "cafe\u0301"
    with closing(Recovery(scene, directory)) as rec, open_window(scene, rec) as display:
        w = display.window
        assert rec.slot == 1 and rec.revision == 0
        w.send(14, 0, 0, 0, first)
        w.send(29, 2)
        w.send(14, 0, 0, 0, second)
        w.send(0, 1)
        selection = w.anchor, w.focus
        assert selection == (6, 3)
        rec.save(w.editors())
        path, = directory.glob("*.ktb")
        assert rec.revision == 1 and path.stat().st_mode & 0o777 == 0o600
        assert directory.stat().st_mode & 0o777 == 0o700
        with refused("session in use"):
            Recovery(scene, directory, 1)
        with closing(Recovery(scene, directory)) as other, open_window(scene, other) as empty:
            assert other.slot == 2 and prompts(empty.window) == ["", ""]
        rec.task.kill()
        rec.task.wait(timeout=5)
    store(scene, "save-layout", 11, 2)
    with closing(Recovery(scene, directory, 1)) as rec, open_window(scene, rec) as display:
        w = display.window
        assert prompts(w) == [second, first] and (w.anchor, w.focus) == selection
        w.send(14, 0, 0, 0, "X")
        rec.save(w.editors())
        with closing(Display(scene, w.handover(), w.action(1)[1], rec)) as split:
            assert prompts(split.window) == ["cafX", first, ""]
    store(scene, "save-layout", 11)
    with closing(Recovery(scene, directory)) as rec, open_window(scene, rec) as display:
        w = display.window
        w.send(11, 2, 0, 0, "a")
        w.send(6)
        rec.save(w.editors())
    store(scene, "save-layout", 11, 2)
    with closing(Recovery(scene, directory)) as rec, open_window(scene, rec) as display:
        assert prompts(display.window) == ["", first]
    for file in scene.directory.iterdir():
        assert first.encode() not in file.read_bytes() and second.encode() not in file.read_bytes()


def damaged(root):
    scene = Workspace(copytree(ORIGINAL, root / "failure"), editable=True)
    directory = root / "failed"
    with closing(Recovery(scene, directory)) as rec, open_window(scene, rec) as display:
        w = display.window
        w.send(14, 0, 0, 0, "prior")
        rec.save(w.editors())
        path, = directory.glob("*.ktb")
        previous = path.read_bytes()
        w.send(14, 0, 0, 0, " update")
        stage = path.with_suffix(".pending")
        stage.mkdir()
        with refused("regular session file"):
            rec.save(w.editors())
        assert path.read_bytes() == previous and prompts(w) == ["prior update", ""]
        stage.rmdir()
        rec.save(w.editors())
        assert rec.revision == 2
        path.write_bytes(previous)
        with refused("session changed"):
            rec.save(w.editors())
        with refused("changed during an interrupted save"):
            rec.save(w.editors())
        assert path.read_bytes() == previous
        assert prompts(w) == ["prior update", ""]
    path.write_bytes(previous[:-1])
    with refused("checksum mismatch"):
        Recovery(scene, directory, 1)
    assert path.read_bytes() == previous[:-1]


def pane_keys(root):
    scene = Workspace(copytree(ORIGINAL, root / "keys"), editable=True)
    directory = root / "keys-private"
    with closing(Recovery(scene, directory)) as rec:
        rec.save(b"2\n2 2 0 1 1 0 1\na1 11 99 2 1 0 1\nb")
        with open_window(scene, rec) as display:
            assert prompts(display.window) == ["", ""]
        path, = directory.glob("*.ktb")
        previous = path.read_bytes()
        for request, error in (
            (b"2\n1 2 0 1 1 0 1\nx1 2 0 2 1 0 1\ny", "duplicate thread"),
            (b"1\n1 2 0 2 0 0 0\n", "pane identity"),
            (b"1\n1 2 0 1 0 0 1\n\0", "invalid text"),
            (b"5\n", "invalid pane batch"),
        ):
            with refused(error):
                rec.save(request)
            assert path.read_bytes() == previous
        store(scene, "save-layout", 2, 11, 15, 20)
        with open_window(scene, rec) as display:
            w = display.window
            for i in range(1, 5):
                w.send(29, i)
                w.send(14, 0, 0, 0, f"pane {i}")
            w.send(16, 0, 610, 700)
            assert prompts(w) == ["pane 4"]
            rec.save(w.editors())
        store(scene, "save-layout", 20, 15, 11, 2)
        with open_window(scene, rec) as display:
            assert prompts(display.window) == ["pane 4", "pane 3", "pane 2", "pane 1"]


def compare_restore(root):
    from unittest.mock import patch

    scene = Workspace(copytree(ORIGINAL, root / "compare"), editable=True)
    store(scene, "save-layout", 2, 11, 15, 20)
    texts = ("draft\none", "cafe\u0301", "🌍 雪", "يمين")
    directory = root / "compare-private"
    with closing(Recovery(scene, directory)) as rec, closing(Display(scene)) as old:
        for i, text in enumerate(texts, 1):
            n = len(text.encode())
            old.window.send(31, i, n if i%2 else 0, 0 if i%2 else n, text)
        rec.save(old.window.editors())
        with closing(Display(scene)) as new:
            w = new.window
            with patch.object(w, "receive", wraps=w.receive) as redraw:
                rec.restore(w)
                assert redraw.call_count == 1
            assert w.editors() == old.window.editors()
            assert w.handover() == old.window.handover()
            assert w.tree == old.window.tree and w.commands == old.window.commands
    print("desktop recovery: four individual restores matched one batch in editors, history and paint")


def opening(root):
    scene = Workspace(copytree(ORIGINAL, root / "startup"), editable=True)
    directory = root / "open-private"
    with closing(Recovery(scene, directory, opening=True)) as rec:
        assert rec.slot == 1 and rec.revision is None
        with refused("session in use"):
            Recovery(scene, directory, 1, opening=True)
        with closing(Recovery(scene, directory, opening=True)) as other:
            assert other.slot == 2
            with refused("before changing drafts"):
                other.save(b"1\n1 2 0 1 0 0 0\n")
        with open_window(scene, rec) as display:
            assert rec.revision == 0
            w = display.window
            w.send(31, 2, 7, 4, "one 猫")
            rec.save(w.editors())
    file, = directory.glob("*.ktb")
    previous = file.read_bytes()
    with closing(Recovery(scene, directory, 1, opening=True)) as rec, open_window(scene, rec) as display:
        w = display.window
        assert rec.revision == 1 and prompts(w) == ["", "one 猫"]
        w.send(29, 2)
        assert (w.anchor, w.focus) == (7, 4)
        w.send(14, value="two")
        rec.save(w.editors())
        assert rec.revision == 2
        current = file.read_bytes()
        file.write_bytes(previous)
        with refused("session changed"):
            rec.restore(w)
        assert prompts(w) == ["", "one two"]
        file.write_bytes(current)
    with closing(Recovery(scene, directory, 1, opening=True)) as rec:
        file.write_bytes(current[:-1])
        with refused("checksum mismatch"):
            open_window(scene, rec)
        assert rec.task is None and rec.revision is None
    file.write_bytes(current)
    with closing(Recovery(scene, directory, 1, opening=True)) as rec, open_window(scene, rec) as display:
        assert prompts(display.window) == ["", "one two"]
        assert rec.revision == 2


def wrong_envelopes():
    from io import BytesIO
    from types import SimpleNamespace
    from unittest.mock import Mock

    @contextmanager
    def reply(verb, snapshot):
        assert (verb, snapshot) == ("match-editors", b"snapshot")
        yield SimpleNamespace(stdout=BytesIO(data))

    window = Mock()
    window.editors.return_value = b"snapshot"
    rec = SimpleNamespace(revision=7, request=reply)
    for data, message in (
        (b"editors 7 45\nx", "Incomplete"),
        (b"editors 7 -1\n", "Invalid saved editor"),
        (b"editors 7 262305\n", "Invalid saved editor"),
        (b"editors 8 0\n", "Invalid saved editor"),
        (b"editors 7 3\nxy", "Incomplete"),
        (b"rows 7 1\n", "Unexpected"),
        (b"conflict 8 2\n", "session changed"),
    ):
        with refused(message):
            Recovery.restore(rec, window)
        window.restore_editors.assert_not_called()
        assert rec.revision == 7


def wrong_rows(root):
    from struct import pack
    from unittest.mock import patch

    def row(project=1, thread=11, parent=0, slot=2, anchor=0, caret=0, size=1, text=b"x"):
        return pack("<3q4I", project, thread, parent, slot, anchor, caret, size) + text

    scene = Workspace(copytree(ORIGINAL, root / "wrong-rows"), editable=True)
    first = row(thread=2, slot=1, anchor=1)
    with closing(Display(scene)) as display:
        w = display.window
        before = w.handover()
        for payload, message in (
            (row(project=2, thread=2, slot=1), "Wrong private editor"),
            (row(parent=1), "Wrong private editor"),
            (row(thread=2, slot=0), "pane order"),
            (first+first, "pane order"),
            (row()+first, "pane order"),
            (row(caret=2), "selection"),
            (row(size=2), "Invalid saved draft"),
            (row(size=262145, text=b""), "desktop text limit"),
            (row(caret=1, size=3, text="猫".encode()), "decode"),
            (first+row(thread=12), "Wrong private editor"),
            (first+row(text=b"\0"), "Invalid saved draft"),
            (first+row(text=b"\xff"), "decode"),
            (first+row(size=0, text=b""), "Invalid saved draft"),
            (first+row()[:-2], "header"),
            (first+row()+b"x", "header"),
            (b"", "Empty recovery"),
        ):
            with refused(message):
                w.restore_editors(payload)
            assert w.handover() == before and prompts(w) == ["", ""]
        with patch.object(w, "receive", wraps=w.receive) as redraw:
            w.restore_editors(first + row(anchor=3, size=3, text="猫".encode()))
            assert redraw.call_count == 1
        assert prompts(w) == ["x", "猫"]
        saved = w.handover()
        with refused("Wrong private editor"):
            w.restore_editors(row())
        assert w.handover() == saved
        w.send(29, 2)
        assert (w.anchor, w.focus) == (3, 0)
    print("desktop recovery: 16 malformed batches left both editors unchanged, one frame for two drafts")


def measure(root):
    from delivery_editor import Editor
    from statistics import median
    from time import perf_counter_ns

    scene = Workspace(copytree(ORIGINAL, root / "timed"), editable=True)
    for size in (32, 262144, 1048576, 4194304):
        directory = root / f"parked-{size}"
        with closing(Recovery(scene, directory, 1)) as rec:
            Editor(1, 1001, 0, 1, 0, 0, "", size).checkpoint(rec, "x" * size)
        file, = directory.glob("*.ktb")
        samples = {False: [], True: []}
        for pair in range(23):
            for batch in ((False, True) if pair % 2 else (True, False)):
                with closing(Display(scene)) as display:
                    before = perf_counter_ns()
                    with closing(Recovery(scene, directory, 1, opening=batch)) as rec:
                        reserved = perf_counter_ns()
                        rec.restore(display.window)
                        done = perf_counter_ns()
                        fields = dict(line.split(": ") for line in Path(f"/proc/{rec.task.pid}/io").read_text().splitlines())
                        received = int(fields["rchar"])
                        assert rec.revision == 1 and prompts(display.window) == ["", ""]
                        if pair >= 3:
                            samples[batch].append(((reserved-before)/1e6, (done-reserved)/1e6,
                                                   (done-before)/1e6, received))
        print(file.stat().st_size, "bytes, median (reserve, restore, total) ms, bytes read")
        for batch, values in samples.items():
            print("batch" if batch else "separate", tuple(round(median(v), 3) for v in zip(*values)))
        assert min(x[-1] for x in samples[False]) - max(x[-1] for x in samples[True]) >= file.stat().st_size


def retries(root):
    class Manual:
        def __init__(self):
            self.timeout = self.job = None

        def timeout_add(self, delay, poll):
            assert self.timeout is None
            self.timeout = delay, poll
            return 1

        def source_remove(self, token):
            assert token == 1 and self.timeout
            self.timeout = None

        def submit(self, save, data):
            assert self.job is None and self.timeout is None
            result = Future()
            self.job = save, data, result
            return result

        def idle_add(self, complete, result):
            assert self.job[2] is result
            self.job = None
            return complete(result)

    scene = Workspace(copytree(ORIGINAL, root / "retries"), editable=True)
    with closing(Recovery(scene, root / "retry-slot")) as rec, open_window(scene, rec) as display:
        w = display.window
        loop = Manual()
        errors, outcomes = [], []
        save = Autosave(rec, loop, loop, w.editors, errors.append)
        save.flush(outcomes.append)
        assert outcomes == [None] and not loop.job
        w.send(14, 0, 0, 0, "first")
        save.changed()
        assert loop.timeout[0] == 400
        save.flush(outcomes.append)
        assert loop.job[1] == w.editors()
        rec.timer.kill()
        rec.timer.wait(timeout=5)
        failure = OSError("private write refused")
        loop.job[2].set_exception(failure)
        assert outcomes == [None, failure] and not errors
        assert save.saved == 0 and loop.timeout[0] == 5000
        w.send(14, 0, 0, 0, " second")
        save.changed()
        assert loop.timeout[0] == 400
        save.flush(outcomes.append)
        write, snapshot, done = loop.job
        assert snapshot == w.editors()
        write(snapshot)
        done.set_result(None)
        assert outcomes == [None, failure, None] and not errors
        assert save.saved == save.generation == 2 and rec.revision == 1
        assert loop.timeout is None and loop.job is None
        def broken_snapshot():
            raise ValueError("snapshot refused")

        save.snapshot = broken_snapshot
        save.changed()
        save.flush(outcomes.append)
        assert str(outcomes[-1]) == "snapshot refused" and loop.timeout[0] == 5000
        assert save.saved < save.generation and not loop.job
        save.cancel()

        # A failed restart must leave the window dirty and refuse a close.
        from unittest.mock import patch
        rec.timer.kill()
        rec.timer.wait(timeout=5)
        with patch("recovery.launch", side_effect=OSError("replacement unavailable")):
            save.changed()
            assert len(errors) == 1 and "replacement unavailable" in errors[0]
            assert save.saved != save.generation and not loop.job
            save.flush(outcomes.append)
            assert isinstance(outcomes[-1], ValueError) and "replacement unavailable" in str(outcomes[-1])
    print("desktop recovery: clean flush, timer replacement, failed write, retry and snapshot refusal")


def timing(root):
    scene = Workspace(copytree(ORIGINAL, root / "timing"), editable=True)
    directory = root / "delayed"
    with closing(Recovery(scene, directory)) as rec, open_window(scene, rec) as display:
        w = display.window
        start = Event()
        release = Event()
        original = rec.save
        errors, outcomes = [], []
        loop = GLib.MainLoop()

        def save(data):
            start.set()
            if not release.wait(5):
                raise ValueError("test did not release save")
            original(data)

        def finished(error):
            outcomes.append(error)
            loop.quit()

        def second_edit():
            if not start.is_set():
                return True
            w.send(14, 0, 0, 0, " second")
            rec.timer.kill()
            rec.timer.wait(timeout=5)
            autosave.changed()
            autosave.flush(finished)
            release.set()
            return False

        rec.save = save
        with ThreadPoolExecutor(max_workers=1) as worker:
            autosave = Autosave(rec, worker, GLib, w.editors, errors.append)
            w.send(14, 0, 0, 0, "first")
            autosave.changed()
            GLib.timeout_add(20, second_edit)
            deadline = GLib.timeout_add(8000, loop.quit)
            loop.run()
            assert not errors and outcomes == [None] and autosave.saved == rec.revision == 2
            GLib.source_remove(deadline)
    with closing(Recovery(scene, directory)) as rec, open_window(scene, rec) as display:
        assert prompts(display.window) == ["first second", ""]


with tempfile.TemporaryDirectory(dir=os.environ.get("TMPDIR", "/var/tmp")) as folder:
    base = Path(folder)
    if sys.argv[1:] == ["--measure"]:
        measure(base)
        sys.exit(0)
    opening(base)
    wrong_envelopes()
    wrong_rows(base)
    compare_restore(base)
    rejected_directories(base)
    identities(base)
    restart(base)
    damaged(base)
    pane_keys(base)
    retries(base)
    timing(base)
print("desktop recovery: slots, restart, selections, parked editors, stale saves and concurrent typing passed")
