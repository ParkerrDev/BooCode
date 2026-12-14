"""Replay Unicode 18 edges through the compiled task, its session and private PTYs."""
from pathlib import Path
import shutil
import subprocess
import sys

from compare import DOWN, HERE, LEFT, ORACLE, QUIT, RIGHT, TAB, UP, synthetic
from editor_test import (ALL, BACK, BEGIN, CLEAR, DELETE, END, SHIFT_LEFT, SHIFT_RIGHT,
                         START, editor, identity, image, saved)
from pty_test import window
from rune.grapheme.cases import official
import terminal


def expect(private, store, data, a, b, thread=2):
    row = saved(private, store).get(thread)
    if not data:
        assert row is None
        return
    assert row and row[-1].encode() == data and row[-3:-1] == (a, b), (
        thread, data[:40], len(data), a, b, row and (row[-3:-1], row[-1][:40]))


def rust_cases():
    for line in (ORACLE / "grapheme.out").read_text().splitlines():
        label, pop, *offsets, payload = line.split()
        if label == "cross":
            data = b"x"*65533 + "👩🏽‍💻z".encode()
        elif label == "full":
            data = ("a" + "\u0301"*65535 + "z").encode()
        else:
            assert label == "text"
            data = bytes.fromhex(payload)
        stops = list(map(int, offsets))
        assert stops[0] == 0 and stops[-1] == len(data)
        assert int(pop) == len(data.decode()[:-1].encode())
        yield label, data, stops, int(pop)


def movement(root):
    private = root / "grapheme-session"
    store = synthetic(root, "grapheme-store")
    actions = differences = 0
    with editor(private, store, 2) as send:
        for label, data, stops, pop in rust_cases():
            if label != "text":
                continue
            differences += pop != stops[-2]
            for i, (a, b) in enumerate(zip(stops, stops[1:])):
                setup = ALL + BEGIN + data + END + START + RIGHT*i
                send(setup + SHIFT_RIGHT, selected=None)
                expect(private, store, data, a, b)
                send(RIGHT + SHIFT_LEFT, selected=None)
                expect(private, store, data, b, a)
                send(LEFT + RIGHT)
                expect(private, store, data, b, b)
                send(BACK)
                rest = data[:a] + data[b:]
                expect(private, store, rest, a, a)
                send(setup + DELETE)
                expect(private, store, rest, a, a)
                actions += 5
    assert differences > 0
    print(f"terminal graphemes: {actions} Rust edge and deletion checks, {differences} scalar pop differences")


def conformance(root):
    private = root / "break-session"
    store = synthetic(root, "break-store")
    total = refused = moves = 0
    with editor(private, store, 2) as send:
        send(b"initial")
        for text, stops in official(18):
            total += 1
            data = text.encode()
            if b"\0" in data:
                before = image(private, store).read_bytes()
                send(BEGIN + data + END)
                assert image(private, store).read_bytes() == before
                refused += 1
                continue
            send(ALL + BEGIN + data + END)
            for pos in reversed(stops[:-1]):
                send(LEFT)
                expect(private, store, data, pos, pos)
                moves += 1
            for pos in stops[1:]:
                send(RIGHT)
                expect(private, store, data, pos, pos)
                moves += 1
    assert total == 853
    print(f"terminal graphemes: {total} Unicode 18 break cases, {moves} motions, {refused} NUL refusals")


def big(root):
    private = root / "large-clusters"
    store = synthetic(root, "large-cluster-store")
    for label, data, stops, _ in rust_cases():
        if label == "text":
            continue
        with editor(private, store, 2) as send:
            send(ALL + BEGIN, selected=None)
            for start in range(0, len(data), 4096):
                send(data[start:start+4096], selected=None)
            rows = send(END)
            expect(private, store, data, len(data), len(data))
            if label == "full":
                assert rows[0, 20][1] == "> …z▏"
                assert "limit" in send(b"!")[0, 21][1]
            send(LEFT + SHIFT_LEFT, selected=None)
            expect(private, store, data, stops[-2], stops[-3])
        with editor(private, store, 11, 2) as send:
            send(selected=None)
            send(RIGHT + LEFT)
            expect(private, store, data, stops[-3], stops[-3])
            send(DELETE)
            expect(private, store, data[:stops[-3]] + b"z", stops[-3], stops[-3])
            send(CLEAR)
    print("terminal graphemes: crossing byte 65536, full 128 KiB, restored backwards selection and overflow")


def splice(root):
    private = root / "splices"
    store = synthetic(root, "splice-store")
    with editor(private, store, 2) as send:
        for prefix, insert, result in (
            ("👩💻", "\u200d", "👩‍💻"),
            ("👩x💻", "\u200d", "👩‍💻"),
            ("कक", "\u094d", "क्क"),
            ("\u0301", "a", "a\u0301"),
        ):
            send(ALL + prefix.encode() + LEFT)
            if "x" in prefix:
                send(SHIFT_LEFT, selected=["x"])
            send(insert.encode())
            n = len(result.encode())
            expect(private, store, result.encode(), n, n)
            send(BACK)
            expect(private, store, b"", 0, 0)
        send("🇺x🇸".encode() + LEFT + BACK)
        expect(private, store, "🇺🇸".encode(), 8, 8)
        send(ALL + "🇦🇧🇨🇩".encode() + START + "🇫".encode())
        expect(private, store, "🇫🇦🇧🇨🇩".encode(), 8, 8)
        send(DELETE)
        expect(private, store, "🇫🇦🇩".encode(), 8, 8)
        rows = send(ALL + "abc🇬🇷z".encode(), 8, 12)
        assert rows[0, 9][1] == "│ abc" and rows[0, 10][1] == "> 🇬🇷z▏"
        send(UP, 8, 12)
        expect(private, store, "abc🇬🇷z".encode(), 2, 2)
        send(DOWN, 8, 12)
        expect(private, store, "abc🇬🇷z".encode(), 11, 11)
        rows = send(ALL + "ab👩‍👩‍👦z".encode(), 9, 12)
        assert rows[0, 10][1] == "> ab…z▏"
        send(LEFT + BACK)
        expect(private, store, b"abz", 2, 2)
        send(ALL + BEGIN + b"A\r\nB" + END + LEFT + UP + DOWN + BACK)
        expect(private, store, b"AB", 1, 1)
    print("terminal graphemes: joined splices, RI parity, wrapping, narrow rows, vertical motion and CRLF")


def recovery(root):
    private = root / "legacy-positions"
    store = synthetic(root, "legacy-positions-store")
    args = root / ".build/session", private
    with editor(private, store, 2) as send:
        send()
    data = "e\u0301👋🏾".encode()
    for revision, (mark, caret, fixed) in enumerate(((1, 1, (3, 3)), (1, 7, (0, 11)), (7, 1, (11, 0)))):
        put = f"put {revision} 1 2 0 1 {mark} {caret} {len(data)}\n".encode()
        result = subprocess.run([*args, identity(store), "terminal", "1"], input=put+data,
                                capture_output=True, check=True, timeout=5)
        assert f"ok {revision+1} 1".encode() in result.stdout
        before = image(private, store).read_bytes()
        with editor(private, store, 2) as send:
            row = send(selected=[] if mark == caret else [data.decode()])[0, 20][1]
            assert row == "> " + data[:fixed[1]].decode() + "▏" + data[fixed[1]:].decode()
        assert before == image(private, store).read_bytes()
    with editor(private, store, 2) as send:
        send(b"z")
        expect(private, store, b"z", 1, 1)
    print("terminal graphemes: old scalar carets and both selection directions, no rewrite on load")


def ptys(root):
    private = root / "pty-graphemes"
    store = synthetic(root, "pty-grapheme-store")
    args = "--edit", private, store
    shutil.copyfile(HERE / "terminal.py", root / "terminal.py")
    emoji = "👩🏽‍💻".encode()
    with window(root, *args, "2", "11") as w:
        w.screen()
        w.screen(b"q"+BEGIN+emoji[:3])
        w.screen(emoji[3:]+END+LEFT+b"x"+RIGHT)
        expect(private, store, b"qx"+emoji, 2+len(emoji), 2+len(emoji), 11)
        w.screen(TAB + "क्".encode())
        w.screen("क".encode()+LEFT+"e".encode()+b"\xcc")
        w.screen(b"\x81"+RIGHT+BACK)
        expect(private, store, "é".encode(), 3, 3)
        w.screen(TAB+BACK, resize=(12, 50))
        expect(private, store, b"qx", 2, 2, 11)
        w.screen(BEGIN)
        for _ in range(16):
            w.screen(b"r"*4095)
        # The first bytes of the emoji cross the 64 KiB point in pane 2.
        w.screen(b"r"*11 + emoji + END + LEFT)
        prefix = b"qx" + b"r"*65531
        expect(private, store, prefix + emoji, 65533, 65533, 11)
        w.screen(DELETE + ALL + b"qx")
        expect(private, store, b"qx", 2, 2, 11)
        w.finish(0, QUIT)
    with window(root, *args, "11", "2") as w:
        assert w.screen()[60, 20][1] == "> é▏"
        w.finish(0, SHIFT_LEFT+b"!"+TAB+b"y"+QUIT)
    expect(private, store, b"!", 1, 1)
    expect(private, store, b"qxy", 3, 3, 11)
    print("terminal grapheme PTY: split typing, paste over 64 KiB, two panes, resize, selection and reversed restart")


if __name__ == "__main__":
    work = Path(sys.argv[1])
    terminal.TASK = work / ".build/terminal"
    movement(work)
    conformance(work)
    big(work)
    splice(work)
    recovery(work)
    ptys(work)
