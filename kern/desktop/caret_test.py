"""Read-only, field-local caret geometry against the pinned Rust text system."""
import json
from pathlib import Path
import struct
import subprocess
from tempfile import TemporaryDirectory

from geometry_test import caret, field, replace
from host import connect


def query(window, anchor, focus, scroll=0, *, managed=False):
    window.request(88 if managed else 36, scroll, anchor, focus, "")
    header = window.task.stdout.readline(384)
    if header == b"-1\n":
        return header
    values = list(map(int, header.split()))
    assert header.endswith(b"\n") and len(values) == 15, header
    assert 0 < values[0] <= min(values[1], 746)
    lines = [window.task.stdout.readline(320) for _ in range(values[0])]
    assert all(line.endswith(b"\n") and len(line.split()) == 12 for line in lines)
    return header + b"".join(lines)


def geometry(window, anchor, focus, scroll=0):
    reply = query(window, anchor, focus, scroll)
    assert reply != b"-1\n", (anchor, focus, scroll)
    return [tuple(map(int, line.split())) for line in reply.splitlines()]


def replay():
    rows = Path("reference/carets.kn").read_text().split("\n")[2:-2]
    assert len(rows) == 369
    previous = None
    lines = 0
    managed = 0
    with connect("split-black") as window:
        for row in rows:
            text, stop = json.JSONDecoder().raw_decode(row.lstrip())
            a, b, scroll, frozen = row.lstrip()[stop:].split(maxsplit=3)
            if text != previous:
                if previous is not None:
                    assert before == window.handover()
                replace(window, text)
                previous = text
                before = window.handover()
                assert field(window)[2] == 780*64
            actual = query(window, int(a), int(b), int(scroll))
            expected = json.loads(frozen).encode()
            assert actual == expected, (text[:30], a, b, scroll, actual, expected)
            # Start at the same origin as the Rune capture. Compare its
            # reveal target, then every visible byte at that offset.
            if int(scroll) == 0:
                window.viewport(0)
                target = int(expected.splitlines()[0].split()[5])
                translated = query(window, int(a), int(b), managed=True)
                assert window.viewport(window.active) == (target / 64, False)
                assert translated == query(window, int(a), int(b), target)
                assert query(window, int(a), int(b), managed=True) == translated
                managed += 1
            lines += actual.count(b"\n") - 1
        assert before == window.handover()
    assert managed == 264
    return len(rows), lines


def round_trip():
    with connect("split-black") as window:
        for cluster in ("é", "e\u0301", "👩\u200d💻", "🇫🇷", "a" + "\u0301"*8):
            replace(window, "A" + cluster + "B")
            x, y, *_ = field(window)
            end = 1 + len(cluster.encode())
            for pos in (0, 1, end, end+1):
                header, line = geometry(window, pos, pos)
                assert caret(window, x + header[7], y + header[8]) == pos
                assert line[-4:] == (0, 0, 0, 0)
            for pos in range(2, end):
                assert query(window, 0, pos) == query(window, pos, end) == b"-1\n"
            forward, selected = geometry(window, 1, end)
            backward, reversed_line = geometry(window, end, 1)
            assert selected == reversed_line and selected[-2] > 0
            assert backward[7] < forward[7]
        replace(window, "a\r\nb")
        assert query(window, 2, 2) == b"-1\n"
        assert query(window, 0, 5) == query(window, 0xffffffff, 0) == b"-1\n"
        assert query(window, 0, 0, 0xffffffff) == b"-1\n"
        for text in ("a\tb", "abc אב", "ไทย"):
            replace(window, text)
            assert query(window, 0, 0) == b"-1\n"
    with connect("welcome-black") as window:
        assert query(window, 0, 0) == b"-1\n"


def detached():
    original = Path("reference/chat-black.kn").read_text()
    with TemporaryDirectory() as directory:
        scene = Path(directory) / "page.kn"
        scene.write_text(original + """
table revision {
  depth older redo role body
  0 0 0 "user" "one\\ntwo"
}
""")
        with connect(scene) as window:
            x, y, _, _, view = field(window, 1)
            header, first, second = geometry(window, 0, 4, 64)
            assert view > 44*64 and header[3:6] == (view, 0, 0)
            assert first[3] == 0 and second[3] == header[8] == 22*64
            assert caret(window, x, y + 22*64 - 1) == 0
            assert caret(window, x, y + 22*64) == 4
        scene.write_text(original + """
table drafts {
  id body
}
table sent {
  older more query
  0 0 "abc"
}
""")
        with connect(scene) as window:
            # The short search field fits its line. The surrounding padded
            # container centers the field in the search row.
            x, y, _, _, view = field(window, 1)
            node = next(n for n in window.tree if n.key == "pane-1/prompt")
            _, top, _, height = window.tree[node.parent].rect
            header, first = geometry(window, 0, 3)
            assert window.tree[0].key == "sent" and view == 22*64
            assert first[3] == header[8] == 0 and header[3] == view
            assert y + view//2 == round((top + height/2)*64)
            assert caret(window, x + header[7], y + view//2) == 3


def long_field():
    with connect("split-black") as window:
        replace(window, "x\n"*32768 + "z")
        before = window.handover()
        initial, *lines = geometry(window, 0, 65537)
        assert initial[:2] == (4, 32769) and len(lines) == 4
        assert initial[-4:] == (0, 0, 0, 0)
        target = initial[5]
        assert target == initial[2] - initial[3]
        assert window.reveal(initial[8]/64, 22, initial[3]/64) == target/64
        revealed, *lines = geometry(window, 0, 65537, target)
        assert revealed[4:6] == (target, target)
        assert revealed[-4:] == revealed[7:11]
        assert lines[-1][1:3] == (65536, 65537)
        assert geometry(window, 65537, 0, target)[0][5] == 0
        assert before == window.handover()
        x, y, *_ = field(window, 1)
        window.send(19, 0, x//64 + 1, y//64 + 1)
        assert window.active == 1 and query(window, 0, 65537) == b"-1\n"
        assert geometry(window, 0, 0)[0][1] == 2


def malformed():
    for packet in [struct.pack("<5I", 36, 0, 0, 0, 1) + b"x", struct.pack("<4I", 36, 0, 0, 0)]:
        result = subprocess.run(["build/desktop", "reference/compact-black.kn", "--live"],
                                input=packet, capture_output=True, timeout=5)
        assert result.returncode == 2 and result.stderr


if __name__ == "__main__":
    count, total = replay()
    round_trip()
    detached()
    long_field()
    malformed()
    print(f"desktop carets: {count} Rune replies, {total} lines, reveal, clipping and refusals passed")
