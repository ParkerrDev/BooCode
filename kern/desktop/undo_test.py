"""Compare real Rune history events in batch replay and on a live pipe."""
import json
from pathlib import Path
import re
import struct
import subprocess
import tempfile

from host import connect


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


with tempfile.TemporaryDirectory() as directory:
    compare_trace(Path(directory))
negative_controls()
history_limit()
print("desktop undo: 86 Rune snapshots, typing, selection, history limit and refusals passed")
