"""Paired warm editor timings and durable write timings on disposable tables."""
from contextlib import ExitStack, closing
from math import ceil
import os
from pathlib import Path
import shutil
from statistics import median
from tempfile import TemporaryDirectory
from time import perf_counter_ns

from host import HERE, Display, Workspace
from recovery import Recovery

ORIGINAL = HERE.parent / "store/reference/store"
SAMPLES = 40
WARMUP = 4


def timed(rows, sample, fn, *args):
    start = perf_counter_ns()
    result = fn(*args)
    elapsed = perf_counter_ns() - start
    if sample >= WARMUP:
        rows.append(elapsed / 1e6)
    return result


def report(name, rows):
    assert len(rows) == SAMPLES
    print(f"{name:24s} {len(rows):3} {median(rows):8.3f} {sorted(rows)[ceil(len(rows)*.95)-1]:8.3f}")


def press(window, recovery, key, text):
    window.send(key, 0, 0, 0, text)
    if recovery:
        recovery.delay(1)


def checkpoint(window, recovery):
    recovery.save(window.editors())
    recovery.delay(2)


def input_pairs(root):
    scene = Workspace(shutil.copytree(ORIGINAL, root / "editor"), editable=True)
    plain, private, saves = [], [], []
    with ExitStack() as stack:
        session = stack.enter_context(closing(Recovery(scene, root / "private")))
        left = stack.enter_context(closing(Display(scene))).window
        right = stack.enter_context(closing(Display(scene, recovery=session))).window
        for window in (left, right):
            window.send(14, 0, 0, 0, "Review the cafe\u0301 notes and the new glyphs.\n" * 4)
        pairs = [(left, None, plain), (right, session, private)]
        for sample in range(WARMUP + SAMPLES):
            pairs.reverse()
            for window, recovery, rows in pairs:
                timed(rows, sample, press, window, recovery, 12, chr(97 + sample % 26))
            assert left.tree == right.tree and left.editors() == right.editors()
            timed(saves, sample, checkpoint, right, session)
    report("insert", plain)
    report("insert with timer", private)
    report("private checkpoint", saves)


def pane_changes(root):
    splits, closes = [], []
    for sample in range(WARMUP + SAMPLES):
        scene = Workspace(shutil.copytree(ORIGINAL, root / str(sample)), editable=True)

        def change(w, kind):
            return Display(scene, w.handover(), w.action(kind)[1])

        with closing(Display(scene)) as start:
            start.window.send(14, 0, 0, 0, "unsent")
            with closing(timed(splits, sample, change, start.window, 1)) as split:
                assert split.window.active == 3
                with closing(timed(closes, sample, change, split.window, 3)) as closed:
                    assert closed.window.editors() == start.window.editors()
                    assert closed.window.active == 1
    report("split and save", splits)
    report("close and save", closes)


if __name__ == "__main__":
    print("operation                  n   median      p95 (ms)")
    with TemporaryDirectory(dir=os.environ.get("TMPDIR", "/var/tmp")) as folder:
        input_pairs(Path(folder))
        pane_changes(Path(folder))
