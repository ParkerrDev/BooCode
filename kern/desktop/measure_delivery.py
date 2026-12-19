"""Measure submitted-draft clearing in two panes, with no provider or GTK."""
from contextlib import closing
from pathlib import Path
from tempfile import TemporaryDirectory

from delivery_editor import Change, current_editor
from delivery_test import workspace
from host import Display
from measure_workspace import SAMPLES, WARMUP, report, timed


def keyboard(window, before):
    """Keyboard clearing with a selected-pane read before and after."""
    assert before == current_editor(window, before.pane)
    active = window.active
    if active != before.pane:
        window.send(29, before.pane)
    window.send(11, 2, value="a")
    window.send(6)
    if active != before.pane:
        window.send(29, active)
    return not current_editor(window, before.pane).text


def readback(window, before):
    """Previous event 45 with host-side validation before and after."""
    current = current_editor(window, before.pane)
    if before != current or not before.text:
        return False
    window.send(45, before.pane, before.anchor, before.caret, before.text)
    return not current_editor(window, before.pane).text


def direct(window, before):
    return Change(before, "").apply(window)


def compare(scene, label, draft, focus):
    with closing(Display(scene)) as left, closing(Display(scene)) as middle, closing(Display(scene)) as right:
        a, b, c = left.window, middle.window, right.window
        baseline, previous, current = [], [], []
        runs = [(a, keyboard, baseline), (b, readback, previous), (c, direct, current)]
        for sample in range(WARMUP + SAMPLES):
            for window, method, rows in runs:
                if window.active != 1:
                    window.send(29, 1)
                window.send(14, value=draft)
                window.send(0, 1)
                if focus != 1:
                    window.send(29, focus)
                before = current_editor(window, 1)
                assert before.text == draft
                changed = timed(rows, sample, method, window, before)
                assert changed and window.active == focus
            assert a.tree == b.tree == c.tree and a.handover() == b.handover() == c.handover()
            runs.append(runs.pop(0))
        report(label + " keyboard", baseline)
        report(label + " readback", previous)
        report(label + " conditional", current)


if __name__ == "__main__":
    with TemporaryDirectory() as tmp:
        scene = workspace(Path(tmp), "clear")
        print("submitted draft            n   median      p95 (ms)")
        for name, prompt in (("short", "Check the café notes."), ("mixed", "Review β, café and 東京.\n" * 128)):
            compare(scene, name + " active", prompt, 1)
            compare(scene, name + " inactive", prompt, 2)
