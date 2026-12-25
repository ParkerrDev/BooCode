"""Exercise pane-owned scroll across redraws, edits and handoffs."""
from types import SimpleNamespace
from unittest.mock import patch
import struct
import subprocess

import cairo

from host import HERE, connect
from paint import Painter


def redraw(w):
    # Discard the entire host painter each time.
    painter = Painter("split-black")
    _, _, width, height = w.tree[0].rect
    surface = cairo.ImageSurface(cairo.FORMAT_ARGB32, int(width), int(height))
    painter.draw(cairo.Context(surface), w)
    return painter


def exercise(w, fallback):
    w.send(14, value="first\n" * 24 + "tail")
    painter = redraw(w)
    end, manual = w.viewport(2)
    assert end > 96 and not manual
    assert w.viewport(1) == (0, False)
    node, clip, layout, _ = painter.prompts[-1]
    assert (node.key not in painter.native) == fallback
    x, y = clip[:2]
    before = w.handover()
    # The explicit query still has no side effects.
    height = layout.get_pixel_size()[1] if fallback else painter.native[node.key].height
    fields = [(w.prompt_indices[node], end, height, not fallback, clip)]
    assert w.pointer_route(4, x, y, fields) == (87, round((end-48)*64), 1, 0)
    assert w.viewport(2) == (end, False)
    for _ in range(2):
        assert painter.wheel(w, x+1, y+1, -1)
    assert redraw(w).ime_cursor is None
    assert w.viewport(2) == (end-96, True)
    assert w.handover() == before
    w.send(17, 0, 0, 0)
    w.send(16, 0, 2240, 550)
    redraw(w)
    assert w.viewport(2) == (end-96, True)
    w.send(12, value="q")
    assert redraw(w).ime_cursor
    assert w.viewport(2) == (end, False)
    w.send(29, 1)
    w.send(14, value="abc\n" * 16)
    redraw(w)
    assert w.viewport(1)[0] > 0 and w.viewport(2)[0] == end
    w.viewport(0)
    assert w.viewport(1) == w.viewport(2) == (0, False)


def measured_caret(w):
    node = next(n for n in w.tree if n.role == 5)
    x, y, width, height = node.rect
    full = (x, y, x+width, y+height)
    origin, empty = w.fallback_field(node, 18, None, full)
    assert empty is None
    caret = SimpleNamespace(x=-256, y=512, height=17*1024)
    top, rect = w.fallback_field(node, 18, caret, full)
    assert top == origin and rect == (x, top+.5, 1.25, 17)
    clip = (x+.25, top+2.25, x+1, top+8)
    assert w.fallback_field(node, 18, caret, clip) == (top, (x+.25, top+2.25, .75, 5.75))
    assert w.fallback_field(node, 18, caret, (x+2, y, x+3, y+5)) == (top, None)
    return w.prompt_indices[node]


def malformed(index):
    good = [0, 0, 10*1024, 0, 0., 0., 100., 100.]
    packets = [bytes(47), bytes(49)]
    for at, value in ((1, -40000), (2, -1), (3, 1), (4, float("inf")),
                      (5, float("nan")), (6, -1), (7, -1)):
        fields = good.copy()
        fields[at] = value
        packets.append(struct.pack("<4i4d", *fields))
    for data in packets:
        raw = struct.pack("<5I", 91, index, 18, 0, len(data))+data
        result = subprocess.run([HERE/"build/desktop", HERE/"reference/split-black.kn", "--live"],
                                input=raw, capture_output=True, timeout=5)
        assert result.returncode == 2 and b"viewport" in result.stderr, result.stderr
    for key, pane, height, middle in ((92, 5, 0, 0), (91, 0, 14, 7), (91, 4096, 0, 0)):
        packet = struct.pack("<5I", key, pane, height, middle, 0)
        result = subprocess.run([HERE/"build/desktop", HERE/"reference/split-black.kn", "--live"],
                                input=packet, capture_output=True, timeout=5)
        assert result.returncode == 2 and b"viewport" in result.stderr


with connect("split-black") as window:
    exercise(window, False)
with connect("split-black") as window, patch.object(window, "geometry", return_value=None):
    exercise(window, True)
with connect("split-black") as window:
    malformed(measured_caret(window))
print("prompt viewport redraw, wheel, resize, typing, pane isolation, fallback and reset passed")
