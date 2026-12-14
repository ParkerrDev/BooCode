"""Draw all scenes to memory. Never import GTK or open a native window."""
from pathlib import Path

import cairo

from host import connect
from paint import Painter, Pango

scenes = sorted(Path("reference").glob("*.boxes.kn"))
for path in scenes:
    name = path.name.removesuffix(".boxes.kn")
    with connect(name) as window:
        _, _, w, h = window.tree[0].rect
        surface = cairo.ImageSurface(cairo.FORMAT_ARGB32, int(w), int(h))
        Painter(name).draw(cairo.Context(surface), window)
        pixels = surface.get_data().cast("I")
        if len(set(pixels[::127])) < 8:
            raise SystemExit(f"empty frame for {name}")
with connect("split-black") as window:
    painter = Painter("split-black")
    surface = cairo.ImageSurface(cairo.FORMAT_ARGB32, 2240, 550)
    window.send(14, 0, 0, 0, "\nlast line" * 12)
    painter.draw(cairo.Context(surface), window)
    if painter.offsets["pane-2/prompt"] <= 0 or painter.offsets["pane-1/prompt"] != 0:
        raise SystemExit("caret reveal moved the wrong editor")
    node, (left, top, _, bottom), _, _ = painter.prompts[-1]
    end_offset = painter.offsets[node.key]
    native = painter.native[node.key]
    assert native.scroll == native.reveal == end_offset
    assert native.caret[2:] == (1.5, 22) and native.lines[-1].end == len(node.text.encode())
    assert painter.wheel(window, left + 2, top + 3, -1)
    painter.draw(cairo.Context(surface), window)
    assert painter.offsets[node.key] == max(0, end_offset - 48)
    assert painter.native[node.key].caret == (0, 0, 0, 0)
    assert not painter.wheel(window, left + 2, bottom + 3, -1)
    assert painter.wheel(window, left + 2, top + 3, 1)
    painter.scrolled.clear()
    painter.draw(cairo.Context(surface), window)
    assert painter.offsets[node.key] == end_offset
    window.send(*painter.pointer_event(window, left + 1, bottom - 4))
    if window.focus != len(node.text.encode()) - len("last line"):
        raise SystemExit("click missed the last visible line after scrolling")
    if painter.pointer_event(window, left + 1, bottom + 8)[0] != 13:
        raise SystemExit("clipped text intercepted a click")
    window.send(11, 2, 0, 0, "a")
    window.send(0)
    painter.draw(cairo.Context(surface), window)
    if window.focus != 0 or painter.offsets["pane-2/prompt"] != 0:
        raise SystemExit("caret did not return to the first line")

with connect("split-black") as window:
    painter = Painter("split-black")
    ctx = cairo.Context(surface)
    painter.draw(ctx, window)
    left, _, _, top = painter.prompts[0]
    window.send(*painter.pointer_event(window, left.rect[0] + 1, top + 4))
    if (window.active, window.anchor, window.focus) != (1, 0, 0):
        raise SystemExit("click did not focus the first character of the other pane")
    window.send(11, 2, 0, 0, "a")
    window.send(14, 0, 0, 0, "éZ\nsecond")
    painter.draw(ctx, window)
    left, _, layout, top = painter.prompts[0]
    x = left.rect[0] + 1
    # Click the trailing side of a multibyte glyph, then extend to line two.
    width = layout.index_to_pos(0).width / Pango.SCALE
    window.send(*painter.pointer_event(window, left.rect[0] + width * 0.8, top + 4))
    if (window.anchor, window.focus) != (2, 2):
        raise SystemExit("trailing click split a multibyte character")
    window.send(*painter.pointer_event(window, x, top + layout.get_pixel_size()[1] - 4, True))
    if (window.anchor, window.focus) != (2, 4):
        raise SystemExit("shift-click lost the anchor or missed the newline")
    painter.draw(ctx, window)
    a, b = painter.native[left.key].lines
    assert (a.start, a.end, b.start, b.end) == (0, 4, 4, 10)
    assert a.selection[2] > 0 and b.selection[2] == 0
    for offset in (1, 65536):
        window.send(19, offset, int(x), int(top + 4))
        if (window.anchor, window.focus) != (2, 4):
            raise SystemExit("invalid caret offset changed the selection")
    window.send(12, 0, 0, 0, "!")
    drafts = [n.text for n in window.tree if n.role == 5]
    if drafts != ["é!second", "Keep this draft."]:
        raise SystemExit("selection replacement affected the wrong text")
    for body in ("a\tb", "abc אב", "ไทย"):
        window.send(11, 2, 0, 0, "a")
        window.send(14, 0, 0, 0, body)
        painter.draw(ctx, window)
        assert left.key not in painter.native
    window.send(11, 2, 0, 0, "a")
    window.send(14, 0, 0, 0, "wayfinding " * 60)
    painter.draw(ctx, window)
    rows = painter.native[left.key].lines
    assert len(rows) > 1
    assert all(a.end == b.start for a, b in zip(rows, rows[1:]))
    assert rows[-1].end == len(window.record()[1])
with connect("split-black") as window:
    window.send(11, 2, 0, 0, "a")
    assert window.selection() == "Keep this draft."
    snapshot = window.tree
    assert window.paste_target(snapshot, 131072) == "fits"
    assert window.paste_target(snapshot, 131073) == "limit"
    window.send(29, 1)
    assert window.paste_target(snapshot, 4) == "changed"
    window.send(29, 2)
    assert window.paste_target(snapshot, 4) == "changed"
    assert window.selection() == "Keep this draft."
    assert window.paste_target(window.tree, 4) == "fits"
print(f"desktop paint: {len(scenes)} frames, caret reveal, pointer placement and selection passed")
