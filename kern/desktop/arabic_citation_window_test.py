"""Check RTL drag endpoints, clipboard, quote text and source on a private socket."""

from pathlib import Path
import sys
import tempfile

from citation_window_test import bind, click, crop, message, mouse, publish, read_copy
from citation_window_test import request, saved, setup, SIZE, window


RICH = "مرحبا **hello** [رابط](https://example.com) `code`"
CASES = (
    ("forward", "**مرحبا** بالعالم", 1247, 1219, 210, "مرحبا"),
    ("reverse", "**مرحبا** بالعالم", 1219, 1247, 210, "مرحبا"),
    ("plain", "مرحبا بالعالم", 1247, 1219, 210, "مرحبا"),
    ("bidi", RICH, 1247, 1154, 210, "مرحبا hello رابط"),
    ("code", RICH, 1118, 1147, 210, "code"),
    ("ltr", "Hello **مرحبا** here", 503, 476, 210, "مرحبا"),
    ("mark", "**قَلَم** عربي", 1247, 1240, 210, "قَ"),
    ("shortcut", "مرحبا `Ctrl+A`", 1247, 1208, 210, "مرحبا Ctrl+A"),
    ("linked", "مرحبا [`code`](https://example.com)", 1247, 1213, 210, "مرحبا code"),
    ("wrap", "**مرحبا** " + "جميلة " * 26, 1247, 1216, 232, "مرحبا" + " جميلة" * 22),
)


def block(image):
    return crop(image, 438, 204, 810, 48)


def select(w, left, right, y):
    w.peer.sendall(message(7, 0, 9, 8, left*256, 210*256) + message(7, 3, 10, 11, 272, 1))
    start = w.frame()
    w.peer.sendall(message(7, 2, 11, right*256, y*256))
    drag = w.frame()
    assert block(drag) != block(start), "missing Arabic selection"
    assert crop(drag) == crop(start), "toolbar before release"
    w.peer.sendall(message(7, 3, 12, 13, 272, 0))
    ready = w.frame()
    assert crop(ready) != crop(start), "missing citation toolbar"
    return block(drag)


def check(app, root, case):
    name, body, left, right, y, text = case
    db, args = setup(app, root, body)
    expected = text.encode()
    with window(app, root, None, args=args, size=SIZE) as w:
        bind(w)
        mouse(w)
        w.key(30)
        selected = select(w, left, right, y)
        publish(w)
        w.frame()
        actual = read_copy(request(w))
        assert actual == expected, (name, actual, expected)
        added = click(w, 466, 177)
        shown = click(w, 485, 695 if name == "wrap" else 717)
        assert block(shown) == selected, (name, "source highlight")
        assert w.key(1) == added, name
        w.close()
    actual = saved(app, db, args).split(b"\n", 3)[-1]
    assert actual == b"> " + expected + b"\n\na", (name, actual, expected)


if __name__ == "__main__":
    for case in CASES:
        with tempfile.TemporaryDirectory() as directory:
            check(Path(sys.argv[1]).resolve(), Path(directory), case)
            print("PASS Arabic citation", case[0], flush=True)
