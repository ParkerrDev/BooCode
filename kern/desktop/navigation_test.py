"""Replay pinned Rune visual editor snapshots in the live desktop task."""
import json
from pathlib import Path
from shutil import copytree
import subprocess
from tempfile import TemporaryDirectory
from struct import pack, unpack

from caret_test import geometry
from geometry_test import caret, field, replace
from host import Workspace, connect


def visual(w):
    w.request(37, 0, 0, 0, "")
    raw = w.task.stdout.readline(224)
    state = tuple(map(int, raw.split()))
    assert raw == ("\t".join(map(str, state)) + "\n").encode()
    assert len(state) == 12 or state == (-1,)
    return state


def select(w, anchor, focus):
    x, y, *_ = field(w, w.active)
    point = (x//64 + 1, y//64 + 1)
    w.send(19, anchor, *point)
    if focus != anchor:
        w.send(20, focus, *point)
    assert (w.anchor, w.focus) == (anchor, focus)


def blocks(text, size):
    return list(zip(*[iter(map(int, text.split()))]*size, strict=True))


def replay():
    rows = Path("reference/navigation/keys.kn").read_text().split("\n")[2:-2]
    assert len(rows) == 190
    previous = None
    total = 0
    with connect("split-black") as w:
        for row in rows:
            text, end = json.JSONDecoder().raw_decode(row.lstrip())
            a, b, side, rest = row.lstrip()[end:].split(maxsplit=3)
            keys, end = json.JSONDecoder().raw_decode(rest)
            expected = blocks(json.loads(rest[end:]), 12)
            if text != previous:
                replace(w, text)
                previous = text
                assert field(w)[2] == 780*64
            if side == "1":
                x, y, width, *_ = field(w)
                if a != b:
                    select(w, int(a), int(a))
                w.send(38 if a == b else 39, 0, x+width-1, y)
                assert visual(w)[:4] == (int(a), int(b), 1, -1)
            else:
                assert side == "0"
                select(w, int(a), int(b))
            for i, ((key, mods), snapshot) in enumerate(zip(blocks(keys, 2), expected, strict=True)):
                w.send(key, mods)
                actual = visual(w)
                assert actual == snapshot, (text[:32], a, b, keys, i, actual, snapshot)
                assert (w.anchor, w.focus) == snapshot[:2]
                header = geometry(w, w.anchor, w.focus)[0]
                x, = unpack("<f", pack("<i", snapshot[5]))
                assert header[6:8] == (snapshot[4], int(x*64 + 0.5)), (text[:32], snapshot, header)
                total += 1
            assert w.record()[1] == text.encode()
    assert total == 955
    return total


def wrapped():
    with connect("split-black") as w:
        replace(w, "abcdefgh"*58)
        x, y, width, _, view = field(w)
        end = geometry(w, 0, 0)[1][2]
        right = x + width - 1
        assert end == caret(w, right, y) == caret(w, x, y+22*64)
        w.send(38, 0, right, y)
        upstream = visual(w)
        assert upstream[:5] == (end, end, 1, -1, 0)
        assert geometry(w, end, end)[0][6] == 0
        assert geometry(w, 0, end)[0][6] == 1
        for scroll, px, py in [(0, x-1, y), (0, x, y+view), (2**31, x, y)]:
            w.send(38, scroll, px, py)
            assert visual(w) == upstream
        w.send(38, 22*64, x, y)
        assert visual(w)[:5] == (end, end, 0, -1, 1)
        w.send(4, 10)
        w.send(39, 0, right, y)
        assert visual(w)[:5] == (0, end, 1, -1, 0)
        w.send(3, 1)
        # Shift retains affinity. The desktop pin starts on the downstream row.
        assert visual(w)[:5] == (0, geometry(w, 0, 0)[2][2], 1, 0, 1)
        w.send(4, 10)
        w.send(5)
        assert visual(w)[:5] == (end, end, 0, -1, 1)
        w.send(4)
        assert w.focus == end
        w.send(16, 0, 1400, 800)
        assert visual(w)[4] == geometry(w, end, end)[0][6]
        w.send(4, 10)
        w.send(5)
        assert w.focus == geometry(w, 0, 0)[1][2] != end
        other_x, other_y, *_ = field(w, 1)
        w.send(38, 0, other_x, other_y)
        assert w.active == 1 and w.anchor == w.focus == 0


def boundaries():
    with connect("split-black") as w:
        for text in ("👩\u200d💻", "🇫🇷", "a" + "\u0301"*8, "e\ufe0f"):
            replace(w, "a\n" + text + "\na")
            select(w, 1, 1)
            w.send(3, 1)
            assert w.anchor == 1 and w.focus in (2, 2+len(text.encode()))
            assert visual(w)[4] == 1
        for size in (65536, 65537):
            text = "abcd\nx\nabcd\n"
            replace(w, text + "i"*(size-len(text)-1) + "\n")
            select(w, 3, 3)
            w.send(3)
            assert w.anchor == w.focus == 6
            assert (visual(w) == (-1,)) == (size > 65536)
            w.send(3, 1)
            assert (w.anchor, w.focus) == (6, 10)
            w.send(4)
            assert w.anchor == w.focus == 7
            w.send(5, 1)
            assert (w.anchor, w.focus) == (7, 11)
            w.send(5, 10)
            w.send(2)
            assert w.focus == geometry(w, w.focus, w.focus, 2**31-1)[-2][1]
            w.send(3)
            assert w.focus == size
            w.send(3, 1)
            assert w.anchor == w.focus == size


def transfer(root):
    scene = Workspace(copytree("../store/reference/store", root/"workspace"), editable=True)
    with connect(scene) as w:
        replace(w, "abcdefgh\nx\nabcdefgh")
        select(w, 6, 6)
        w.send(3)
        first = visual(w)
        assert first[3] > first[5] and first[1] == 10
        w.send(29, 2)
        replace(w, "abc")
        x, y, width, *_ = field(w, 2)
        w.send(38, 0, x+width-1, y)
        second = visual(w)
        assert second[2:4] == (1, -1)
        state = w.handover()
    end = int.from_bytes(state[:4], "little")
    bad = bytearray(state)
    bad[end+24:end+28] = (2**32-1).to_bytes(4, "little")
    try:
        with connect(scene, state=bad):
            raise AssertionError("accepted invalid preferred column")
    except ValueError as error:
        assert "invalid editor column" in str(error)
    subprocess.run(["build/store", scene.directory, "save-layout", "11", "2"],
                   check=True, capture_output=True, timeout=10)
    with connect(scene, state=state) as w:
        assert w.active == 1 and visual(w) == second
        w.send(29, 2)
        assert visual(w) == first
        w.send(3)
        assert w.anchor == w.focus == 17
        w.send(12, value="!")
        assert visual(w)[2:4] == (0, -1)
        w.send(2)
        w.send(11, 2, value="z")
        assert visual(w)[:4] == (17, 17, 0, -1)
        w.send(2, 1)
        w.send(11, 3, value="z")
        assert visual(w)[:4] == (18, 18, 0, -1)
        w.send(12, value="a")
        w.send(5)
        w.send(12, value="b")
        w.send(11, 2, value="z")
        assert w.record()[1] == b"abcdefgh\nx\nabcdef!agh"
        for key, mods in [(0, 0), (1, 10), (4, 0), (5, 10), (11, 2)]:
            w.send(2)
            assert visual(w)[3] >= 0
            w.send(key, mods, value="a" if key == 11 else "")
            assert visual(w)[2:4] == (0, -1)


def refusal(root):
    with connect("split-black") as w:
        for text in ("abc אב", "ไทย", "a\tb", "a\u202eb"):
            replace(w, text)
            assert visual(w) == (-1,)
            state = w.handover()
            w.send(2, 1)
            assert w.action(19) == ("warning", (4,)) and w.handover() == state
            w.send(4, 10)
            assert w.anchor == w.focus == 0
        replace(w, "abc")
        for args in [(1, 0, 0), (0, 1, 0), (0, 0, 1)]:
            w.request(37, *args, "")
            assert w.task.stdout.readline(32) == b"-1\n"
        assert visual(w)[:2] == (3, 3)
    for key, mods, data in [(37, 0, b"x"), (38, 0, b"x"), (2, 32, b""), (3, 0, b"x")]:
        result = subprocess.run(["build/desktop", "reference/compact-black.kn", "--live"],
                                input=pack("<5I", key, mods, 0, 0, len(data))+data,
                                capture_output=True, timeout=5)
        assert result.returncode == 2 and result.stderr
    scene = root/"revision.kn"
    scene.write_text(Path("reference/chat-black.kn").read_text()+"""
table revision {
  depth older redo role body
  1 1 0 "user" "one\\ntwo"
}
""")
    with connect(scene) as w:
        w.send(4, 10)
        w.send(3, 1)
        assert visual(w)[:2] == (0, 4)
        w.send(12, value="!")
        assert visual(w)[:2] == (0, 4)


if __name__ == "__main__":
    wrapped()
    boundaries()
    with TemporaryDirectory() as folder:
        transfer(Path(folder))
        refusal(Path(folder))
    print(f"desktop navigation: {replay()} Rust steps and neighbors, wraps, history, reflow and refusals passed")
