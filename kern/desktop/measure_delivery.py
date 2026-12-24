"""Measure submitted-draft clearing in two panes, with no provider or GTK."""
from contextlib import closing
from pathlib import Path
from tempfile import TemporaryDirectory

from delivery_editor import Change, editors
from delivery_test import workspace
from host import Display
from measure_workspace import SAMPLES, WARMUP, report, timed


def keyboard(window, before):
    """Original host protocol, including the two readbacks in Change.apply."""
    assert before in editors(window.editors())
    active = window.active
    if active != before.pane:
        window.send(29, before.pane)
    window.send(11, 2, value="a")
    window.send(6)
    if active != before.pane:
        window.send(29, active)
    return not editors(window.editors())[before.pane - 1].text


def direct(window, before):
    return Change(before, "").apply(window)


def compare(scene, label, draft, focus):
    with closing(Display(scene)) as left, closing(Display(scene)) as right:
        a, b = left.window, right.window
        baseline, current = [], []
        pair = [(a, keyboard, baseline), (b, direct, current)]
        for sample in range(WARMUP + SAMPLES):
            for window, method, rows in pair:
                if window.active != 1:
                    window.send(29, 1)
                window.send(14, value=draft)
                window.send(0, 1)
                if focus != 1:
                    window.send(29, focus)
                before = editors(window.editors())[0]
                assert before.text == draft
                changed = timed(rows, sample, method, window, before)
                assert changed and window.active == focus
            assert a.tree == b.tree and a.handover() == b.handover()
            pair.reverse()
        report(label + " keyboard", baseline)
        report(label + " direct", current)


if __name__ == "__main__":
    with TemporaryDirectory() as tmp:
        scene = workspace(Path(tmp), "clear")
        print("submitted draft            n   median      p95 (ms)")
        for name, prompt in (("short", "Check the café notes."), ("mixed", "Review β, café and 東京.\n" * 128)):
            compare(scene, name + " active", prompt, 1)
            compare(scene, name + " inactive", prompt, 2)
