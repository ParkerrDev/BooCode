"""Exercise native pointer decisions against actual painted prompt bounds."""
import math
import struct
import subprocess

import cairo

from host import HERE, TEXT, connect
from paint import Painter, Pango
from unittest.mock import patch


def draw(window):
    painter = Painter("split-black")
    _, _, width, height = window.tree[0].rect
    surface = cairo.ImageSurface(cairo.FORMAT_ARGB32, int(width), int(height))
    painter.draw(cairo.Context(surface), window)
    return painter


def presses():
    with connect("grid-light") as w:
        painter = draw(w)
        for node in w.tree:
            if node.role != 4:
                continue
            x, y, width, height = node.rect
            axis = 2 if node.key == "rows" else 1
            assert painter.press(w, x, y, count=7) == ((21, 3, int(x), int(y)), axis)
            assert w.divider(x + width - .0001, y + height - .0001)
            assert not w.divider(x - .0001, y)
        assert painter.press(w, 0, 0, count=2, page=2)[0][0] == 0
        assert painter.press(w, 0, 0, count=3, page=3)[0][0] == 0
        assert painter.scroll_event(w, 0, 0, -1, 1) == (63, 0)
        assert painter.scroll_event(w, 0, 0, 1, 1) == (64, 0)
        assert painter.scroll_event(w, 0, 0, -1, 2) == (75, 1)
        assert painter.scroll_event(w, 0, 0, 1, 2) == (75, 2)


def prompts():
    with connect("split-black") as w:
        w.send(14, value="word\n" * 40)
        painter = draw(w)
        node, (x, y, right, bottom), _, _ = painter.prompts[-1]
        assert painter.scroll_event(w, right, y, -1) == (17, 1)
        assert painter.scroll_event(w, x, bottom, 1) == (17, 0)
        end = w.viewport(2)[0]
        assert end > 48
        assert painter.scroll_event(w, x, y, -1) == (87, round((end - 48) * 64))
        assert painter.scroll_event(w, x, y, 1) == (87, round(end * 64))
        assert painter.scroll_event(w, x, y, 1) == (87, round(end * 64))
        for extend in (False, True):
            px, py = x + 1/128, y + 3/128
            event, word = painter.press(w, px, py, extend, 2)
            assert event == (38 + extend, round(end * 64), round(px * 64), round(py * 64))
            assert word == int(not extend)
        w.send(12, value="a")
        assert painter.press(w, x, y)[0][0] == 13
        assert painter.scroll_event(w, x, y, -1) == (17, 1)


def text_hits():
    with connect("split-black") as w:
        text = "سA☀︎雪👩‍💻e\u0301🇨🇦"
        w.send(11, 2, value="a")
        w.send(14, value=text)
        node = next(n for n in w.tree if n.role == 5 and n.text == text)
        state = w.editors()
        edges = [len(text[:i].encode()) for i in range(len(text)+1)]
        for i, at in enumerate(edges):
            for count in (0, 1, 2, 3, 0xffffffff):
                assert w.text_hit(node, at, count) == edges[min(i+count, len(text))]
        for at in set(range(len(text.encode())+2))-set(edges):
            assert w.text_hit(node, at, 1) == -1
        for i in (len(w.tree), 0xffffffff):
            w.request(115, i, 0, 0, "")
            assert w.task.stdout.read(4) == bytes(4)
        with patch.object(w, "geometry", return_value=None):
            painter = draw(w)
            field, clip, layout, top = painter.prompts[-1]
            assert field is node and field.key not in painter.native
            checked = 0
            for at in edges[:-1]:
                rect = layout.index_to_pos(at)
                px, py = rect.x+rect.width*0.8, rect.y+rect.height/2
                x, y = node.rect[0]+px/Pango.SCALE, top+py/Pango.SCALE
                if not (clip[0] <= x < clip[2] and clip[1] <= y < clip[3]):
                    continue
                inside, start, count = layout.xy_to_index(round(px), round(py))
                if inside and count:
                    tail = text.encode()[start:].decode()
                    expected = start+len(tail[:count].encode())
                    for extend in (False, True):
                        event, _ = painter.press(w, x, y, extend)
                        assert event[:2] == (19+extend, expected), (event, expected)
                    checked += 1
            assert checked
        assert w.editors() == state
        w.send(29, 1)
        assert w.text_hit(node, 0, 1) == -1
    print("text hits: scalar counts, split bytes, stale nodes and invalid indices passed")


def passive():
    with connect("split-black") as w:
        for size in (4096, 4097):
            w.send(11, 2, value="a")
            w.send(14, value="雪" * (size - 1) + "س")
            w.send(29, 1)
            editors = {w.tree[i].key: editor for i, code, _, _, editor, *_ in w.commands if code == TEXT}
            assert editors["pane-2/prompt"] == (2 if size == 4096 else 0), editors
            w.send(29, 2)


def malformed():
    point = struct.pack("<dd", 0, 0)
    bad = [(0, point[:15]), (6, point), (1, struct.pack("<dd", math.nan, 0)),
           (1, point + bytes(48)), (1, point + bytes(5 * 48))]
    for mode, data in bad:
        wire = struct.pack("<5I", 87, mode, 0, 0, len(data)) + data
        result = subprocess.run([HERE/"build/desktop", HERE/"reference/split-black.kn", "--live"],
                                input=wire, capture_output=True, timeout=5)
        assert result.returncode == 2 and b"pointer" in result.stderr, (mode, result.stderr)


presses()
prompts()
text_hits()
passive()
malformed()
print("native pointer clips, divider edges, wheel limits, word selection, passive prompts and refusals passed")
