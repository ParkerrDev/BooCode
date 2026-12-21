"""Draw all scenes to memory. Never import GTK or open a native window."""
from pathlib import Path
from types import SimpleNamespace
from unittest.mock import patch

import cairo

from host import TEXT, Node, connect
from paint import Painter, Pango, PangoCairo, run


def rounded_labels():
    ctx = cairo.Context(cairo.ImageSurface(cairo.FORMAT_ARGB32, 256, 24))
    for text in ("Failed", "Claude", "Reset 1113d 11h"):
        width = 240
        for gap in (0, 0.25, 2):
            rect = (0, 0, width - gap, 22)
            node = Node(-1, 2, "", rect, 0, 0, 0, 0, text)
            ctx.save()
            with patch.object(PangoCairo, "show_layout") as shown:
                run(ctx, node, SimpleNamespace(active=1), 0, 0, None, 0, 0, 0, 12288, 400, 0)
            ctx.restore()
            layout = shown.call_args.args[1]
            assert layout.is_ellipsized() == (gap == 2), (text, gap)
            if not gap:
                width = layout.get_pixel_size()[0]
    # A project badge must fit both initials at its measured width.
    node = Node(-1, 2, "", (0, 0, 13.9375, 12.25), 0, 3, 1, 0, "OR")
    ctx.save()
    with patch.object(PangoCairo, "show_layout") as shown:
        run(ctx, node, SimpleNamespace(active=1), 0, 0, None, 0, 0, 4, 10035, 700, 0)
    ctx.restore()
    assert not shown.call_args.args[1].is_ellipsized()
    # This short imported prompt used to wrap below its one-line bubble.
    for width, lines in ((53.046875, 1), (44, 2)):
        node = Node(-1, 2, "", (0, 0, width, 22), 0, 1, 0, 1, "a #11.36")
        ctx.save()
        with patch.object(PangoCairo, "show_layout") as shown:
            run(ctx, node, SimpleNamespace(active=1), 0, 0, None, 0, 0, 2, 14336, 400, 0)
        ctx.restore()
        assert shown.call_args.args[1].get_line_count() == lines


rounded_labels()


def rich_text():
    from io import BytesIO
    from struct import pack

    from host import rich_ranges

    text = "雪 bold \u202f\u202fabc\u202f\u202f"
    spans = ((4, 8, 7), (9, 15, 15), (15, 18, 8), (18, 24, 15))
    raw = b"".join(pack("<IIB", *span) for span in spans)
    assert rich_ranges(BytesIO(raw), text.encode(), 4) == spans
    for data, count in ((raw[:-1], 4), (raw, 25), (raw, -1), (raw + raw, 8),
                        (pack("<IIB", 1, 4, 7), 1), (pack("<IIB", 0, 2, 7), 1),
                        (pack("<IIB", 0, 25, 8), 1), (pack("<IIB", 0, 3, 77), 1)):
        try:
            rich_ranges(BytesIO(data), text.encode(), count)
        except ValueError:
            continue
        raise AssertionError((data, count))
    node = Node(-1, 2, "", (0, 0, 240, 24), 0, -1, 0, 1, text, spans)
    ctx = cairo.Context(cairo.ImageSurface(cairo.FORMAT_ARGB32, 240, 24))
    painter = SimpleNamespace(palette=(0, 0, 0x102030))
    with patch.object(PangoCairo, "show_layout", wraps=PangoCairo.show_layout) as shown:
        run(ctx, node, SimpleNamespace(code_size=12902), 0, 0xf1d22d, painter, 0, 0, 2, 14336, 400, 22)
    layout = shown.call_args.args[1]
    styles = layout.get_attributes().to_string().splitlines()
    assert "4 8 weight 670" in styles and '15 18 family "Liberation Mono"' in styles
    assert "15 18 foreground #f1f1d2d22d2d" in styles
    assert "9 15 background #101020203030" in styles
    assert "18 24 background #101020203030" in styles
    assert layout.get_text() == text and layout.get_line_count() == 1


rich_text()


def editor_advances():
    # The local system can map Inter to Liberation Sans. The highlight of
    # the final letter then used to fall entirely beyond the painted word.
    text = "preserve this selection"
    ctx = cairo.Context(cairo.ImageSurface(cairo.FORMAT_ARGB32, 2240, 550))
    with connect("split-black") as window:
        window.send(11, 2, value="a")
        window.send(14, value=text)
        window.send(0, 1)
        painter = Painter("split-black")
        with patch.object(PangoCairo, "show_layout", wraps=PangoCairo.show_layout) as shown:
            painter.draw(ctx, window)
        painted, = (call.args[1] for call in shown.call_args_list if call.args[1].get_text() == text)
        x, _, width, _ = painter.native["pane-2/prompt"].lines[0].selection
        assert window.selection() == "n" and width > 0
        if hasattr(Pango.FontMap, "add_font_file"):
            for i, expected in ((len(text)-1, x), (len(text), x+width)):
                actual = painted.get_cursor_pos(i)[0].x / Pango.SCALE
                assert abs(actual - expected) <= 0.5, (i, actual, expected)
        window.send(29, 1)
        painter.draw(ctx, window)
        layout, = (line for node, _, line, _ in painter.prompts if node.text == text)
        assert layout.get_size()[0] == painted.get_size()[0]


editor_advances()

def check_typography(window):
    assert window.code_size == 12902
    for i, verb, _, _, _, flags, pixels, weight, leading in window.commands:
        if verb != TEXT:
            continue
        node = window.tree[i]
        assert bool(flags & 1) == (node.face in (5, 6, 8))
        assert bool(flags & 2) == bool(node.wrap)
        assert bool(flags & 4) == (not node.wrap and node.face == 3 and len(node.text) <= 2)
        assert bool(flags & 8) == (node.kind == 9)
        heading = node.role == 2 and 11 <= node.kind <= 16
        assert (weight == 600) == heading
        assert bool(leading) == bool(node.role == 5 or heading or (node.spans and node.kind != 36) or node.links)
        if node.face == 3:
            assert (pixels, weight) == (10035, 700)
        if node.face == -1 and not heading:
            assert (pixels, weight) == (14336, 400)


scenes = sorted(Path("reference").glob("*.boxes.kn"))
for path in scenes:
    name = path.name.removesuffix(".boxes.kn")
    with connect(name) as window:
        check_typography(window)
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
    if window.viewport(2)[0] <= 0 or window.viewport(1)[0] != 0:
        raise SystemExit("caret reveal moved the wrong editor")
    node, (left, top, _, bottom), _, _ = painter.prompts[-1]
    end_offset = window.viewport(2)[0]
    native = painter.native[node.key]
    assert native.scroll == native.reveal == end_offset
    assert native.caret[2:] == (1.5, 22) and native.lines[-1].end == len(node.text.encode())
    assert painter.wheel(window, left + 2, top + 3, -1)
    painter.draw(cairo.Context(surface), window)
    assert window.viewport(2)[0] == max(0, end_offset - 48)
    assert painter.native[node.key].caret == (0, 0, 0, 0)
    assert not painter.wheel(window, left + 2, bottom + 3, -1)
    assert painter.wheel(window, left + 2, top + 3, 1)
    assert window.viewport(2)[1]
    painter.draw(cairo.Context(surface), window)
    assert window.viewport(2)[0] == end_offset
    window.send(*painter.pointer_event(window, left + 1, bottom - 4))
    if window.focus != len(node.text.encode()) - len("last line"):
        raise SystemExit("click missed the last visible line after scrolling")
    if painter.pointer_event(window, left + 1, bottom + 8)[0] != 13:
        raise SystemExit("clipped text intercepted a click")
    window.send(11, 2, 0, 0, "a")
    window.send(0)
    painter.draw(cairo.Context(surface), window)
    if window.focus != 0 or window.viewport(2)[0] != 0:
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
    target = painter.pointer_event(window, left.rect[0] + width * 0.8, top + 4)
    assert target[0] == 38
    window.send(*target)
    if (window.anchor, window.focus) != (2, 2):
        raise SystemExit("trailing click split a multibyte character")
    target = painter.pointer_event(window, x, top + layout.get_pixel_size()[1] - 4, True)
    assert target[0] == 39
    window.send(*target)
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
    window.send(4, 10)
    painter.draw(ctx, window)
    rows = painter.native[left.key].lines
    assert rows[0].start == 0
    window.send(3, 1)
    assert (window.anchor, window.focus) == (0, rows[1].start)
    painter.draw(ctx, window)
    assert any(line.selection[2] > 0 for line in painter.native[left.key].lines)
    window.send(5, 10)
    assert window.anchor == window.focus == len(window.record()[1])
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
