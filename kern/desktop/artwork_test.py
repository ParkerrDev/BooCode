"""Replay authored provider and brand art against the original renderer."""
from functools import lru_cache
from pathlib import Path
import sys
from tempfile import TemporaryDirectory
from struct import iter_unpack, pack, unpack_from
from subprocess import check_output, run
from types import SimpleNamespace
from zlib import decompress

import cairo
import gi

from artwork_reference import SIZES
from host import HERE
from paint import artwork as worker
from paint import BANK, brand, provider_image, provider_mark, rgb, surface

ROOT = HERE.parents[1]

gi.require_version("Rsvg", "2.0")
from gi.repository import Rsvg


# Independent readers for the installed formats before the native worker.
@lru_cache(maxsize=1)
def artwork():
    return read_artwork(BANK.read_bytes())


def read_artwork(data):
    raw = memoryview(data)
    if len(raw) < 8:
        raise ValueError("short artwork header")
    tag, count = unpack_from("<4sI", raw)
    if tag != b"P3A2" or count != 22:
        raise ValueError("incompatible desktop artwork")
    pos = 8
    records = {}
    for _ in range(count):
        if pos + 8 > len(raw):
            raise ValueError("short artwork record")
        n, size = unpack_from("<II", raw, pos)
        pos += 8
        if not 0 < n <= 64 or not size or pos + n + size > len(raw):
            raise ValueError("invalid artwork record")
        key = bytes(raw[pos:pos+n]).decode("ascii")
        pos += n
        if key in records:
            raise ValueError("duplicate artwork record")
        records[key] = raw[pos:pos+size]
        pos += size
    if pos != len(raw):
        raise ValueError("extra artwork data")
    return records


@lru_cache(maxsize=19)
def provider_data(name):
    raw = artwork()[name]
    length, count = unpack_from("<II", raw)
    pos = 8 + length
    if count > 64 or length < 48 or pos > len(raw):
        raise ValueError("invalid provider record")
    rasters = {}
    for _ in range(count):
        side, = unpack_from("<I", raw, pos)
        pos += 4
        end = pos + 4 * side * side
        if not 0 < side <= 640 or end > len(raw) or side in rasters:
            raise ValueError("invalid provider raster")
        rasters[side] = raw[pos:end]
        pos = end
    if pos != len(raw):
        raise ValueError("extra provider data")
    return raw[8:8+length], rasters


@lru_cache(maxsize=1)
def stroke_bank():
    return read_strokes(BANK.with_suffix(".strokes").read_bytes())


def read_strokes(data):
    raw = memoryview(data)
    if len(raw) < 8 or unpack_from("<4sI", raw) != (b"P3S1", 63):
        raise ValueError("incompatible control masks")
    pos = 8
    masks = {}
    for _ in range(63):
        if pos + 8 > len(raw):
            raise ValueError("short control record")
        length, count = unpack_from("<II", raw, pos)
        pos += 8
        if not 0 < length <= 28672 or length % 28 or count != 16 or pos + length > len(raw):
            raise ValueError("invalid control record")
        key = bytes(raw[pos:pos+length])
        pos += length
        sizes = {}
        for _ in range(count):
            if pos + 4 > len(raw):
                raise ValueError("short control size")
            side, = unpack_from("<I", raw, pos)
            pos += 4
            end = pos + side * side
            if not 0 < side <= 640 or end > len(raw) or side in sizes:
                raise ValueError("invalid control mask")
            sizes[side] = raw[pos:end]
            pos = end
        masks[key] = sizes
    if pos != len(raw):
        raise ValueError("extra control data")
    return masks


def trace(ctx, drawing):
    ctx.new_path()
    for verb, a, b, u, v, x, y in drawing:
        if verb == 77:
            ctx.move_to(x, y)
        elif verb == 76:
            ctx.line_to(x, y)
        elif verb == 67:
            ctx.curve_to(a, b, u, v, x, y)
        elif verb == 90:
            ctx.close_path()
        else:
            raise ValueError("invalid path command")


# Keep the former Cairo renderer as an independent check of the vector
# packets against the authored SVGs, even after native rasterization.
@lru_cache(maxsize=20)
def vector_image(provider, dark):
    name = provider if provider == "antigravity" else provider + ("-dark" if dark else "-light")
    raw, _ = provider_data(name)
    view = unpack_from("<4d", raw)
    pos = 32
    layers = []
    while pos < len(raw):
        kind, even, ink, size = unpack_from("<4I", raw, pos)
        pos += 16
        if kind == 1:
            coords = unpack_from("<4d", raw, pos)
            pos += 32
            end = pos + 12 * ink
            ink = [coords, tuple(iter_unpack("<dI", raw[pos:end]))]
            pos = end
        elif kind == 2:
            if unpack_from("<4d", raw, pos) != (0, 1, 24, 23) or view != (0, 0, 24, 24) or layers:
                raise ValueError("unsupported artwork mask")
            pos += 32
        elif kind != 0:
            raise ValueError("unsupported artwork layer")
        if not size or size % 28 or pos + size > len(raw):
            raise ValueError("incomplete artwork path")
        drawing = tuple(iter_unpack("<I6f", raw[pos:pos+size]))
        pos += size
        if kind == 2:
            if len(raw) - pos != 144 * 144 * 4:
                raise ValueError("invalid artwork field")
            ink = surface(bytearray(raw[pos:]), 144)
            pos = len(raw)
        layers.append((drawing, even, ink))
    return view, layers


def vector_mark(ctx, node, dark):
    (left, top, width, height), layers = vector_image(node.text, dark)
    x, y, w, h = node.rect
    scale = min(w / width, h / height)
    ctx.translate(x + (w - width * scale) / 2, y + (h - height * scale) / 2)
    ctx.scale(scale, scale)
    ctx.translate(-left, -top)
    for drawing, even, ink in layers:
        trace(ctx, drawing)
        ctx.set_fill_rule(cairo.FILL_RULE_EVEN_ODD if even else cairo.FILL_RULE_WINDING)
        if isinstance(ink, int):
            ctx.set_source_rgb(*rgb(ink))
        elif isinstance(ink, list):
            coords, stops = ink
            gradient = cairo.LinearGradient(*coords)
            for offset, color in stops:
                gradient.add_color_stop_rgb(offset, *rgb(color))
            ctx.set_source(gradient)
        else:
            pattern = cairo.SurfacePattern(ink)
            pattern.set_matrix(cairo.Matrix(xx=ink.get_width() / width, yy=ink.get_height() / height))
            pattern.set_extend(cairo.EXTEND_PAD)
            ctx.set_source(pattern)
        ctx.fill()


def render(node, size, reference, dark):
    surface = cairo.ImageSurface(cairo.FORMAT_ARGB32, size, size)
    ctx = cairo.Context(surface)
    if reference == "vector":
        vector_mark(ctx, node, dark)
    elif reference:
        box = Rsvg.Rectangle()
        box.width = box.height = size
        reference.render_document(ctx, box)
    else:
        provider_mark(ctx, node, dark)
    return bytes(surface.get_data())


def providers():
    count = 0
    rune = memoryview(decompress((HERE / "reference/provider.bgra.z").read_bytes()))
    pos = 0
    native_error = 0
    vector_error = 0
    files = sorted((ROOT / "desktop/providers").glob("*.svg"))
    expected = {f"{p}-{mode}" for p in ("claudeAgent", "codex", "opencode", "cursor", "grok",
                                       "kiro", "muse", "openrouter", "pi") for mode in ("dark", "light")}
    assert {file.stem for file in files} == expected | {"antigravity"}
    assert set(artwork()) == expected | {"antigravity", "plain", "mark", "code"}
    for file in files:
        reference = Rsvg.Handle.new_from_file(str(file))
        name, _, mode = file.stem.partition("-")
        scores = []
        for size in SIZES:
            node = SimpleNamespace(text=name, rect=(0, 0, size, size))
            expected = render(node, size, reference, mode == "dark")
            actual = render(node, size, None, mode == "dark")
            vector = render(node, size, "vector", mode == "dark")
            target = rune[pos:pos + len(actual)]
            pos += len(actual)
            errors = [abs(a - b) for a, b in zip(target, actual, strict=True)]
            native_error += sum(errors)
            vector_error += sum(abs(a - b) for a, b in zip(target, vector, strict=True))
            assert max(errors) <= 64 and sum(errors) <= 2 * len(actual), (file, size)
            assert all(max(actual[i:i+3]) <= actual[i+3] for i in range(0, len(actual), 4))
            error = [abs(a - b) for a, b in zip(expected, vector, strict=True)]
            scores.append((sum(error) / len(error), max(error), size))
            count += 1
        if name == "antigravity":
            # librsvg applies filters at the target size. Our field retains
            # subpixel detail even for the smallest provider badges.
            assert max(scores)[0] < 5.1, scores
        else:
            assert max(scores)[0] < 0.01 and max(e[1] for e in scores) <= 6, (file, scores)
    assert pos == len(rune) and native_error * 8 < vector_error, (pos, native_error, vector_error)
    return count


def brands():
    for kind, name in enumerate(("plain", "mark", "code"), 4):
        raw = (ROOT / f"assets/brain/{name}.rgba").read_bytes()
        expected = bytearray()
        for r, g, b, a in zip(*[raw[k::4] for k in range(4)], strict=True):
            expected.extend((b * a // 255, g * a // 255, r * a // 255, a))
        assert bytes(brand(kind).get_data()) == expected, name


def packed_sizes():
    renderer = [HERE / "build/artwork", "render"]
    expected = {scale * side for side in (13, 14, 16, 17, 18, 24, 30) for scale in (1, 2)}
    for name in artwork().keys() - {"plain", "code", "mark"}:
        vector, rasters = provider_data(name)
        assert set(rasters) == expected
        for side, raster in rasters.items():
            assert bytes(provider_image(name, side, side).get_data()) == raster, (name, side)
            packet = pack("<II", side, side) + vector
            assert check_output(renderer, input=packet, timeout=5) == raster, (name, side)
    vector, _ = provider_data("muse-dark")
    for packet in (b"", pack("<II", 0, 1) + vector, pack("<II", 641, 1) + vector,
                   pack("<II", 16, 16) + vector[:-1]):
        result = run(renderer, input=packet, capture_output=True, timeout=5)
        assert result.returncode in (1, 2) and not result.stdout


def scaling():
    provider_image.cache_clear()
    for scale in (1, 1.5, 2, 3):
        width, height = int(30 * scale), int(18 * scale)
        target = cairo.ImageSurface(cairo.FORMAT_ARGB32, width, height)
        target.set_device_scale(scale, scale)
        node = SimpleNamespace(text="muse", rect=(0, 0, 30, 18))
        provider_mark(cairo.Context(target), node, True)
        expected = provider_image("muse-dark", width, height)
        assert bytes(target.get_data()) == bytes(expected.get_data())
        assert any(target.get_data())
    assert provider_image.cache_info().hits == 4


def bank_errors():
    raw = BANK.read_bytes()
    for bad in (b"", raw[:8], raw[:12], raw[:-1], raw + b"x", b"P3A0" + raw[4:],
                raw.replace(b"codex-dark", b"grok-light", 1)):
        try:
            read_artwork(bad)
        except ValueError:
            continue
        raise AssertionError("accepted damaged artwork bank")


def worker_errors():
    command = [HERE / "build/artwork", "serve"]
    art, strokes = BANK.read_bytes(), BANK.with_suffix(".strokes").read_bytes()
    with TemporaryDirectory() as folder:
        files = [Path(folder) / BANK.name, Path(folder) / "desktop.strokes"]
        for i, raw in enumerate((art, strokes)):
            files[1-i].write_bytes((strokes, art)[i])
            damaged = [b"", raw[:8], raw[:-1], raw+b"x", bytes(8)+raw[8:], raw[:8]+bytes(8)+raw[16:]]
            if i == 0:
                damaged.append(raw.replace(b"codex-dark", b"grok-light", 1))
                start = 16 + unpack_from("<I", raw, 8)[0]
                first = start + 8 + unpack_from("<I", raw, start)[0]
                second = first + 4 + 4 * unpack_from("<I", raw, first)[0]**2
                damaged.append(raw[:second]+raw[first:first+4]+raw[second+4:])
            for bad in damaged:
                files[i].write_bytes(bad)
                result = run(command, cwd=folder, input=b"", capture_output=True, timeout=5)
                assert result.returncode == 2 and not result.stdout, (i, len(bad))
    for bad in (b"x", pack("<III", 14, 14, 3)+b"x", pack("<III", 14, 14, 1)+b"?",
                pack("<III", 641, 1, 1), pack("<III", 0, 0, 28), pack("<III", 16, 0, 27),
                pack("<III", 2, 2, 65), pack("<III", 16, 0, 28)+bytes(28),
                pack("<III", 14, 14, 5)+b"plain"):
        result = run(command, cwd=BANK.parent, input=bad, capture_output=True, timeout=5)
        assert result.returncode == 2 and not result.stdout, bad


def task_masks():
    from hashlib import sha256
    from paint import CHECK_MASK, device_plan, draw_mask

    # Rune 6310d14246e7, TextSystem::icon_quad_sized at every 1/64 pixel
    # through 32 px and icon_coverage at all integer worker sizes.
    for step, limit, expected in (
        (1, 2048, "775bcfe61cdb0850e17e8d2dd2367c01ee5432d50e308d45e9af0bd52d9b52bf"),
        (64, 640*64, "effe4c0b481060e7dd72d80200b67c3fa3c75b0a5f3179103c11eeced2954d68"),
    ):
        digest = sha256()
        for units in range(step, limit+1, step):
            size = units/64
            side, rows, x, y, ratio, exact = device_plan(CHECK_MASK, (0, 0, size, size), (1, 1), 0)
            assert side == rows == max(1, (units+62)//64)
            assert (x, y, ratio, exact) == (0, 0, 1, size)
            stride = (side+3)//4*4
            key = b"kit-check" + pack("<f", exact)
            mask = worker.read(key, side, 0, stride*side)
            for i in range(0, len(mask), stride):
                digest.update(mask[i:i+side])
                assert not any(mask[i+side:i+stride])
        assert digest.hexdigest() == expected

    # A 13 point checkbox has an 8.125 point glyph on a snapped origin.
    for scale, side in ((1, 9), (2, 17)):
        target = cairo.ImageSurface(cairo.FORMAT_A8, 24, 24)
        target.set_device_scale(scale, scale)
        ctx = cairo.Context(target)
        ctx.translate(1, 1)
        draw_mask(ctx, (.25, .25, 8.125, 8.125), b"kit-check")
        target.flush()
        offset = 1 if scale == 1 else 3
        stride = (side+3)//4*4
        key = b"kit-check" + pack("<f", 8.125*scale)
        alpha = worker.read(key, side, 0, stride*side)
        expected = bytearray(24*24)
        for y in range(side):
            i = (y+offset)*24 + offset
            expected[i:i+side] = alpha[y*stride:y*stride+side]
        assert bytes(target.get_data()) == expected
    for name, size in ((b"kit-check", float("nan")), (b"kit-check", 0),
                       (b"kit-check", 7), (b"kit-check", 8.25), (b"bad-check", 8)):
        payload = pack("<3I9sf", 8, 0, 13, name, size)
        reply = run([HERE / "build/artwork", "serve"], cwd=BANK.parent,
                    input=payload, capture_output=True, timeout=5)
        assert reply.returncode == 2 and not reply.stdout


def picture_help_bounds():
    from paint import picture_help, picture_help_plan

    # Rune system help uses the gap for the requested side even after
    # flipping. A card that fits neither side stays below and clamps.
    def plan(y, height=10):
        return picture_help_plan((40.25, y, 20.5, height), (0, 0, 100, 100), (17, 16), (1.5, 1.5))

    assert plan(56) == ((35, 72, 31, 24), (53/1.5, 72, 47/1.5, 24))
    assert plan(56+1/64)[0] == (35, 26+1/64, 31, 24)
    assert plan(20, 66)[0] == (35, 72, 31, 24)
    assert plan(34, 66)[0] == (35, 4, 31, 24)
    target = cairo.ImageSurface(cairo.FORMAT_ARGB32, 240, 160)
    node = SimpleNamespace(rect=(210, 131, 24, 20), picture_title="A & B")
    for dark in (False, True):
        ctx = cairo.Context(target)
        x, y, width, height = picture_help(ctx, node, (0, 0, 240, 160), dark)
        assert x + width == 236 and y + height == 125
        target.flush()
        assert any(target.get_data())

    for index, bad in ((0, b"bad!"), (3, -1), (5, 0), (7, -1), (9, 0), (10, float("inf"))):
        fields = [b"P3H1", 0, 0, 64, 64, 6400, 6400, 17, 16, 1, 1]
        fields[index] = bad
        data = pack("<3I4s8i2f", 0, 0, 44, *fields)
        result = run([HERE / "build/artwork", "serve"], cwd=BANK.parent, input=data,
                     capture_output=True, timeout=5)
        assert result.returncode == 2 and not result.stdout


def device_plans():
    from paint import (CHECK_MASK, CONTROL_MASK, GROWTH, HORIZONTAL_EDGE,
                       ICON, VERTICAL_EDGE, device_plan)

    def plan(mode, w, h, scales=(1, 1), shown=0):
        return device_plan(mode, (-1.5, 2.5, w, h), scales, shown)

    assert plan(GROWTH, 8, 12.5, shown=4)[2:] == (-1.5, 2.5, 8, 4.5)
    assert plan(GROWTH, 8, 12.25, shown=1/64)[-1] == 1/64
    assert plan(HORIZONTAL_EDGE, 131072, 3)[:4] == (65536, 1, .5, .75)
    assert plan(VERTICAL_EDGE, 8, 4, (1, 1.125))[:4] == (5, 1, 1.25, -3.125)
    assert plan(ICON, 8.5, 9.5)[:2] == (8, 10)
    assert plan(ICON, 160, 1280)[:2] == (80, 640)
    assert plan(CONTROL_MASK, 9, 5, (1, 1.5)) == (8, 8, .5, 2.5, .625, 0)
    assert plan(CHECK_MASK, 1280, 1280) == (640, 640, -1, 3, 2, 640)

    for index, value in ((0, b"bad!"), (1, 6), (2, float("inf")), (3, float("nan")),
                         (4, -1), (5, 0), (6, 0), (7, -1), (8, 1)):
        fields = [b"P3G1", VERTICAL_EDGE, 0, 0, 8, 4, 1, 1, 0]
        fields[index] = value
        payload = pack("<3I4sI7d", 0, 0, 64, *fields)
        result = run([HERE / "build/artwork", "serve"], cwd=BANK.parent,
                     input=payload, capture_output=True, timeout=5)
        assert result.returncode == 2 and not result.stdout, fields


def edge_masks():
    from paint import edge_mask, edge_row

    # Rune 6310d14246e7 clip_alpha_stops, evaluated at pixel centers.
    rows = ([3, 21, 45, 62, 62, 45, 21, 3],
            [1, 6, 16, 27, 40, 51, 59, 63, 63, 59, 51, 40, 27, 16, 6, 1])
    for scale, expected in enumerate(rows, 1):
        target = cairo.ImageSurface(cairo.FORMAT_A8, 8*scale, 3)
        target.set_device_scale(scale, scale)
        ctx = cairo.Context(target)
        ctx.translate(-10, 0)
        ctx.set_source_rgba(0, 0, 0, 1)
        ctx.mask(edge_mask(ctx, (10, 0, 8, 3), 0x4800, 0x4800, 512, 16384))
        target.flush()
        assert bytes(target.get_data()) == bytes(expected)*3
        legacy = edge_row(8*scale, 8, 65536, 65536, 512, 0)
        assert bytes(legacy.get_data()) == bytes(expected)
    # A hard edge ends half a device pixel outside the first sample at 2x.
    hard = edge_row(16, 8, 0, 0x4400, 256, 16384)
    assert bytes(hard.get_data())[0] == 255
    linear = edge_row(7, 7, 0xc400, 0, 256, 16384)
    assert bytes(linear.get_data()) == bytes([32, 96, 159, 223, 255, 255, 255, 0])
    stops = pack("<If6I", 8, 8, 0x4800, 0, 512, 16384+32768, 6561842, 11048548)
    assert worker.read(stops, 0, 0, 8) == bytes([10, 31, 62, 106, 149, 193, 224, 245])
    command = [HERE / "build/artwork", "serve"]
    for index, value in ((0, 0), (0, 65537), (1, float("nan")), (1, -1), (2, 0x7c00),
                         (3, 0xffff), (4, 0), (5, 131072), (6, 1 << 24), (7, 1 << 24)):
        args = [8, 8, 0x4800, 0, 512, 16384, 0, 0]
        args[index] = value
        payload = pack("<4If6I", 0, 0, 32, *args)
        reply = run(command, cwd=BANK.parent, input=payload, capture_output=True, timeout=5)
        assert reply.returncode == 2 and not reply.stdout


def shadow_masks():
    from paint import shadow_tiles

    # Rune 6310d14246e7 sdf::shadow at fractional pixel centers.
    samples = (8, 40, 80, 94, 94, 80, 40,
               26, 109, 190, 211, 211, 190, 109,
               39, 148, 233, 251, 251, 233, 148)
    for inset in (False, True):
        raw = pack("<3I6f", 7, 3, int(inset), -3.5, -2.25, 2.75, 2, 1.5, .8)
        tile, = shadow_tiles((1.25, .75, 5.5, 4), (0, 0, 7, 3), 1.5, .8, 1, inset)
        mask = tile[2]
        assert worker.read(raw, 0, 0, 24) == bytes(mask.get_data())
        values = bytes(255-v if inset else v for v in samples)
        assert bytes(mask.get_data()) == b"".join(values[i:i+7]+b"\0" for i in range(0, 21, 7))

    command = [HERE / "build/artwork", "serve"]
    for index, value in ((0, 0), (0, 2049), (1, 0), (1, 129), (2, 2),
                         (3, float("nan")), (4, float("inf")), (5, 0), (6, -1),
                         (7, 3), (7, -1), (8, .25)):
        args = [7, 3, 0, -3.5, -2.25, 2.75, 2, 1.5, .8]
        args[index] = value
        payload = pack("<6I6f", 0, 0, 36, *args)
        reply = run(command, cwd=BANK.parent, input=payload, capture_output=True, timeout=5)
        assert reply.returncode == 2 and not reply.stdout


def shadow_geometry():
    from paint import shadow_tiles

    def bounds(rect, clip, inset=False, scale=1):
        return [(x, y, mask.get_width(), mask.get_height())
                for x, y, mask in shadow_tiles(rect, clip, 2, 1, scale, inset)]

    rect = (10.25, 12.5, 24, 20)
    assert bounds(rect, (-8, -8, 128, 128)) == [(7, 9, 31, 27)]
    assert bounds(rect, (1, 2, 6, 3)) == []
    assert bounds(rect, (1, 2, 6, 3), True) == [(1, 2, 5, 1)]
    assert bounds(rect, (10.25, 13, 14.25, 16.75), scale=1.5) == [(15, 19, 7, 7)]
    assert bounds((-12, -24, 3000, 300), (-.25, -1.25, 2048.5, 127.25)) == [
        (-1, -2, 2048, 128), (-1, 126, 2048, 2), (2047, -2, 2, 128), (2047, 126, 2, 2)]
    # A binary32 cast center would discard the fractional coordinate here.
    for x in (0, 1 << 26, -(1 << 26)):
        tile, = shadow_tiles((x+1.25, .75, 5.5, 4), (x, 0, x+7, 3), 1.5, .8, 1, False)
        assert tile[:2] == (x, 0)
        assert bytes(tile[2].get_data())[:7] == bytes((8, 40, 80, 94, 94, 80, 40))

    command = [HERE / "build/artwork", "serve"]
    for index, value in ((0, float("nan")), (1, float("inf")), (2, 0), (3, -1),
                         (8, -1), (9, .25), (10, 0), (10, 4097), (11, 2), (12, 1)):
        args = [1, 2, 4, 5, 0, 0, 20, 20, 2, 1, 1, 0, 0]
        args[index] = value
        payload = pack("<3I11d2I", 0, 0, 96, *args)
        reply = run(command, cwd=BANK.parent, input=payload, capture_output=True, timeout=5)
        assert reply.returncode == 2 and not reply.stdout


def rounded_plans():
    from paint import rounded_plan

    def request(mode, rect, radius, extra=(0, 0, 0, 0)):
        return pack("<4sI9d", b"P3R1", mode, *rect, radius, *extra)

    rect = (1.25, 2.5, 8, 6)
    assert rounded_plan(request(0, rect, 9)) == (2, 0, 4.25, 5.5, 6.25, 5.5, 3, 0)
    assert rounded_plan(request(2, rect, 2, (.5, 0, 0, 0))) == (2, 0, 3.25, 4.5, 7.25, 6.5, 1.75, .5)
    assert rounded_plan(request(2, rect, 1, (3, 0, 0, 0))) == (1, 0, 2.75, 4, 5, 3, 0, 3)
    assert rounded_plan(request(1, rect, 2, (90, 90, 100, 100)))[0] == 0
    for y in (0, 1 << 26, -(1 << 26)):
        huge = (-5, y-10000000, 50, 20000000)
        clip = (0, y+.25, 32, y+8.75)
        assert rounded_plan(request(1, huge, 3, clip)) == (2, 0, -1, y-.75, 33, y+9.75, 3, 0)
    for payload in (request(0, rect, -1), request(1, rect, 2, (3, 7, 2, 9)),
                    request(3, rect, 0), request(2, rect, 3), request(0, rect, float("nan")),
                    request(0, rect, 0, (1, 0, 0, 0)), bytes(80)):
        reply = run([HERE / "build/artwork", "serve"], cwd=BANK.parent, capture_output=True,
                    input=pack("<3I", 0, 0, len(payload))+payload, timeout=5)
        assert reply.returncode == 2 and not reply.stdout


def card_plans():
    from paint import card_plan

    # Outer layers retain their relative order before the fill. Inset
    # layers retain theirs after it, even when the source interleaves them.
    body = (64, 1024, 16256, 4096, 0xabcdef, (512 << 8) | 127)
    layers = ((0, 0, 0, 8192, 0x110000, 511), (0, 0, 0, 64, 0x220000, 255),
              (128, 0, 0, 0, 0x330000, 511), (-1, 1, 3, 0, 0x440000, 255),
              (0, 0, 0, -64, 0x550000, 255), (0, 0, 0, 0, 0x660000, 255),
              (128, 0, 0, 0, 0x770000, 0), (0, 0, 640, -32, 0x880000, 511))
    bounds, ops = card_plan(body, layers, 0, 128, 1)
    assert bounds == (1, 8, 126, 32, 4)
    assert [op[:2] for op in ops] == [
        (19, 0x220000ff), (18, 0x440000ff), (1, 0xabcdef7f),
        (12, 0x110000ff), (9, 0x330000ff), (10, 0x880000ff)]
    assert ops[0][2:] == (.5, 7.5, 127, 33, 4.5, 0)
    assert ops[1][2:] == (1-1/64, 8+1/64, 126, 32, 4, .5)
    assert ops[-1][2:] == (.75, 7.75, 126.5, 32.5, 4.25, 2.5)
    assert card_plan(body, layers, 0, 1, 1)[1] == ()
    assert len(card_plan(body, (layers[3],)*8, 0, 128, 2)[1]) == 9

    def request(args):
        return pack("<4s3d12i", *args)

    args = [b"P3C1", 0, 128, 1, *body, *layers[0]]
    invalid = [request(args)[:-1], request(args)+bytes(8*24)]
    for index, value in ((0, b"bad!"), (1, float("nan")), (2, -1), (3, 0),
                         (3, float("inf")), (6, 0), (7, -1), (8, 1<<24), (9, -1),
                         (10, -16385), (11, 16385), (12, -1), (13, 16385),
                         (14, 1<<24), (15, 512)):
        invalid.append(request(args[:index]+[value]+args[index+1:]))
    for key in invalid:
        result = run([HERE / "build/artwork", "serve"], cwd=BANK.parent, timeout=5,
                     input=pack("<3I", 0, 0, len(key))+key, capture_output=True)
        assert result.returncode == 2 and not result.stdout


def vector_plans():
    from host import BOX, PUSH, STROKE, TABLE_BAR, TASK_PAINT, TASK_TICK, Node
    from paint import planned_items

    node = Node(-1, 0, "", (1.25, -2, 8, 6), 24, 0, 1, 0, "")
    header = Node(-1, 0, "", (1.25, -2, 8, 6), 25, 0, 1, 0, "")
    items = [
        (header, (0, PUSH, 0, 0, 0, 0, 0, 704, 0)),
        (node, (0, BOX, 1, 0, 128, 256, 128, 4, 1)),
        (node, (0, TASK_TICK, 0, 0, 0, 0, 0, 0, 0)),
        (node, (0, TASK_PAINT, 0, 0, 0, 1024, 768, 0xabcdef, 768*1024+512+140)),
        (node, (0, TABLE_BAR, 0, -64, 0, 512, 128, 0xfedcba, 0)),
        (node, (0, STROKE, 1, -64, 0, 256, 127, -256, 1)),
    ]
    palette = (0, 0x1199dd)
    expected = [
        (6, 0, 4.25, 1, 6.25, 1, 3, 0),
        (2, 0x1199ddff, .5, 1.5, 1.5, 1.5, .5, 1),
        None,
        (2, 0xabcdef8c, 3, 3, 5, 3, 2.75, .5),
        (0, 0, 0, 0, 0, 0, 0, 0),
        (4, 0x1199ddff, -.5, 0, 2, 127/128, -2, 1/128),
    ]
    for seq in (items, items*350, [items[1]]*1025, [items[2]]*1025):
        result = list(planned_items(iter(seq), palette))
        assert [(n, op) for n, op, plan in result] == seq
        assert [plan for n, op, plan in result] == [expected[items.index(item)] for item in seq]
    changed = list(planned_items(items, (0, 0x112233)))
    assert changed[1][2][1] == 0x112233ff
    assert changed[3][2] == expected[3]

    fields = [BOX, 0, 0, 1, 0, 128, 256, 128, 4, 1, palette[1]]
    good = pack("<4B6iI", *fields)
    invalid = [pack("<4sI", b"bad!", 1)+good, pack("<4sI", b"P3V1", 2)+good,
               pack("<4sI", b"P3V1", 1025)+good*1025]
    for i, value in ((0, 255), (3, 27), (6, -1), (7, -1), (8, -1), (9, 2), (10, 1<<24)):
        bad = pack("<4B6iI", *(fields[:i]+[value]+fields[i+1:]))
        invalid.append(pack("<4sI", b"P3V1", 2)+good+bad)
    for key in invalid:
        result = run([HERE / "build/artwork", "serve"], cwd=BANK.parent, timeout=5,
                     input=pack("<3I", 0, 0, len(key))+key, capture_output=True)
        assert result.returncode == 2 and not result.stdout


def text_plans():
    from dataclasses import replace
    from host import BOX, RGBA_TEXT, TEXT, Node
    from paint import planned_items, text_key

    base = Node(-1, 2, "", (1, 2, 18.125, 45), 0, -1, 0, 1, "word")
    label = (0, TEXT, 1, 0, 0, 2, 14336, 400, 22)
    box = (0, BOX, 1, 0, 128, 256, 128, 4, 1)
    header = replace(base, kind=28, table_tracking=-1.5/1024, inline_code_font=(.5, 550.5),
                     inline_code_line=24.5)
    ink = (0, RGBA_TEXT, 0, 2, 0x10203040, 18, 1024, 670, -22938)
    marker = replace(base, kind=19)
    margin = (0, TEXT, 1, 0, 0, 32+64*125, 14336, 400, 0)
    code = replace(base, face=5, wrap=4)
    items = [(base, label), (base, box), (header, ink), (marker, margin), (code, label)]
    palette = (0, 0x1199dd)
    results = [plan for _, _, plan in planned_items(items, palette)]
    a, b, c, d, e = results
    assert (a.width, a.flow, a.fractional, a.line) == (19*1024, 2, 1, 22528)
    assert b == (2, 0x1199ddff, .5, 1.5, 1.5, 1.5, .5, 1)
    assert (c.header, c.direction, c.align, c.tracking, c.code_size, c.code_weight) == (1, 2, 2, -2, 1024, 550)
    assert (c.line, c.code_line, c.extra) == (22938, 25088, 2150)
    assert (d.inset, d.width, d.height, d.flags) == (125/64, 16560, 22.40625, 32)
    assert (e.width, e.tab, e.flow) == (-1, 34406, 3)
    assert [p for _, _, p in planned_items(items*411, palette)] == results*411
    assert [p for _, _, p in planned_items([items[0]]*1025, palette)] == [a]*1025

    key = text_key(base, TEXT, 0, 2, 14336, 22)
    batch = pack("<4sI", b"P3V2", 1)
    bad = [batch+key[:32], batch+key+bytes(32), pack("<4sI", b"P3V1", 1)+key]
    for at, value in ((1, b"\0"), (3, b"\5"), (4, b"\3"), (5, b"\2"), (8, b"\6"),
                      (20, pack("<f", float("nan"))), (24, pack("<d", -1)),
                      (32, pack("<d", float("inf"))), (40, bytes(8)), (48, bytes(8))):
        bad.append(batch+key[:at]+value+key[at+len(value):])
    for data in bad:
        reply = run([HERE / "build/artwork", "serve"], cwd=BANK.parent, capture_output=True,
                    input=pack("<3I", 0, 0, len(data))+data, timeout=5)
        assert reply.returncode == 2 and not reply.stdout


def worker_replay():
    from hashlib import sha256
    pixels = worker.read(b"missing-light", 16, 16, 1024)
    assert sha256(pixels).hexdigest() == "05c46ab63d77aac5a59eadde93a8f3210e5d834007b676760c4e551d74ba2bde"
    scaled = worker.read(b"missing-dark", 32, 32, 4096)
    for y in range(32):
        for x in range(32):
            a, b = 4*(y*32+x), 4*((y//2)*16+x//2)
            assert scaled[a:a+4] == pixels[b:b+4]
    # Alternate drawings and colors on one process, including row padding,
    # the largest allowed image and a dynamic path absent from the bank.
    worker_errors()
    exe = HERE / "build/artwork"
    worker.close()
    for key, masks in stroke_bank().items():
        for side, alpha in masks.items():
            stride = (side+3)//4*4
            expected = b"".join(bytes(alpha[i:i+side])+bytes(stride-side)
                                for i in range(0, len(alpha), side))
            assert worker.read(key, side, 0, len(expected)) == expected
    first = worker.task
    for name in artwork().keys() - {"plain", "code", "mark"}:
        _, rasters = provider_data(name)
        for side, pixels in rasters.items():
            assert worker.read(name.encode(), side, side, len(pixels)) == pixels
    for name in ("plain", "code", "mark"):
        assert worker.read(name.encode(), 0, 146) == artwork()[name]
    key = pack("<I6f", 77, 0, 0, 0, 0, 2, 12) + pack("<I6f", 76, 0, 0, 0, 0, 22, 12)
    for name, w, h, side in (("muse-dark", 23, 15, 17), ("antigravity", 101, 89, 61),
                             ("codex-light", 640, 640, 640), ("pi-dark", 1, 1, 1)):
        vector, _ = provider_data(name)
        color = check_output([exe, "render"], input=pack("<II", w, h)+vector, timeout=10)
        assert worker.read(name.encode(), w, h, len(color)) == color
        alpha = check_output([exe, "stroke"], input=pack("<II", side, side)+key, timeout=10)
        stride = (side+3)//4*4
        expected = b"".join(alpha[i:i+side]+bytes(stride-side) for i in range(0, len(alpha), side))
        assert worker.read(key, side, 0, len(expected)) == expected
    assert worker.task is first and first.poll() is None
    first.kill()
    first.wait(timeout=5)
    assert worker.read(b"plain", 0, 146) == artwork()["plain"]
    assert worker.task is not first
    worker.close()
    print("artwork worker: both banks, packed and dynamic pixels, padding, damaged inputs and restart passed")


if __name__ == "__main__":
    picture_help_bounds()
    device_plans()
    task_masks()
    edge_masks()
    shadow_masks()
    shadow_geometry()
    card_plans()
    rounded_plans()
    vector_plans()
    text_plans()
    worker_replay()
    if sys.argv[1:] == ["--worker"]:
        sys.exit(0)
    bank_errors()
    packed_sizes()
    scaling()
    brands()
    print(f"desktop artwork: {providers()} Rune renders, 266 packed rasters, 3 brand images")
