"""Compare a bounded live history to the fully mounted Rust conversation."""
from pathlib import Path
import json
import re
import struct
import subprocess
import tempfile

from compare import milli, parse_kern, rune_boxes
from host import connect

scene = Path("reference/history-black.kn")
updates, visible = scene.with_suffix(".updates.kn").read_text().split("\n\n")
events = updates.splitlines()[2:-1]
expected = [tuple(map(int, line.split())) for line in visible.splitlines()[2:-1]]


def node(window, name):
    return next(n for n in window.tree if n.key == name)


def mounted(window):
    return [n for n in window.tree if n.key.startswith("message-")]


def drafts(window):
    return tuple(node(window, f"pane-{i}/prompt").text for i in (1, 2))


def compare_visible(window, step):
    rows = []
    for message in mounted(window):
        viewport = window.tree[message.parent]
        pane = {"thread-8/conversation": 1, "thread-7/conversation": 2}[viewport.key]
        _, top, _, height = viewport.rect
        _, y, _, h = message.rect
        if y < top + height and y + h > top:
            rows.append((step, pane, milli(window.scroll[pane-1]), int(message.key[8:]),
                         *(milli(round(v * 64)) for v in message.rect)))
    want = [row for row in expected if row[0] == step]
    if not want or rows != want or len(mounted(window)) > 20:
        raise SystemExit(f"history step {step} expected {want}, got {rows}")


def compare_mounted(window):
    # The only extra nodes in the live tree are unkeyed range spacers.
    ids = {n.key for n in mounted(window)}
    for actual, frozen in zip(parse_kern(window.layout), rune_boxes(scene.with_suffix(".boxes.kn")), strict=True):
        def retained(path):
            match = re.search(r"/(message-\d+)(?:/|$)", path)
            return match is None or match[1] in ids
        projected = {p: v for p, v in frozen.items() if retained(p)}
        drawn = {p: v for p, v in actual.items() if not re.search(r"%2Fconversation/#\d+$", p)}
        if list(drawn.items()) != list(projected.items()):
            first = next((p for p, v in projected.items() if drawn.get(p) != v), "order")
            raise SystemExit(f"mounted history differs at {first}: {drawn.get(first)} vs {projected.get(first)}")


with connect("history-black") as window:
    initial = drafts(window)
    compare_visible(window, 0)
    compare_mounted(window)
    for step, row in enumerate(events, 1):
        key, pane, message, body = row.split(maxsplit=3)
        window.send(int(key), int(pane), int(message), 0, json.loads(body))
        compare_visible(window, step)
        if drafts(window) != initial:
            raise SystemExit("history changed a draft")
    window.send(26, 2, 2064, 0, "\nStreaming")
    if not node(window, "message-2064").rect[3] == 106:
        raise SystemExit("stream chunk lost")
    window.send(17, 1, 1600, 240)
    other = window.scroll[1]
    window.send(25, 1, 1002, 0, "One\nTwo")
    if window.scroll[1] != other:
        raise SystemExit("changed a detached neighbor")


def long_scene(count):
    header = scene.read_text().split("table messages {")[0]
    rows = [f'  {thread} {base+i} "user" "Prompt {i}"'
            for thread, base in [(8, 10000), (7, 20000)] for i in range(1, count + 1)]
    return header + "table messages {\n  thread id role body\n" + "\n".join(rows) + "\n}\n"


def dense_replies(path):
    # Each document would exhaust the tree by itself. The second pane
    # still has room for its ordinary formatted reply.
    for source in ("**x**\n\n"*4200, "```\nx\n```\n"*2200):
        data = long_scene(1).replace('"user" "Prompt 1"', '"assistant" '+json.dumps(source), 1)
        path.write_text(data.replace('"user" "Prompt 1"', '"assistant" "**neighbor**"'))
        with connect(path) as window:
            original = drafts(window)
            for width in (2240, 2100):
                window.send(16, 0, width, 550)
                assert any(n.text == source for n in window.tree)
                assert any(n.text == "neighbor" for n in window.tree)
                assert drafts(window) == original


def shared_replies(path):
    # Each reply fits alone. Together they exceed the tree. Scrolling
    # the plain reply must start from its actual bottom in both panes.
    body = "**x**\n\n"*2100
    data = long_scene(34).replace("3101000 ~", "~ ~")
    path.write_text(data.replace('"user" "Prompt 34"', '"assistant" '+json.dumps(body)))
    with connect(path) as window:
        original = drafts(window)
        for width in (2240, 2100):
            window.send(16, 0, width, 550)
            assert sum(n.text == "x" for n in window.tree) == 2100
            assert sum(n.text == body for n in window.tree) == 1
            bottom = window.scroll.copy()
            for pane, thread in enumerate((8, 7)):
                x, y, w, h = node(window, f"thread-{thread}/conversation").rect
                point = int(x+w/2), int(y+h/2)
                window.send(17, 1, *point)
                moved = bottom.copy()
                moved[pane] -= 48*64
                assert window.scroll == moved, (window.scroll, moved)
                window.send(17, 0, *point)
                assert window.scroll == bottom
            assert drafts(window) == original
        window.send(25, 1, 10034, 0, "short")
        assert window.scroll[1] == bottom[0]
        assert all(n.text != body for n in window.tree)
        window.send(25, 1, 10034, 0, body)
        assert window.scroll == bottom and drafts(window) == original


def refuse(path, packet=b""):
    result = subprocess.run(["build/desktop", path, "--live"], input=packet,
                            capture_output=True, timeout=10)
    if result.returncode != 2 or not result.stderr:
        raise SystemExit("expected a history refusal")


with tempfile.TemporaryDirectory() as tmp:
    path = Path(tmp) / "long.kn"
    dense_replies(path)
    shared_replies(path)
    path.write_text(long_scene(2048))
    with connect(path) as window:
        original = drafts(window)
        if len(mounted(window)) > 20 or len(window.tree) >= 1024:
            raise SystemExit("unbounded conversation mount")
        after = window.scroll.copy()
        window.send(26, 1, 10001, 0, "\nOne\nTwo")
        if window.scroll != [after[0] + 44 * 64, after[1]]:
            raise SystemExit(f"failed to anchor detached history: {window.scroll} vs {after}")
        window.send(26, 2, 22048, 0, "\nAnother")
        if window.scroll[1] != after[1] + 22 * 64:
            raise SystemExit("tail did not follow")
        window.send(16, 0, 620, 700)
        window.send(26, 1, 10001, 0, "\nHidden change")
        window.send(16, 0, 2240, 550)
        if drafts(window) != original or window.scroll[0] != after[0] + 66 * 64:
            raise SystemExit("hidden history lost its anchor or draft")
        x, y, w, h = node(window, "turns").rect
        window.send(13, 0, int(x + w/2), int(y + h - 1))
        if not node(window, "message-12048") or len(mounted(window)) > 20:
            raise SystemExit("could not seek to an unmounted turn")
    path.write_text(long_scene(2049))
    refuse(path)
    path.write_text(long_scene(40).replace("  8 10002 ", "  8 10001 "))
    refuse(path)
for pane, message, flag in [(0, 1001, 0), (1, 2064, 0), (2, 2064, 1)]:
    refuse(scene, struct.pack("<5I", 25, pane, message, flag, 0))
print(f"desktop history: {len(expected)} visible Rust rows, {len(events)} updates, 4096 messages and five refusals passed")
