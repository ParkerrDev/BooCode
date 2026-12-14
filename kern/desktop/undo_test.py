"""Compare real Rune history events in batch replay and on a live pipe."""
from contextlib import closing
import json
from pathlib import Path
import re
from shutil import copytree
import struct
import subprocess
import tempfile

from host import Display, Workspace, connect


def command(window, redo=False):
    window.send(11, 2 + int(redo), value="z")


def prompt(window):
    return next(node for node in window.tree if node.key == f"pane-{window.active}/prompt")


def compare_trace(root):
    scene = Path("reference/split-black.kn").read_text()
    table = Path("reference/split-black.undo.kn").read_text().splitlines()
    assert table[:2] == ["table edits {", "  key mods x y value pane anchor focus draft"]
    assert len(table) == 89 and table[-1] == "}"
    rows, expected = [], bytearray()
    with connect("split-black") as window:
        for step, line in enumerate(table[2:-1], 1):
            data = re.fullmatch(r'  (\d+ \d+ -?\d+ -?\d+ "(?:[^"\\]|\\.)*") (\d+) (\d+) (\d+) (".*")', line)
            assert data, line
            action, pane, anchor, focus, draft = data.groups()
            rows.append(action)
            key, mods, x, y, value = action.split(maxsplit=4)
            window.send(int(key), int(mods), int(x), int(y), json.loads(value))
            want = int(pane), int(anchor), int(focus), json.loads(draft)
            got = window.active, window.anchor, window.focus, prompt(window).text
            assert got == want, (step, action, got, want)
            text = want[-1].encode()
            expected.extend(f"{pane}\t{anchor}\t{focus}\t{len(text)}\n".encode() + text)
        expected.extend(window.layout.encode())
    path = root / "undo.kn"
    path.write_text(scene + "\ntable events {\n  key mods x y value\n" + "\n".join(rows) + "\n}\n")
    result = subprocess.run(["build/desktop", path], capture_output=True, timeout=15)
    assert not result.returncode and not result.stderr and result.stdout == expected, result.stderr


def negative_controls():
    with connect("empty-light") as window:
        for text in ("x", " ", "漢", "e", "\u0301"):
            window.send(12, value=text)
        typed = prompt(window).text
        command(window)
        assert not prompt(window).text
        command(window, True)
        assert prompt(window).text == typed
        window.send(0)
        window.send(1)
        window.send(12, value="!")
        command(window)
        assert prompt(window).text == typed
        window.send(12, value="?")
        command(window, True)
        assert prompt(window).text == typed + "?"
        # A pointer event closes the group even if the caret stays put.
        x, y, w, h = prompt(window).rect
        window.send(19, window.focus, int(x + w / 2), int(y + h / 2))
        window.send(12, value=".")
        command(window)
        assert prompt(window).text == typed + "?"
        command(window)
        assert prompt(window).text == typed
    for key, mods, value in [(11, 2, b"zz"), (11, 6, b"z"), (11, 2, b""), (12, 0, "éx".encode())]:
        packet = struct.pack("<5I", key, mods, 0, 0, len(value)) + value
        result = subprocess.run(["build/desktop", "reference/empty-light.kn", "--live"],
                                input=packet, capture_output=True, timeout=10)
        assert result.returncode == 2 and result.stderr, (key, mods, value)


def history_limit():
    with connect("empty-light") as window:
        for i in range(130):
            window.send(14, value=chr(97 + i % 26))
        full = prompt(window).text
        for _ in range(129):
            command(window)
        assert prompt(window).text == "ab"
        for _ in range(129):
            command(window, True)
        assert prompt(window).text == full


def transfer(root):
    scene = Workspace(copytree("../store/reference/store", root / "history"), editable=True)
    with connect(scene) as w:
        w.send(14, value="A漢😀")
        w.send(0, 1)
        w.send(12, value="Ω")
        command(w)
        w.send(29, 2)
        w.send(12, value="x")
        state = w.handover()
        # The existing session block can still be loaded by itself.
        end = int.from_bytes(state[:4], "little")
        with connect(scene, state=state[:end]) as legacy:
            command(legacy)
            assert prompt(legacy).text == "x"
        subprocess.run(["build/store", scene.directory, "save-layout", "11", "2"],
                       check=True, capture_output=True, timeout=10)
        with closing(Display(scene, state)) as refreshed:
            w = refreshed.window
            assert w.active == 1 and prompt(w).text == "x"
            w.send(12, value="y")
            command(w)
            assert not prompt(w).text
            w.send(29, 2)
            assert (prompt(w).text, w.anchor, w.focus) == ("A漢😀", 8, 4)
            command(w, True)
            assert prompt(w).text == "A漢Ω"
            command(w)
            command(w)
            assert not prompt(w).text
            # Replace this empty pane. Its redo belongs only to thread 2.
            with closing(Display(scene, w.handover(), w.action(4)[1])) as replaced:
                new = replaced.window
                command(new, True)
                assert not prompt(new).text
                new.send(29, 1)
                command(new, True)
                assert prompt(new).text == "xy"
                with closing(Display(scene, new.handover(), new.action(1)[1])) as split:
                    added = split.window
                    assert added.active == 3
                    command(added)
                    assert not prompt(added).text
                    added.send(29, 1)
                    command(added)
                    assert not prompt(added).text


def invalid_transfer(root):
    scene = Workspace(copytree("../store/reference/store", root / "refuse"), editable=True)
    with connect(scene) as w:
        w.send(14, value="aé")
        data = w.handover()
        end = int.from_bytes(data[:4], "little")
        # History count, id, step count, cursor, run, span, split UTF-8
        # caret and stale inserted bytes must all be checked before use.
        for offset, value in [(4, 5), (8, 11), (16, 129), (20, 3), (24, 4),
                              (28, 255), (32, 4), (56, 2), (60, 98)]:
            state = bytearray(data)
            state[end+offset] = value
            try:
                with connect(scene, state=state):
                    raise AssertionError(f"accepted history mutation at {offset}")
            except ValueError as error:
                assert "histor" in str(error) or "editor" in str(error), str(error)
        assert prompt(w).text == "aé"
        command(w)
        assert not prompt(w).text and "aé".encode() not in w.editors()
        # A recovery replacement starts a new document, with no stale redo.
        w.send(31, 1, 1, 1, "r")
        command(w, True)
        assert prompt(w).text == "r"


def byte_limit(root):
    scene = Workspace(copytree("../store/reference/store", root / "budget"), editable=True)
    # Each discrete paste adds 65536 changed bytes. A single oversized
    # combining sequence keeps the offscreen layout inexpensive.
    value = "\u0301" * 32768
    with connect(scene) as window:
        for _ in range(9):
            window.send(14, value=value)
            window.send(11, 2, value="a")
            window.send(14, value="")
        data = window.handover()
        assert len(data) > 1048576
        with connect(scene, state=data) as w:
            for i in range(17):
                command(w)
                assert prompt(w).text == (value if i < 16 and i % 2 == 0 else "")
            for _ in range(16):
                command(w, True)
            assert not prompt(w).text
            w.send(29, 2)
            for _ in range(4):
                w.send(14, value=value)
            w.send(29, 1)
            command(w)
            assert not prompt(w).text
            w.send(29, 2)
            command(w)
            w.send(29, 1)
            command(w)
            assert prompt(w).text == value


with tempfile.TemporaryDirectory() as directory:
    root = Path(directory)
    compare_trace(root)
    transfer(root)
    invalid_transfer(root)
    byte_limit(root)
negative_controls()
history_limit()
print("desktop undo: 86 Rune snapshots, typing, selection, step and byte limits, handover and refusals passed")
