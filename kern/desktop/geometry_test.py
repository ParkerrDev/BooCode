"""Query the live renderer directly. No painter, display or platform fonts."""
import json
from pathlib import Path
import struct
import subprocess
from tempfile import TemporaryDirectory

from host import connect


def caret(window, x, y, scroll=0):
    window.request(34, scroll, x, y, "")
    reply = window.task.stdout.readline(16)
    assert reply.endswith(b"\n") and reply == f"{int(reply)}\n".encode(), reply
    return int(reply)


def field(window, pane=2):
    node = next(n for n in window.tree if n.key == f"pane-{pane}/prompt")
    assert node.role == 5
    x, y, width, height = node.rect
    view = min(height, window.tree[node.parent].rect[3])
    return tuple(round(v * 64) for v in (x, y, width, height, view))


def replace(window, text):
    window.send(11, 2, value="a")
    window.send(14, value=text)
    assert window.anchor == window.focus == len(text.encode())


def pinned_lines():
    # U+2028 and U+2029 are part of the text, never table separators.
    rows = Path("reference/geometry.kn").read_text().split("\n")[2:-2]
    assert len(rows) == 10
    total = 0
    with connect("split-black") as window:
        for row in rows:
            text, end = json.JSONDecoder().raw_decode(row.lstrip())
            points = list(map(int, json.loads(row.lstrip()[end:]).split()))
            replace(window, text)
            x, y, w, h, view = field(window)
            assert w == 780 * 64 and view > 0
            before = window.handover()
            for dx, dy, expected in zip(*[iter(points)] * 3, strict=True):
                # Place the target inside the clipped field using the smallest
                # scroll that puts it in its upper half, up to the last line.
                scroll = min(max(0, dy - view // 2), h - view)
                assert 0 <= dy - scroll < view
                actual = caret(window, x + dx, y + dy - scroll, scroll)
                assert actual == expected, (text[:36], dx, dy, scroll, actual, expected)
                total += 1
            assert window.handover() == before
    assert total == 1276
    return total


def directed():
    rows = Path("reference/split-black.pointer.kn").read_text().splitlines()[2:-1]
    assert len(rows) == 8
    with connect("split-black") as window:
        for row in rows:
            key, x, y, pane, anchor, focus = map(int, row.split())
            offset = caret(window, 64 * x, 64 * y)
            assert offset == focus, (row, offset)
            window.send(key, offset, x, y)
            assert (window.active, window.anchor, window.focus) == (pane, anchor, focus), row
        replace(window, "éZ\na\u0301b")
        x, y, *_ = field(window, 1)
        for key, dx, dy in [(19, 6, 26), (20, 6, 5)]:
            offset = caret(window, x + dx*64, y + dy*64)
            window.send(key, offset, x//64 + dx, y//64 + dy)
        assert (window.anchor, window.focus) == (7, 2)
        window.send(12, value="!")
        assert window.record()[1] == "é!b".encode()
        window.send(11, 2, value="z")
        assert (window.anchor, window.focus) == (7, 2)


def boundaries():
    with connect("split-black") as window:
        replace(window, "é\n" * 11 + "last")
        x, y, w, h, view = field(window)
        assert h > view == 84 * 64
        assert caret(window, x, y, 22*64 - 1) == 0
        assert caret(window, x, y, 22*64) == 3
        assert caret(window, x, y+view-1, h-view) == 33
        assert caret(window, x+w-1, y+view-1, h) == 37
        for px, py in [(x-1, y), (x, y-1), (x+w, y), (x, y+view), (0, 0),
                       (0xffffffff, y), (x, 0xffffffff)]:
            assert caret(window, px, py) == -1
        assert caret(window, x, y, 0xffffffff) == -1
        # Querying another prompt neither focuses it nor transfers its scroll.
        other_x, other_y, *_ = field(window, 1)
        assert caret(window, other_x, other_y, h-view) == 0
        assert caret(window, x, y) == 0 and window.active == 2
        replace(window, "")
        x, y, *_ = field(window)
        assert caret(window, x, y) == 0
        for text in ("👩\u200d💻", "🇫🇷", "a" + "\u0301" * 8, "e\ufe0f"):
            replace(window, text)
            x, y, *_ = field(window)
            hits = {caret(window, x + dx*64, y) for dx in range(33)}
            assert hits == {0, len(text.encode())}, (text, hits)
        for text in ("abc אב", "ไทย", "a\tb", "a\u202eb"):
            replace(window, text)
            x, y, *_ = field(window)
            assert caret(window, x, y) == -1
        replace(window, "x" * 65537)
        x, y, w, h, view = field(window)
        assert caret(window, x+w-1, y+view-1, h-view) == 65537
        window.send(16, 0, 620, 700)
        x, y, *_ = field(window)
        assert caret(window, x, y) == 0
        wrapped = "ab" * 800
        replace(window, wrapped)
        x, y, w, h, view = field(window)
        assert h > view
        second = caret(window, x, y + 22*64)
        assert 0 < second < len(wrapped)
        assert caret(window, x + w - 1, y) == second
        assert caret(window, x + w - 1, y + view - 1, h-view) == len(wrapped)
    with connect("welcome-black") as window:
        assert caret(window, 320*64, 200*64) == -1


def tall_field():
    with TemporaryDirectory() as directory:
        scene = Path(directory) / "page.kn"
        scene.write_text(Path("reference/chat-black.kn").read_text() + """
table drafts {
  seq parallel body
  1 0 "one\\ntwo"
}
table undo {
  id edit
}
table shelf {
  title more older
  "Labels" 0 0
}
""")
        with connect(scene) as window:
            window.send(32, 1)
            x, y, _, h, view = field(window, 1)
            assert h == view and h > 44*64
            assert window.tree[0].key == "project-drafts"
            middle = y + 22*64
            assert caret(window, x, middle-1) == 0
            assert caret(window, x, middle) == 4
            assert caret(window, x, middle-1, 64) == 0
            assert caret(window, x, middle, 64) == 4
            assert caret(window, x, y + view//2 - 1) == 4
            assert caret(window, x, y + view//2) == 4


def malformed():
    for packet in [struct.pack("<5I", 34, 0, 0, 0, 1) + b"a", struct.pack("<4I", 34, 0, 0, 0)]:
        result = subprocess.run(["build/desktop", "reference/compact-black.kn", "--live"],
                                input=packet, capture_output=True, timeout=5)
        assert result.returncode == 2 and result.stderr


if __name__ == "__main__":
    count = pinned_lines()
    directed()
    boundaries()
    tall_field()
    malformed()
    print(f"desktop pointer: {count} Rune hits, 8 split presses, selection, clipping, scroll and refusals passed")
