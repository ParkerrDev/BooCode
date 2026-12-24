"""Run the window transport without opening a display."""
import json
import re
import struct
import subprocess
from pathlib import Path

from host import connect
from compare import parse_kern, rune_boxes


def node(window, key):
    return next(n for n in window.tree if n.key == key)


def click(window, key):
    x, y, w, h = node(window, key).rect
    window.send(13, 0, int(x + w / 2), int(y + h / 2))


def right_pane(window):
    return [{p: v for p, v in table.items() if "/pane-2/" in p}
            for table in parse_kern(window.layout)]


def compare(window, name):
    ours = parse_kern(window.layout)
    theirs = rune_boxes(f"reference/{name}.boxes.kn")
    if ours != theirs or list(ours[0]) != list(theirs[0]):
        raise SystemExit(f"live frame differs from {name}")


def replay(window):
    records = Path("reference/split-black.edits.kn").read_text().splitlines()[2:-1]
    for row in records:
        key, mods, x, y, value, pane, anchor, focus, draft = re.findall(r'"(?:[^"\\]|\\.)*"|\d+', row)
        window.send(int(key), int(mods), int(x), int(y), json.loads(value))
        message = node(window, f"pane-{pane}/prompt").text
        expected = int(pane), int(anchor), int(focus), json.loads(draft)
        if (window.active, window.anchor, window.focus, message) != expected:
            raise SystemExit(f"live editor differs at {row}")


with connect("split-black") as window:
    compare(window, "split-black")
    replay(window)
    compare(window, "edited-black")
    left, right = node(window, "message-101"), right_pane(window)
    window.send(17, 1, 600, 200)
    if node(window, "message-101").rect[1] != left.rect[1] + 41 or right_pane(window) != right:
        raise SystemExit("wheel moved the wrong viewport")
    click(window, "scroll-end")
    if any(n.key == "scroll-end" for n in window.tree):
        raise SystemExit("return to end did not follow")
    click(window, "pane-2/maximize")
    if any(n.key == "pane-1" for n in window.tree):
        raise SystemExit("maximize left the first pane mounted")
    click(window, "pane-2/maximize")
    window.send(16, 0, 620, 700)
    click(window, "tab-1")
    if window.active != 1 or node(window, "pane-1/prompt").text != "Check the cursor.\nThen sav? no":
        raise SystemExit("draft lost when switching tabs")
    window.send(16, 0, 1420, 900)
    if node(window, "pane-2/prompt").text != "Review both panes\n":
        raise SystemExit("draft lost after returning from tabs")

with connect("edited-black") as window:
    right = right_pane(window)
    rows = Path("reference/edited-black.navigation.kn").read_text().splitlines()
    if rows[:2] != ["table navigation {", "  x y scene"] or len(rows) != 6 or rows[-1] != "}":
        raise ValueError("invalid navigation table")
    for row in rows[2:-1]:
        x, y, scene = row.split()
        window.send(13, 0, int(x), int(y))
        compare(window, json.loads(scene))
        if window.active != 1 or right_pane(window) != right:
            raise SystemExit(f"map click changed the neighboring pane at {row}")
    # The first and last marks select the same prompts as the arrows.
    x, y, w, h = node(window, "turns").rect
    for pos, scene in [(y, "previous-black"), (y + h - 1, "next-black")]:
        window.send(13, 0, int(x + w / 2), int(pos))
        compare(window, scene)

with connect("welcome-black") as window:
    before = window.anchor, window.focus, window.layout
    window.send(12, 0, 0, 0, "x")
    if before != (window.anchor, window.focus, window.layout):
        raise SystemExit("edited a hidden draft on the welcome screen")

for packet in (b"short", struct.pack("<5I", 18, 0, 0, 0xffffffff, 0), struct.pack("<5I", 14, 0, 0, 0, 4) + b"one",
               struct.pack("<5I", 14, 0, 0, 0, 1) + b"\xff"):
    result = subprocess.run(["build/desktop", "reference/compact-black.kn", "--live"],
                            input=packet, capture_output=True, timeout=5)
    if result.returncode != 2 or not result.stderr:
        raise SystemExit("accepted invalid live packet")
print("desktop live: editor, scroll, turn maps, zoom, resize, tabs and packet refusals passed")
