"""Drive synthetic composition sequences through the compiled renderer."""
from pathlib import Path
from struct import pack, unpack_from
import subprocess
from tempfile import TemporaryDirectory
from types import SimpleNamespace
from unittest.mock import Mock, patch

import cairo

from harness_test import draw
from gtk_ime import InputMethod
from host import keyboard_router, HERE, connect
from ime import ABSENT, Composition, ranges
from panes_test import click, editors, fixture, image, point
from forms.table import parse

FROZEN = parse((HERE / "reference/ime/events.kn").read_text().split("{", 1)[1].rsplit("}", 1)[0]).rows


def prompt(w):
    return next(n for n in w.tree if n.key == f"pane-{w.active}/prompt")


def begin(w):
    handle = Composition.begin(w)
    assert handle is not None
    return handle


def trace(scene, rows):
    with connect(scene) as w:
        handle = None
        for row in rows:
            op, value, a, b, anchor, focus, caret, lo, hi, left, right, draft, shown = row
            if op == "begin":
                if value:
                    w.send(31, 1, a, b, value)
            elif op == "mark":
                handle = handle or begin(w)
                state = w.handover(), w.editors()
                pos = [len(value.encode()[:p].decode()) if p is not None else None for p in (a, b)]
                assert handle.preedit(w, value, *pos)
                assert state == (w.handover(), w.editors())
            elif op == "commit":
                handle = handle or begin(w)
                assert handle.commit(w, value) is (draft.encode() != prior)
                handle = None
            elif op == "cancel":
                assert handle.cancel(w)
                handle = None
            else:
                assert op in ("undo", "redo")
                w.send(11, 2 if op == "undo" else 3, value="z")
                handle = None
            prior = w.record()[1]
            assert prior == draft.encode(), (row, prior)
            assert unpack_from("<2I", w.handover(), 56) == (anchor, focus), row
            assert (prompt(w).text, w.focus) == (shown, caret), (row, prompt(w), w.focus)
            assert w.anchor == (caret if hi else anchor), row
            mark, _, target = ranges(w)
            assert mark == (lo, hi) and target == ((lo+left, lo+right) if right else (0, 0)), row


def parity(scene):
    starts = [i for i, row in enumerate(FROZEN) if row[0] == "begin"]
    assert len(starts) == 11 and len(FROZEN) == 74
    for i, j in zip(starts, starts[1:]+[len(FROZEN)]):
        trace(scene, FROZEN[i:j])


def lifecycle(scene):
    with connect(scene) as w:
        w.send(16, 0, 1600, 1000)
        w.send(31, 1, 5, 1, "a🙂b")
        w.send(31, 2, 4, 4, "keep")
        mark = "private 変換"
        original = w.handover(), w.editors()
        h = begin(w)
        assert Composition.begin(w) is None
        assert h.preedit(w, mark, 8)
        assert editors(w) == ["a"+mark+"b", "keep"] and w.selection() == ""
        assert click(w, "pane-1/send") == w.action(13) == ("ignore", ())
        assert click(w, "pane-1/save-draft") == ("ignore", ())
        assert original == (w.handover(), w.editors())
        with connect(scene, state=w.handover()) as other:
            assert editors(other) == ["a🙂b", "keep"] and other.selection() == "🙂"
            fresh = begin(other)
            assert fresh.ticket == h.ticket
            assert h.commit(other, "late") is None and not h.cancel(other)
            assert fresh.cancel(other)
        w.send(44, 1, 5, 0)
        assert prompt(w).text == "a"+mark+"b"
        w.send(44, 1, 0, 0)
        w.send(29, 2)
        assert editors(w) == ["a🙂b", "keep"] and h.commit(w, "late") is None
        w.send(29, 1)
        assert w.selection() == "🙂" and h.commit(w, "late") is None
        for key, mods, x, y in ((16, 0, 1600, 1000), (21, 1, *point(w, "columns-top")),
                                (20, 1, *point(w, "pane-1/prompt")), (15, 1, 0, 0)):
            h = begin(w)
            assert h.preedit(w, mark)
            w.send(key, mods, x, y)
            assert w.selection() == "🙂" and not h.preedit(w, "late")
            if key == 21:
                w.send(24)
        h = begin(w)
        assert h.preedit(w, "") and h.commit(w, "🍃")
        assert h.commit(w, "duplicate") is None
        assert editors(w) == ["a🍃b", "keep"]
        w.send(11, 2, value="z")
        assert w.selection() == "🙂" and editors(w) == ["a🙂b", "keep"]


def drawing(scene):
    with connect(scene) as w:
        h = begin(w)
        text = "a long phrase " * 35 + "\nfinal"
        assert h.preedit(w, text, len(text)-5, len(text))
        painter = draw(scene, w)
        field = painter.native[prompt(w).key]
        assert field.scroll > 0 and field.scroll == field.reveal
        lines = field.underlines
        assert {r[3] for r in lines} == {1, 2} and len(lines) > 2
        rect = painter.ime_cursor
        assert rect and rect[2] > 0 and rect[3] > 0
        assert h.commit(w, text)
        assert draw(scene, w).ime_cursor == rect
        h = begin(w)
        assert h.preedit(w, "東京", 0, 1)
        with patch.object(w, "geometry", return_value=None):
            fallback = draw(scene, w)
            assert fallback.ime_cursor
            assert w.viewport(w.active)[0] > 0
            _, (x, y, _, _), _, _ = next(item for item in fallback.prompts if item[0] == prompt(w))
            for _ in range(100):
                if w.viewport(w.active)[0] == 0:
                    break
                assert fallback.wheel(w, x+1, y+1, -1)
            assert w.viewport(w.active) == (0, True)
            width, height = w.tree[0].rect[2:]
            surface = cairo.ImageSurface(cairo.FORMAT_ARGB32, int(width), int(height))
            fallback.draw(cairo.Context(surface), w)
            assert fallback.ime_cursor is None, fallback.ime_cursor
        assert h.cancel(w)


def raw(w, event, ticket, x, y, data):
    w.task.stdin.write(pack("<5I", event, ticket, x, y, len(data)) + data)
    w.task.stdin.flush()
    assert w.task.stdout.read(4) == bytes(4)


def scalar_marks(scene):
    from io import BytesIO
    from host import composition_lines

    for data in (b"", pack("<I", 8193), pack("<I", 1), pack("<5I", 1, 0, 0, 1, 129)):
        try:
            composition_lines(BytesIO(data))
        except ValueError:
            continue
        raise AssertionError(data)
    with connect(scene) as w:
        ticket = begin(w)
        before = w.handover()
        for text in ("ä👩‍💻雪", "🙂\nabc\n", "雪abc", "abc سلام def", "སྐད་"):
            for a in range(len(text)+1):
                b = len(text)-a
                assert ticket.preedit(w, text, a, b)
                scalar = (ranges(w), w.focus, prompt(w).text)
                w.request(56, ticket.ticket, len(text[:a].encode()), len(text[:b].encode()), text)
                assert w.task.stdout.read(4) == pack("<I", 1)
                w.receive()
                assert scalar == (ranges(w), w.focus, prompt(w).text)
        for a, b in ((0, 2), (2, 0), (0, ABSENT), (ABSENT, 0)):
            raw(w, 94, ticket.ticket, a, b, "雪".encode())
        assert scalar == (ranges(w), w.focus, prompt(w).text)
        assert w.handover() == before and ticket.cancel(w)

    with connect(scene) as w:
        ticket = begin(w)
        text = "abc سلام def"
        assert ticket.preedit(w, text, 0, 5)
        field = w.geometry(None, len(text.encode()))
        if field and field.glyphs:
            # A prefix ending inside the RTL run occupies two visual spans.
            assert [box[3] for box in field.underlines] == [2, 2, 1, 1], field.underlines
            assert sum(field.underlines[0][::2]) < field.underlines[1][0]
            assert draw(scene, w).ime_cursor
            assert ticket.commit(w, text)
            committed = w.geometry(field.scroll, len(text.encode()))
            assert committed.glyphs == field.glyphs and committed.origin == field.origin
            assert not w.geometry(None, len(text.encode())).underlines
        else:
            assert ticket.cancel(w)


def refusals(scene):
    with connect("chat-black") as w:
        assert Composition.begin(w) is None
    with connect(scene) as w:
        w.send(31, 1, 1, 1, "é")
        assert Composition.begin(w) is None
        w.send(19, 3, *point(w, "pane-1/prompt"))
        raw(w, 55, 2, 3, 3, b"")
        raw(w, 55, 1, 0, 3, b"")
        h = begin(w)
        assert h.preedit(w, "ä👩‍💻", 1) and w.focus == 3
        assert h.preedit(w, "ä👩‍💻", 4) and w.focus == 6
        assert h.preedit(w, "\u0308") and ranges(w)[:2] == ((3, 5), (0, 5))
        w.request(56, h.ticket, 1, 5, "🙂文")
        assert w.task.stdout.read(4) == pack("<I", 1)
        w.receive()
        assert w.focus == 7 and ranges(w)[2] == (3, 7)
        before = w.handover()
        for event, x, y, data in ((56, 0, 0, b"\xf0\x80"), (57, 0, 0, b"ab\0c"),
                                  (56, ABSENT, 0, b"a"), (56, 0, 0, b"a"*16385),
                                  (57, 1, 0, b"bad"), (58, 0, 0, b"x"), (58, 1, 0, b"x"),
                                  (58, 2, 0, b""), (58, 1, 1, b"")):
            raw(w, event, h.ticket, x, y, data)
        assert not h.preedit(w, "abc", 4)
        assert h.commit(w, "a"*131072) is None and h.commit(w, "x"*131073) is None
        assert w.handover() == before and prompt(w).text == "é🙂文"
        assert h.cancel(w)
        newer = begin(w)
        assert not h.cancel(w) and h.commit(w, "stale") is None
        assert newer.preedit(w, "a"*16384) and newer.cancel(w)
        assert begin(w).commit(w, "a"*131069)
        assert len(w.record()[1]) == 131072
        w.send(11, 2, value="z")
        assert w.record()[1] == "é".encode()
    with connect(scene) as w:
        w.send(31, 1, 4, 4, "👩💻")
        h = begin(w)
        assert h.preedit(w, "\u200d") and ranges(w)[1] == (0, 11)
        assert h.commit(w, "\u200d") and (w.anchor, w.focus) == (11, 11)
        w.send(11, 2, value="z")
        assert w.focus == 4 and prompt(w).text == "👩💻"
        w.send(11, 3, value="z")
        assert w.focus == 11 and prompt(w).text == "👩‍💻"
        with connect(scene, state=w.handover()) as next_window:
            next_window.send(11, 2, value="z")
            assert next_window.focus == 4 and prompt(next_window).text == "👩💻"
            next_window.send(11, 3, value="z")
            assert next_window.focus == 11 and prompt(next_window).text == "👩‍💻"
    for n, body, reason in ((131073, b"", b"too large"), (5, b"z", b"short composition")):
        result = subprocess.run([HERE/"build/desktop", HERE/"reference/chat-black.kn", "--live"],
                                input=pack("<5I", 56, 1, 0, 0, n)+body, capture_output=True, timeout=10)
        assert result.returncode and reason in result.stderr, result.stderr


def history_cancel(scene, router):
    for redo in (False, True):
        with connect(scene) as w:
            im = InputMethod(object(), Mock, Mock(), Mock(), Mock(), router=router)
            im.focus(w)
            im.start(im.context)
            assert im.mark.preedit(w, "old") and im.mark.cancel(w)
            current = begin(w)
            assert current.preedit(w, "new")
            assert im.filter(object(), treatment=4+redo)
            assert prompt(w).text == "new" and current.cancel(w)
            im.focus(None)
        for text in ("", "変換"):
            with connect(scene) as w:
                im = InputMethod(object(), Mock, Mock(), Mock(), Mock(), router=router)
                im.focus(w)
                assert begin(w).commit(w, "a")
                im.start(im.context)
                assert im.mark.preedit(w, text)
                assert im.filter(object(), treatment=4+redo)
                assert not im.mark and w.record()[1] == b"a"
                assert begin(w).commit(w, "b")
                w.send(11, 2, value="z")
                assert w.record()[1] == (b"a" if text else b"")
                im.focus(None)


def gtk_callbacks(scene, router):
    deferred, redraws, notices = [], [], []
    def factory():
        ctx = Mock()
        signals = {}
        ctx.connect.side_effect = signals.__setitem__
        ctx.emit.side_effect = lambda name, *args: signals[name](ctx, *args)
        ctx.filter_keypress.side_effect = lambda event: event(ctx)
        ctx.reset.side_effect = lambda: ctx.emit("commit", "reset")
        return ctx

    def mark(ctx):
        ctx.emit("preedit-start")
        ctx.get_preedit_string.return_value = ("変換", None, 1)
        ctx.emit("preedit-changed")
        return True

    def accept(ctx):
        ctx.emit("preedit-end")
        ctx.emit("commit", "確定")
        return False

    im = InputMethod(object(), factory, lambda *args: deferred.append(args), redraws.append, notices.append, router=router)
    with connect(scene) as w:
        im.focus(w)
        w.send(31, 1, 3, 1, "abcd")
        original = w.editors()
        assert im.filter(mark) and prompt(w).text == "a変換d"
        assert w.editors() == original and not any(redraws)
        im.place((1.2, 3.7, .4, 12), SimpleNamespace)
        assert vars(im.context.set_cursor_location.call_args.args[0]) == dict(x=1, y=4, width=1, height=12)
        # An IM can retain the mark on Return or commit while reporting false.
        assert im.filter(lambda ctx: True, treatment=2) and im.mark
        assert im.filter(accept, treatment=2) and not im.mark
        assert prompt(w).text == "a確定d" and sum(redraws) == 1
        assert not im.filter(lambda ctx: False, treatment=2)
        saved = w.editors()
        for result in (False, True):
            for text in ("", "a"):
                assert im.filter(mark)
                im.context.get_preedit_string.return_value = (text, None, len(text))
                im.context.emit("preedit-changed")
                assert im.filter(mark, treatment=4+result)
                assert not im.mark and saved == w.editors()
        for action in (dict(treatment=3), dict(treatment=2)):
            assert im.filter(mark)
            assert im.filter(lambda ctx: False, **action) and not im.mark
            assert saved == w.editors()
        assert im.filter(mark)
        old = im.context
        old.emit("preedit-end")
        old.emit("commit", "終")
        assert im.filter(mark)
        callback, handle = deferred.pop()
        assert not callback(handle) and im.mark
        im.focus(None)
        assert prompt(w).text == "a確定終d" and sum(redraws) == 2
        w.send(29, 2)
        im.focus(w)
        mark(old)
        accept(old)
        im.context.emit("commit", "late")
        assert not prompt(w).text and not im.mark
        assert im.filter(lambda ctx: ctx.emit("commit", "é"))
        assert prompt(w).text == "é" and sum(redraws) == 3
        # GTK may restart preedit on the same mark before the idle
        # callback for its previous end signal gets a chance to run.
        for word in ("old", "next"):
            im.start(im.context)
            assert im.mark.preedit(w, word)
            im.end(im.context)
        earlier, latest = deferred[-2:]
        assert not earlier[0](earlier[1]) and im.mark
        assert prompt(w).text == "énext"
        assert not latest[0](latest[1]) and not im.mark
        assert prompt(w).text == "é"

        def change_focus(ctx):
            im.reset()
            im.context.emit("commit", "late")
            return False

        assert im.filter(change_focus) and prompt(w).text == "é"
        assert im.filter(mark)
        assert not im.filter(lambda ctx: False) and im.mark
        assert im.filter(lambda ctx: False, cancel_miss=True) and not im.mark
        assert im.filter(mark)
        im.context.get_preedit_string.return_value = ("a" * 16385, None, 0)
        im.context.emit("preedit-changed")
        assert not im.mark and len(notices) == 1 and prompt(w).text == "é"
        im.focus(None)
    print("ime: GTK filtering, candidate position, focus loss, stale callbacks and isolated commits passed")


if __name__ == "__main__":
    with TemporaryDirectory() as root:
        scene = fixture(Path(root), "ime")
        before = image(scene)
        parity(scene)
        lifecycle(scene)
        with keyboard_router() as router:
            history_cancel(scene, router)
        with keyboard_router() as router:
            gtk_callbacks(scene, router)
        drawing(scene)
        scalar_marks(scene)
        refusals(scene)
        assert image(scene) == before
    print(f"ime: {len(FROZEN)} pinned Rune states, pane and renderer isolation, geometry, refusal and undo passed")
