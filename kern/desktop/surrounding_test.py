"""Committed context, GTK scalar deletion and stale callback refusal."""
from pathlib import Path
from tempfile import TemporaryDirectory
from unittest.mock import Mock

from gtk_ime import InputMethod
from host import keyboard_router, connect
from ime import Composition, delete_surrounding, surrounding
from panes_test import fixture, image


def deletion(scene):
    for text, a, b, offset, count, expected, caret in (
        ("a😀b👋c", 5, 5, -1, 1, "ab👋c", 1),
        ("ab👋c", 2, 2, 0, 1, "abc", 2),
        ("abcde", 4, 2, -1, 1, "acde", 1),
        ("a👩‍💻b", 12, 12, -3, 3, "ab", 1),
        ("a\r\nb", 3, 3, -2, 2, "ab", 1),
        ("é🍃z", 3, 3, -2, 3, "z", 0),
        ("🍃abc", 0, 0, 2, 1, "🍃ac", 0),
    ):
        with connect(scene) as w:
            w.send(31, 1, a, b, text)
            ticket, start, anchor, focus, body = surrounding(w)
            assert (start, anchor, focus, body) == (0, a, b, text)
            assert delete_surrounding(w, ticket, offset, count)
            assert not delete_surrounding(w, ticket, offset, count)
            assert (w.record()[1], w.anchor, w.focus) == (expected.encode(), caret, caret)
            w.send(11, 2, value="z")
            assert (w.record()[1], w.anchor, w.focus) == (text.encode(), a, b)
            w.send(11, 3, value="z")
            assert (w.record()[1], w.anchor, w.focus) == (expected.encode(), caret, caret)


def refusal(scene):
    with connect("chat-black") as w:
        assert surrounding(w) is None
    with connect(scene) as w:
        w.send(31, 1, 12, 12, "a👩‍💻b")
        before = w.handover()
        for offset, count in ((-1, 1), (0, 2), (-6, 1), (-3, 2), (0, 0), (0, -1),
                              (0, 4097), (-4097, 1), (4097, 1), (1 << 32, 1),
                              (-(1 << 32), 1), (0, (1 << 32) + 1)):
            ticket = surrounding(w)[0]
            assert not delete_surrounding(w, ticket, offset, count)
            assert not delete_surrounding(w, ticket, 0, 1)
            assert w.handover() == before
        ticket = surrounding(w)[0]
        w.send(29, 2)
        w.send(29, 1)
        assert not delete_surrounding(w, ticket, 0, 1)
        ticket = surrounding(w)[0]
        mark = Composition.begin(w)
        assert mark.preedit(w, "漢字")
        assert surrounding(w) is None
        assert not delete_surrounding(w, ticket, 0, 1)
        assert mark.cancel(w)
        assert w.record()[1] == "a👩‍💻b".encode()


def origin(scene):
    with connect(scene) as w:
        w.send(31, 1, 0, 0, "a"*6144)
        assert surrounding(w)[1:] == (0, 0, 0, "a"*4096)
        for at, start in ((3584, 0), (3585, 1537), (3584, 1537), (6144, 4096)):
            x, y, _, _ = next(n.rect for n in w.tree if n.key == "pane-1/prompt")
            w.send(19, at, int(x)+2, int(y)+2)
            ticket, base, a, b, body = surrounding(w)
            assert (base, a, b) == (start, at-start, at-start), (base,a,b,at,start)
            assert len(body) == min(4096, 6144-start)
            assert not delete_surrounding(w, ticket, -a-1, 1)
        w.send(11, 2, value="a")
        assert surrounding(w) is None


def callbacks(scene, router):
    ctx = Mock()
    signals = {}
    ctx.connect.side_effect = signals.__setitem__
    ctx.filter_keypress.side_effect = lambda handler: handler()
    changes = []
    busy = False
    im = InputMethod(object(), lambda: ctx, Mock(), changes.append, Mock(), router=router, available=lambda: not busy)
    with connect(scene) as w:
        w.send(31, 1, 5, 1, "a😀b")
        im.focus(w)
        read, delete = signals["retrieve-surrounding"], signals["delete-surrounding"]
        assert read(ctx)
        ctx.set_surrounding_with_selection.assert_called_once_with("a😀b", -1, 1, 5)
        for callback in (lambda: read(ctx), lambda: delete(ctx, 0, 1)):
            busy = True
            assert not callback()
            busy = False
            assert not delete(ctx, 0, 1)
            assert w.record()[1] == "a😀b".encode() and not changes
            assert read(ctx)
        w.send(29, 2)
        assert not delete(ctx, 0, 1)
        w.send(29, 1)
        assert im.filter(lambda: delete(ctx, 0, 1))
        assert w.record()[1] == b"ab" and changes == [True]
        assert read(ctx)
        im.focus(None)
        assert not read(ctx) and not delete(ctx, 0, 1)
        assert w.record()[1] == b"ab" and changes == [True]


with TemporaryDirectory() as root:
    workspace = fixture(Path(root), "surrounding")
    original = image(workspace)
    deletion(workspace)
    refusal(workspace)
    origin(workspace)
    with keyboard_router() as router:
        callbacks(workspace, router)
    assert image(workspace) == original
print("IME context, scalar deletion, undo, clipping, focus and stale callbacks passed")
