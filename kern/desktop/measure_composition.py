"""Compare the native printable key and direct input-method commit on identical drafts."""
from contextlib import closing
from pathlib import Path
from tempfile import TemporaryDirectory

from delivery_test import workspace
from host import Display
from ime import Composition
from measure_workspace import report, SAMPLES, timed, WARMUP


def printable(w, text):
    w.send(12, 0, 0, 0, text)


def composed(w, text):
    mark = Composition.begin(w)
    assert mark and mark.commit(w, text)


def compare(scene, label, draft):
    with closing(Display(scene)) as first, closing(Display(scene)) as second:
        a, b = first.window, second.window
        baseline, current = [], []
        pair = [(a, printable, baseline), (b, composed, current)]
        for window in (a, b):
            window.send(14, value=draft)
        for sample in range(WARMUP + SAMPLES):
            letter = "aéβw"[sample % 4]
            for window, method, rows in pair:
                timed(rows, sample, method, window, letter)
            assert a.tree == b.tree and a.editors() == b.editors() and a.handover() == b.handover()
            pair.reverse()
        report(label + " key", baseline)
        report(label + " commit", current)


if __name__ == "__main__":
    with TemporaryDirectory() as tmp:
        scene = workspace(Path(tmp), "typing")
        print("composer                   n   median      p95 (ms)")
        compare(scene, "short", "Review the notes. ")
        compare(scene, "mixed", "Review β, café and 東京.\n" * 128)
