"""Exercise conditional delivery edits over a real renderer pipe."""
from contextlib import closing
from dataclasses import replace
from pathlib import Path
from shutil import copytree
from struct import pack
from tempfile import TemporaryDirectory
from unittest.mock import patch

from delivery_editor import Change, current_editor, editors
from host import Display, HERE, Workspace
from ime import Composition


def assert_change(w, change, accepted, frames):
    with patch.object(w, "request", wraps=w.request) as send, patch.object(w, "receive", wraps=w.receive) as redraw:
        assert change.apply(w) is accepted
        assert [call.args[0] for call in send.call_args_list] == [105]
        assert redraw.call_count == frames


def compare_editors(w):
    rows = editors(w.editors())
    with patch("delivery_editor.transfer_packet", side_effect=AssertionError("unexpected transfer")):
        for row in rows:
            direct = current_editor(w, row.pane)
            assert direct == row and direct.space == row.space
    return rows


def conditional(scene):
    with closing(Display(scene)) as live, closing(Display(scene)) as reference:
        w, old = live.window, reference.window
        try:
            current_editor(w, 5)
        except ValueError:
            pass
        else:
            raise AssertionError("missing pane exported")
        empty = compare_editors(w)[0]
        assert_change(w, Change(empty, ""), True, 0)
        text = "review β, café\r\n猫🦀"
        n = len(text.encode())
        assert_change(w, Change(empty, text), True, 1)
        old.send(31, 1, n, n, text)
        for v in (w, old):
            v.send(0, 1)
            v.send(29, 2)
            v.send(14, value="other")
        before = w.handover()
        source = compare_editors(w)[0]
        assert before == old.handover() and source.anchor != source.caret
        for wrong in (replace(source, project=99), replace(source, thread=99),
                      replace(source, parent=99), replace(source, pane=0), replace(source, pane=3),
                      replace(source, pane=2), replace(source, anchor=source.caret, caret=source.anchor),
                      replace(source, text="X"+text[1:]), replace(source, text=text[:-1])):
            assert_change(w, Change(wrong, ""), False, 0)
        for wrong in (replace(source, pane=-1), replace(source, anchor=-1),
                      replace(source, project=2**63), replace(source, caret=2**32)):
            assert not Change(wrong, "").apply(w)
        assert_change(w, Change(source, "must not replace"), False, 0)
        assert_change(w, Change(empty, "stale restore"), False, 0)
        assert w.handover() == before and w.tree == old.tree
        assert_change(w, Change(source, ""), True, 1)
        old.send(45, 1, source.anchor, source.caret, text)
        assert w.active == 2
        for event in (None, 2, 3):
            if event:
                for v in (w, old):
                    v.send(29, 1)
                    v.send(11, event, value="z")
            assert w.handover() == old.handover() and w.tree == old.tree and w.commands == old.commands
    print("delivery changes: exact owner, bytes and selection, inactive pane, one request, undo and redo")


def malformed(scene):
    with closing(Display(scene)) as display:
        w = display.window
        state = w.handover()
        e = compare_editors(w)[0]
        header = pack("<3q4I", e.project, e.thread, e.parent, e.pane, 0, 0, 0)
        for payload in (b"", header[:-1], header[:-4]+b"\xff"*4, header+b"\0", header+b"a\xff"):
            w.request(105, 0, 0, 0, payload)
            assert w.task.stdout.read(1) == b"\x00"
            assert w.handover() == state
        composition = Composition.begin(w)
        assert composition.preedit(w, "文字")
        assert_change(w, Change(replace(e, thread=99), ""), False, 0)
        assert_change(w, Change(e, ""), True, 0)
        assert composition.commit(w, "字")
        assert compare_editors(w)[0].text == "字"
    print("delivery changes: five malformed requests refused, stale and empty changes preserve composition")


def budget(scene):
    with closing(Display(scene)) as display:
        w = display.window
        first, second = compare_editors(w)
        half = "x"*131072
        w.send(14, value=half)
        before = w.handover()
        assert_change(w, Change(second, half+"x"), False, 0)
        assert before == w.handover()
        assert_change(w, Change(second, half), True, 1)
        a, b = compare_editors(w)
        assert a.text == b.text == half
        assert_change(w, Change(a, ""), True, 1)
        assert_change(w, Change(b, ""), True, 1)
        assert_change(w, Change(first, half*2), True, 1)
        full = compare_editors(w)[0]
        assert full.text == half*2
        assert_change(w, Change(full, ""), True, 1)
        assert not compare_editors(w)[0].text
    print("delivery changes: current shared budget, 256 KiB restore and clear, one excess byte refused")


if __name__ == "__main__":
    with TemporaryDirectory() as root:
        scene = Workspace(copytree(HERE.parent/"store/reference/store", Path(root)/"store"), editable=True)
        conditional(scene)
        malformed(scene)
        budget(scene)
