"""Exercise live frame composition without opening a window."""
import sys
from io import BytesIO
from pathlib import Path
from tempfile import TemporaryDirectory

import cairo

from host import (GROWTH_PUSH, GROWTH_POP, BOTTOM_FILL, BOX, BRAND, CONTROL, PAINT_HEADER, PAINT_OP, POP, PUSH, RGBA_FILL, TEXT,
                  HERE, Node, connect, paint_commands)
from paint import Painter


def table_shadow_pixels():
    from paint import table_body

    for scale in (1, 2):
        surface = cairo.ImageSurface(cairo.FORMAT_ARGB32, 128*scale, 48*scale)
        surface.set_device_scale(scale, scale)
        ctx = cairo.Context(surface)
        shadow = (0, 128, 256, 0, 0x112233, 128)
        for alpha in (0, 127, 255):
            ctx.set_operator(cairo.OPERATOR_CLEAR)
            ctx.paint()
            ctx.set_operator(cairo.OPERATOR_OVER)
            body = (64, 1024, 16256, 4096, 0xabcdef, (512 << 8) | alpha)
            rect = table_body(ctx, body, [shadow], (0, 0, 128, 48))
            assert rect == (1/scale, 8, 128-2/scale, 32)
            surface.flush()
            center = 24*scale*surface.get_stride() + 64*scale*4
            actual = int.from_bytes(surface.get_data()[center:center+4], sys.byteorder) >> 24
            if alpha:
                assert actual == alpha
            else:
                assert 120 <= actual <= 130


def growth_pixels():
    node = Node(-1, 0, "scroll", (0, 0, 8, 24), 37, 0, 1, 0, "")
    ops = [(0, GROWTH_PUSH, 0, 16*64, 0x4800, 0, 0, 0, 0),
           (0, RGBA_FILL, 0, 0, 0, 8*128, 24*128, 0xffffff, 255),
           (0, GROWTH_POP, 0, 0, 0, 0, 0, 0, 0)]
    painter = Painter(None)
    painter.palette = (0,)
    for scale in (1, 2):
        surface = cairo.ImageSurface(cairo.FORMAT_A8, 8*scale, 24*scale)
        surface.set_device_scale(scale, scale)
        painter.paint_items(cairo.Context(surface), None, ((node, op) for op in ops))
        column = bytes(surface.get_data())[::surface.get_stride()]
        assert column[:8*scale] == bytes([255])*(8*scale)
        assert column[16*scale:] == bytes(8*scale)
        ramp = column[8*scale:16*scale]
        assert all(a > b for a, b in zip(ramp, ramp[1:]))


def malformed():
    tree = [Node(-1, 0, "root", (0, 0, 1, 1), 0, 0, 1, 0, "")]

    def header(count, magic=b"P3D4", color=0, code_size=12902):
        return PAINT_HEADER.pack(magic, count, *([color] * 27), code_size)

    def command(verb, index=0, ink=0):
        return PAINT_OP.pack(index, verb, ink, 0, 0, 0, 0, 0, 0)

    valid = header(2) + command(PUSH) + command(POP)
    assert len(paint_commands(BytesIO(valid), tree)[1]) == 2
    bad = [valid[:PAINT_HEADER.size-1], valid[:-1], header(0, b"P3D2"), header(0, code_size=0), header(0, color=1 << 24),
           header(8) + command(BOX) * 8, header(1) + command(BOX, index=1),
           header(1) + command(BOX, ink=27)]
    bad.extend(header(1) + command(v) for v in (PUSH, POP, 0, RGBA_FILL, 10, BRAND, TEXT, CONTROL))
    bad.append(header(2) + PAINT_OP.pack(0, PUSH, 0, 0, 0, 0, 0, -1, 0) + command(POP))
    retained = []
    marked = header(2) + command(PUSH | 128) + command(POP | 128)
    assert paint_commands(BytesIO(marked), tree, retained)[1] == tuple(retained)
    assert [op[1] for op in retained] == [PUSH, POP]
    bad.append(header(2) + command(PUSH | 128) + command(POP))
    bad.append(header(2) + command(PUSH) + command(POP | 128))
    bad.append(header(1) + command(15 | 128))
    for ink, width, height, rgb, alpha in ((1, 64, 10, 0, 0), (0, 0, 10, 0, 0),
                                            (0, 64, -1, 0, 0), (0, 64, 1, 1 << 24, 0),
                                            (0, 64, 1, 0, 256), (0, 64, 1, 0, -1)):
        bad.append(header(1) + PAINT_OP.pack(0, RGBA_FILL, ink, 0, 0, width, height, rgb, alpha))
    for payload in bad:
        try:
            paint_commands(BytesIO(payload), tree)
        except ValueError:
            continue
        raise AssertionError(payload)

    head = [Node(-1, 0, "header", (0, 0, 20, 24), 25, 0, 1, 0, "")]
    for radius in (0, 352, 704, 705, 1023, 1024, 1728, 1729, 2048):
        raw = header(2) + PAINT_OP.pack(0, PUSH, 0, 0, 0, 0, 0, radius, 0) + command(POP)
        try:
            paint_commands(BytesIO(raw), head)
        except ValueError:
            assert radius in (705, 1023, 1729, 2048)
        else:
            assert radius in (0, 352, 704, 1024, 1728)

    viewport = [Node(-1, 0, "scroll", (0, 0, 416, 120), 37, 0, 1, 0, "")]
    for height, ramp in ((64, 0), (7680, 0x4e00), (0, 1), (7682, 0), (1, -1), (1, 0x4e01)):
        raw = header(2) + PAINT_OP.pack(0, GROWTH_PUSH, 0, height, ramp, 0, 0, 0, 0) + command(GROWTH_POP)
        try:
            paint_commands(BytesIO(raw), viewport)
        except ValueError:
            assert height not in (64, 7680)
        else:
            assert height in (64, 7680)
    for bits in (1, 9215, 9216, 31743, 31744, 32256, 65535):
        raw = header(2) + PAINT_OP.pack(0, PUSH, 0, bits, 0, 1536, 16384, 6, 0) + command(POP)
        try:
            paint_commands(BytesIO(raw), viewport)
        except ValueError:
            assert bits not in (9216, 31743)
        else:
            assert bits in (9216, 31743)

    tree = [Node(-1, 0, "row", (0, 0, 20, 24), 26, 0, 0, 0, "")]
    fill = [0, 0, 2560, 3072, 0xcc8844, (704 << 8) + 128]
    raw = header(1) + PAINT_OP.pack(0, BOTTOM_FILL, 0, *fill)
    assert paint_commands(BytesIO(raw), tree)[1][0][3:] == tuple(fill)
    for slot, invalid in enumerate((1, 2, 0, 200, -1, (705 << 8) + 128)):
        values = fill.copy()
        values[slot] = invalid
        try:
            paint_commands(BytesIO(header(1) + PAINT_OP.pack(0, BOTTOM_FILL, 0, *values)), tree)
        except ValueError:
            continue
        raise AssertionError(values)

    tree = [Node(-1, 5, "field", (0, 0, 120, 22), 9, 1, 1, 1, "a")]
    style = [0, -1, 10, 14336, 400, 22]
    good = header(1) + PAINT_OP.pack(0, TEXT, 3, *style)
    assert paint_commands(BytesIO(good), tree)[1][0][3:] == tuple(style)
    bad_leading = header(1) + PAINT_OP.pack(0, TEXT, 3, *style[:-1], -22938)
    try:
        paint_commands(BytesIO(bad_leading), tree)
    except ValueError:
        pass
    else:
        raise AssertionError("table leading on editor")
    for slot, invalid in enumerate((3, 5, 6, -1, 401, 0)):
        args = style.copy()
        args[slot] = invalid
        payload = header(1) + PAINT_OP.pack(0, TEXT, 3, *args)
        try:
            paint_commands(BytesIO(payload), tree)
        except ValueError:
            continue
        raise AssertionError(args)


def live_palette():
    with TemporaryDirectory() as directory:
        scene = Path(directory) / "state.kn"
        source = (HERE / "reference/split-black.kn").read_text()
        for gray, expected in ((159, (0x1b231f, 0x281e1f)), (160, (0xd2e0d7, 0xe9d7d7))):
            scene.write_text(source.replace("0 789516 1579032", f"{gray * 65793} 789516 1579032"))
            with connect(scene) as window:
                assert window.palette[8:10] == expected
        scene.write_text(source.replace("background rail surface", "rail background surface")
                         .replace("0 789516 1579032", "789516 1193046 1579032"))
        with connect(scene) as window:
            scene.unlink()
            painter = Painter(scene)
            surface = cairo.ImageSurface(cairo.FORMAT_ARGB32, 32, 32)
            active = set()
            for _ in range(2):
                active.add(window.active)
                assert window.palette[:3] == (0x123456, 789516, 1579032)
                painter.draw(cairo.Context(surface), window)
                assert painter.palette == window.palette
                borders = {window.tree[i].key: ink for i, verb, ink, *args in window.commands
                           if verb == BOX and args[-2:] == [15, 1]}
                assert borders[f"pane-{window.active}"] == 6
                assert list(borders.values()).count(6) == 1
                editors = [window.tree[i].key for i, verb, _, _, editor, *_ in window.commands
                           if verb == TEXT and editor == -1]
                assert editors == [f"pane-{window.active}/prompt"]
                x, y, _, _ = next(n.rect for n in window.tree if n.role == 5 and n.key not in editors)
                window.send(13, 0, int(x) + 1, int(y) + 2)
            assert len(active) == 2


def contrast_palette():
    source = (HERE / "reference/split-black.kn").read_text()
    authored = "0 789516 1579032 16777215 11776947"
    # Rune Kit legible_on_all on the three desktop backgrounds, at 4.5 and 7.
    cases = [
        ((0, 0x0c0c0c, 0x181818, 0x303030, 0x705050), (0x818181, 0x947b7b), (0xa3a3a3, 0xb29f9f)),
        ((0xffffff, 0xeeeeee, 0xfefefe, 0xbbbbbb, 0x00eeff), (0x6c6c6c, 0x007881), (0x4f4f4f, 0x00585f)),
        ((0, 0xffffff, 0x808080, 0x888888, 0x123456), (0x484848, 0x2d4a6a), (0x484848, 0x2d4a6a)),
    ]
    with TemporaryDirectory() as directory:
        scene = Path(directory) / "contrast.kn"
        for colors, normal, high in cases:
            base = source.replace(authored, " ".join(map(str, colors)))
            scene.write_text(base)
            with connect(scene) as w:
                original, geometry = w.palette, w.layout
                assert original[:5] == colors
            for mode, expected in enumerate((normal, high)):
                scene.write_text(base + "\ntable palette_contrast {\n increased\n "+str(mode)+"\n}\n")
                with connect(scene) as w:
                    assert w.layout == geometry
                    assert w.palette == colors[:3] + expected + original[5:]
                    w.send(16, x=1200, y=800)
                    assert w.palette[3:5] == expected


contrast_palette()
malformed()
growth_pixels()
table_shadow_pixels()
live_palette()
print("desktop paint commands, clipping, live palette and active pane passed")
