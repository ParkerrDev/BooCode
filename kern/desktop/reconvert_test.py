"""Exercise the reconversion wire and GTK preedit callbacks without a window."""
from dataclasses import dataclass
from pathlib import Path
from struct import unpack
from tempfile import TemporaryDirectory
from unittest.mock import Mock

from geometry_test import replace
from navigation_test import select
from gtk_ime import InputMethod
from host import keyboard_router, connect
from ime import Composition, delete_surrounding, surrounding
from panes_test import fixture


@dataclass(frozen=True)
class Reconversion:
    owner: object
    ticket: int
    origin: int
    anchor: int
    focus: int
    text: str
    start: int
    end: int
    utf16_start: int
    utf16_length: int
    utf16_feed: int

    @classmethod
    def read(cls, window):
        window.request(101, window.active, window.anchor, window.focus, "")
        stream = window.task.stdout
        ticket, = unpack("<I", stream.read(4))
        if not ticket:
            return None
        origin, anchor, focus, size, a, b, x, length, feed = unpack("<9I", stream.read(36))
        assert max(anchor, focus) <= size and origin + size <= 131072
        assert a <= b <= size and x + length <= size and feed <= size
        text = stream.read(size).decode()
        return cls(window, ticket, origin, anchor, focus, text, a, b, x, length, feed)

    def select(self, window, start=None, end=None):
        if start is None:
            start, end = self.start, self.end
        assert window is self.owner
        window.request(102, self.ticket, start, end, "")
        status, = unpack("<I", window.task.stdout.read(4))
        assert status in (0, 1)
        if status:
            window.receive()
        return bool(status)


def ranges(w):
    for text, a, b, target in (
        ("one two", 3, 3, (3, 3)), ("one two", 4, 4, (4, 7)),
        ("one two", 7, 7, (7, 7)), ("a.b", 1, 1, (0, 3)),
        ("🙂x\n漢字", 0, 0, (0, 4)), ("é! x", 3, 3, (3, 4)),
        ("x🙂\n漢字\ny", 9, 1, (1, 9)), ("", 0, 0, (0, 0)),
    ):
        replace(w, text)
        select(w, a, b)
        before = w.handover()
        result = Reconversion.read(w)
        assert (result.origin+result.start, result.origin+result.end) == target, result
        assert w.handover() == before
        assert result.select(w)
        assert (w.anchor, w.focus) == target
        assert not result.select(w)
    text = "first\n🙂cat!\nlast"
    replace(w, text)
    select(w, 11, 11)
    result = Reconversion.read(w)
    assert (result.origin, result.anchor, result.focus, result.text) == (6, 5, 5, "🙂cat!")
    assert (result.utf16_start, result.utf16_length, result.utf16_feed) == (2, 3, 3)
    assert result.select(w, 100, 2) and (w.anchor, w.focus) == (14, 6)
    replace(w, "語"*2000)
    select(w, 3000, 3000)
    result = Reconversion.read(w)
    assert result.origin == 1977 and len(result.text.encode()) == 2046
    replace(w, "語"*2000)
    select(w, 6000, 0)
    assert surrounding(w) is None
    result = Reconversion.read(w)
    assert result.utf16_length == 2000 and result.select(w)


def stale(w):
    replace(w, "é🙂")
    select(w, 0, 0)
    ticket = surrounding(w)[0]
    assert not Reconversion(w, ticket, 0, 0, 0, "", 0, 3, 0, 0, 0).select(w)
    assert not delete_surrounding(w, Reconversion.read(w).ticket, 0, 1)
    assert not Reconversion.read(w).select(w, 0, 1)
    old = Reconversion.read(w)
    w.send(29, 2)
    w.send(29, 1)
    assert not old.select(w)
    old = Reconversion.read(w)
    mark = Composition.begin(w)
    assert Reconversion.read(w) is None
    assert mark.preedit(w, "字") and not old.select(w)
    assert Reconversion.read(w) is None and mark.cancel(w)
    assert w.record()[1] == "é🙂".encode()


def maximum(w):
    text = "🙂"*32768
    w.send(31, 1, 131072, 0, text)
    request = Reconversion.read(w)
    assert request.text == text and request.utf16_length == 65536
    assert request.select(w) and (w.anchor, w.focus) == (0, 131072)
    handle = Composition.begin(w, reconvert=True)
    assert handle.preedit(w, "漢") and handle.commit(w, "漢")
    assert w.record()[1] == "漢".encode()
    w.send(11, 2, value="z")
    assert w.record()[1] == text.encode() and (w.anchor, w.focus) == (0, 131072)


def atomic(w):
    replace(w, "猫 hello!")
    select(w, 6, 6)
    old = Reconversion.read(w)
    before = w.handover()
    w.request(103, w.active, 0, 0, "")
    assert w.task.stdout.read(4) == bytes(4) and w.handover() == before
    handle = Composition.begin(w, reconvert=True)
    assert w.selection() == "hello" and not old.select(w)
    assert not Composition.begin(w, reconvert=True)
    assert handle.preedit(w, "世界") and handle.cancel(w)
    assert w.selection() == "hello"
    assert w.record()[1] == "猫 hello!".encode()


def gtk(w, router):
    replace(w, "a kana b")
    select(w, 5, 5)
    ctx = Mock()
    ime = InputMethod(None, lambda: ctx, Mock(), Mock(), Mock(), router=router)
    ime.focus(w)
    ctx.filter_keypress.return_value = False
    assert not ime.filter(object(), treatment=6)
    assert (w.anchor, w.focus) == (5, 5)

    def convert(event):
        ime.start(ctx)
        assert w.selection() == "kana"
        ctx.get_preedit_string.return_value = ("仮名", None, 2)
        ime.changed(ctx)
        ime.commit(ctx, "仮名")
        return True

    ctx.filter_keypress.side_effect = convert
    assert ime.filter(object(), treatment=6)
    assert w.record()[1] == "a 仮名 b".encode()
    w.send(11, 2, value="z")
    assert (w.record()[1], w.anchor, w.focus) == (b"a kana b", 2, 6)
    w.send(11, 3, value="z")
    assert w.record()[1] == "a 仮名 b".encode()
    replace(w, "word!next")
    select(w, 4, 4)

    def delete_then_convert(event):
        assert ime.retrieve(ctx) and ime.delete(ctx, -4, 4)
        ime.start(ctx)
        assert w.anchor == w.focus == 0
        ime.commit(ctx, "語")
        return True

    ctx.filter_keypress.side_effect = delete_then_convert
    assert ime.filter(object(), treatment=6)
    assert w.record()[1] == "語!next".encode()
    ime.focus(None)


if __name__ == "__main__":
    with TemporaryDirectory() as tmp:
        scene = fixture(Path(tmp), "reconvert")
        with connect(scene) as window:
            maximum(window)
        with connect(scene) as window:
            ranges(window)
            stale(window)
            atomic(window)
            with keyboard_router() as router:
                gtk(window, router)
    print("reconversion: paragraph bounds, UTF-16, word selection, tickets, GTK and undo passed")
