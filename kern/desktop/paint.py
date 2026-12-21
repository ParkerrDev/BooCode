"""Draw the task's frame with Pango and Cairo, without a display connection."""
import atexit
from collections import namedtuple
from contextlib import ExitStack
from functools import lru_cache
from hashlib import sha256
from itertools import islice
import json
from math import ceil, floor, hypot, pi
import os
import socket
from struct import iter_unpack, pack, unpack_from
import subprocess
from threading import Lock

import cairo
import gi

from host import HERE, PUSH, POP, BOX, STROKE, BRAND, TEXT, CONTROL, PROVIDER, RGBA_FILL, BOTTOM_FILL, TASK_PAINT, TASK_EXIT, TASK_ENTER, TASK_TICK, BLOCK_EXIT, PICTURE, RGBA_TEXT
from host import TABLE_BODY, TABLE_SHADOW, TABLE_DRAW, BODY_CLIP, BODY_POP, TABLE_BAR, GROWTH_PUSH, GROWTH_POP
from ime import clauses, ranges

gi.require_foreign("cairo")
gi.require_version("Pango", "1.0")
gi.require_version("PangoCairo", "1.0")
from gi.repository import Pango, PangoCairo

BANK = HERE / "build/desktop.art"


def rgb(color):
    return tuple(((color >> shift) & 255) / 255 for shift in (16, 8, 0))


def surface(data, height):
    width = len(data) // (4 * height)
    return cairo.ImageSurface.create_for_data(data, cairo.FORMAT_ARGB32, width, height)


class Artwork:
    """One ordered pipe per host. Only cache completed Cairo surfaces."""

    def __init__(self):
        self.lock = Lock()
        self.task = None
        self.resources = ExitStack()

    def close(self):
        self.resources.close()
        self.task = None

    def start(self):
        self.close()
        parent, child = socket.socketpair()
        with child, ExitStack() as pending:
            self.pipe = pending.enter_context(parent)
            parent.settimeout(5)
            self.stream = pending.enter_context(parent.makefile("rb"))
            self.task = pending.enter_context(subprocess.Popen(
                [HERE / "build/artwork", "serve"], cwd=BANK.parent, stdin=child, stdout=child))
            pending.callback(self.task.kill)
            self.resources = pending.pop_all()

    def read(self, key, width, height, expected=None):
        with self.lock:
            if self.task is None or self.task.poll() is not None:
                self.start()
            try:
                self.pipe.sendall(pack("<III", width, height, len(key)) + key)
                header = self.stream.read(4)
                size = int.from_bytes(header, "little")
                if len(header) != 4 or not 0 < size <= 640 * 640 * 4:
                    raise ValueError("Invalid artwork header.")
                if expected is None:
                    if size > 409600 or size % 584:
                        raise ValueError("Invalid brand image.")
                elif isinstance(expected, range):
                    if size not in expected:
                        raise ValueError("Invalid artwork packet size.")
                elif size != expected:
                    raise ValueError("Invalid raster size.")
                data = bytearray(size)
                if self.stream.readinto(data) != size:
                    raise ValueError("Incomplete artwork.")
                return data
            except BaseException:
                self.close()
                raise


artwork = Artwork()
atexit.register(artwork.close)


@lru_cache(maxsize=128)
def provider_image(name, width, height):
    return surface(artwork.read(name.encode("ascii"), width, height, width * height * 4), height)


GROWTH, HORIZONTAL_EDGE, VERTICAL_EDGE, ICON, CONTROL_MASK, CHECK_MASK = range(6)


@lru_cache(maxsize=256)
def device_plan(mode, rect, scales, presented):
    key = pack("<4sI7d", b"P3G1", mode, *rect, *scales, presented)
    return unpack_from("<II4d", artwork.read(key, 0, 0, 40))


def device_geometry(ctx, mode, rect, presented=0):
    sx, sy = ctx.get_target().get_device_scale()
    matrix = ctx.get_matrix()
    scales = hypot(matrix.xx*sx, matrix.yx*sy), hypot(matrix.xy*sx, matrix.yy*sy)
    if mode == CHECK_MASK:
        x, y = ctx.user_to_device(*rect[:2])
        rect = x*sx, y*sy, *rect[2:]
    return device_plan(mode, tuple(rect), scales, presented)


def provider_mark(ctx, node, dark):
    x, y, w, h = node.rect
    name = node.text
    if name != "antigravity":
        name += "-dark" if dark else "-light"
    width, height, *_ = device_geometry(ctx, ICON, node.rect)
    image = provider_image(name, width, height)
    ctx.translate(x, y)
    ctx.scale(w / image.get_width(), h / image.get_height())
    ctx.set_source_surface(image)
    ctx.paint()


@lru_cache(maxsize=256)
def control_mask(drawing, side):
    stride = cairo.ImageSurface.format_stride_for_width(cairo.FORMAT_A8, side)
    data = artwork.read(drawing, side, 0, stride * side)
    return cairo.ImageSurface.create_for_data(data, cairo.FORMAT_A8, side, side, stride)


def control(ctx, node, color):
    ctx.set_source_rgb(*rgb(color))
    draw_mask(ctx, node.rect, node.drawing)


def draw_mask(ctx, rect, drawing):
    mode = CHECK_MASK if drawing == b"kit-check" else CONTROL_MASK
    side, _, x, y, ratio, exact = device_geometry(ctx, mode, rect)
    if mode == CHECK_MASK:
        drawing += pack("<f", exact)
        sx, sy = ctx.get_target().get_device_scale()
        x, y = ctx.device_to_user(x/sx, y/sy)
    ctx.translate(x, y)
    ctx.scale(ratio, ratio)
    ctx.mask_surface(control_mask(drawing, side))


@lru_cache(maxsize=3)
def brand(kind):
    name = {4: "plain", 5: "mark", 6: "code"}[kind]
    return surface(artwork.read(name.encode("ascii"), 0, 146), 146)


@lru_cache(maxsize=128)
def edge_row(count, span, left, right, width, offsets):
    stride = cairo.ImageSurface.format_stride_for_width(cairo.FORMAT_A8, count)
    key = pack("<If6I", count, span, left, right, width, offsets, 0, 0)
    data = artwork.read(key, 0, 0, stride)
    return cairo.ImageSurface.create_for_data(data, cairo.FORMAT_A8, count, 1, stride)


def growth_bounds(ctx, rect, presented):
    return device_geometry(ctx, GROWTH, rect, presented)[2:]


def edge_mask(ctx, rect, left, right, width, offsets, vertical=False):
    mode = VERTICAL_EDGE if vertical else HORIZONTAL_EDGE
    count, _, factor, offset, *_ = device_geometry(ctx, mode, rect)
    span = rect[3] if vertical else rect[2]
    pattern = cairo.SurfacePattern(edge_row(count, span, left, right, width, offsets))
    pattern.set_extend(cairo.EXTEND_PAD)
    if vertical:
        pattern.set_matrix(cairo.Matrix(xx=0, xy=factor, yx=1, yy=0, x0=offset))
    else:
        pattern.set_matrix(cairo.Matrix(xx=factor, x0=offset))
    return pattern


VECTOR_VERBS = frozenset((PUSH, BOX, STROKE, RGBA_FILL, BOTTOM_FILL, TASK_PAINT, TABLE_BAR))


TEXT_VERBS = frozenset((TEXT, RGBA_TEXT))
PLANNED_VERBS = VECTOR_VERBS | TEXT_VERBS
TextPlan = namedtuple("TextPlan", "field fractional flow direction align table header flags "
                     "width tab line tracking code_size code_weight code_line extra inset height")


def text_key(node, verb, alignment, flags, size, leading):
    return pack("<8BIIif5d", verb, node.role, node.kind, node.wrap, alignment,
                bool(node.shortcuts or node.links), bool(node.marked), node.face == 5,
                flags, size, leading, node.table_tracking, *node.rect[2:],
                *node.inline_code_font, node.inline_code_line)


def text_plan(data, offset):
    return TextPlan(*unpack_from("<8B8i2d", data, offset))


@lru_cache(maxsize=32)
def vector_plan(request):
    count = unpack_from("<I", request, 4)[0]
    data = artwork.read(request, 0, 0, 56*count)
    return bytes(data)


def vector_key(node, op, palette):
    if op[1] in TEXT_VERBS:
        return text_key(node, op[1], op[3], op[5], op[6], op[8])
    fields = op[3:]
    if op[1] == PUSH:
        fields = tuple(round(value*64) for value in node.rect) + op[7:]
    return pack("<4B6iI", op[1], node.role, node.kind, op[2], *fields, palette[op[2]])


def planned_items(items, palette):
    """Batch shape and text calculations without reordering any draws."""
    source = iter(items)
    while batch := tuple(islice(source, 1024)):
        records = [vector_key(node, op, palette)
                   for node, op in batch if op[1] in PLANNED_VERBS]
        if not records:
            for node, op in batch:
                yield node, op, None
            continue
        data = vector_plan(pack("<4sI", b"P3V2", len(records)) + b"".join(records))
        offset = 0
        for node, op in batch:
            plan = None
            if op[1] in TEXT_VERBS:
                plan = text_plan(data, offset)
            elif op[1] in VECTOR_VERBS:
                plan = unpack_from("<II6d", data, offset)
            if plan is not None:
                offset += 56
            yield node, op, plan


def draw_vector(ctx, plan):
    mode, rgba, a, b, c, d, e, f = plan
    if mode == 0:
        return
    ctx.set_source_rgba(*rgb(rgba >> 8), (rgba & 255)/255)
    if mode == 5:
        draw_mask(ctx, (a, b, c, d), b"kit-check")
        return
    if mode == 4:
        ctx.set_line_width(1.5)
        ctx.move_to(a, b)
        ctx.line_to(c, d)
        ctx.line_to(e, f)
        ctx.stroke()
        return
    vector_path(ctx, mode, a, b, c, d, e)
    if f:
        ctx.set_line_width(f)
        ctx.stroke()
    else:
        ctx.fill()


def vector_path(ctx, mode, a, b, c, d, e):
    if mode == 1:
        ctx.rectangle(a, b, c, d)
    elif mode in (2, 6):
        ctx.new_sub_path()
        ctx.arc(c, b, e, -pi/2, 0)
        ctx.arc(c, d, e, 0, pi/2)
        ctx.arc(a, d, e, pi/2, pi)
        ctx.arc(a, b, e, pi, 3*pi/2)
        ctx.close_path()
        if mode == 6:
            ctx.rectangle(a-e, (b+d)/2, c-a+2*e, (d-b)/2+e)
    elif mode == 3:
        ctx.move_to(a, b)
        ctx.line_to(c, b)
        ctx.arc(c-e, d, e, 0, pi/2)
        ctx.arc(a+e, d, e, pi/2, pi)
        ctx.close_path()
    else:
        raise ValueError("Unknown vector operation.")


@lru_cache(maxsize=512)
def rounded_plan(request):
    return unpack_from("<II6d", artwork.read(request, 0, 0, 56))


def rounded_path(ctx, mode, rect, radius, extra, *, pen_first=False):
    request = pack("<4sI9d", b"P3R1", mode, *rect, radius, *extra)
    shape, _, a, b, c, d, r, width = rounded_plan(request)
    # Keep Cairo stroke order stable for paths beyond its fixed-point range.
    if pen_first:
        ctx.set_line_width(width)
    if shape:
        vector_path(ctx, shape, a, b, c, d, r)
    if width and not pen_first:
        ctx.set_line_width(width)


def outline_path(ctx, rect, radius, width):
    rounded_path(ctx, 2, rect, radius, (width, 0, 0, 0))


def box_path(ctx, rect, radius):
    if radius:
        rounded_path(ctx, 0, rect, radius, (0, 0, 0, 0))
    else:
        ctx.rectangle(*rect)


def box(ctx, rect, color, radius=0, outline=False):
    ctx.set_source_rgb(*rgb(color))
    box_path(ctx, rect, radius)
    if outline:
        ctx.set_line_width(1)
        ctx.stroke()
    else:
        ctx.fill()


def body_path(ctx, rect, radius):
    rounded_path(ctx, 1, rect, radius, ctx.clip_extents())


def shadow_tiles(rect, clip, radius, sigma, scale, inset):
    request = pack("<11dI", *rect, *clip, radius, sigma, scale, int(inset))
    total = None
    for index in range(65536):
        data = artwork.read(request + pack("<I", index), 0, 0, range(4, 28 + 2048*128 + 1, 4))
        if index == 0 and data == bytes(4):
            return
        if len(data) < 28:
            raise ValueError("Short shadow tile.")
        count, x, y, width, height = unpack_from("<IqqII", data)
        if total is None:
            total = count
        stride = (width+3)//4*4
        if (count != total or not index < count <= 65536 or not 1 <= width <= 2048
                or not 1 <= height <= 128 or len(data) != 28 + stride*height):
            raise ValueError("Invalid shadow tile.")
        mask = cairo.ImageSurface.create_for_data(memoryview(data)[28:], cairo.FORMAT_A8, width, height, stride)
        yield x, y, mask
        if index+1 == count:
            return


def blurred_body(ctx, rect, radius, sigma, scale, inset):
    tiles = shadow_tiles(rect, ctx.clip_extents(), radius, sigma, scale, inset)
    ctx.scale(1/scale, 1/scale)
    for x, y, mask in tiles:
        ctx.mask_surface(mask, x, y)


@lru_cache(maxsize=128)
def card_plan(body, shadows, left, width, scale):
    request = pack("<4s3d6i", b"P3C1", left, width, scale, *body)
    request += b"".join(pack("<6i", *layer) for layer in shadows)
    data = artwork.read(request, 0, 0, range(40, 40 + 56*(len(shadows)+2), 56))
    bounds = unpack_from("<5d", data)
    layers = tuple(iter_unpack("<II6d", memoryview(data)[40:]))
    return bounds, layers


def clip_outside(ctx, rect, radius):
    left, top, right, bottom = ctx.clip_extents()
    ctx.rectangle(left, top, right-left, bottom-top)
    body_path(ctx, rect, radius)
    ctx.set_fill_rule(cairo.FILL_RULE_EVEN_ODD)
    ctx.clip()
    ctx.set_fill_rule(cairo.FILL_RULE_WINDING)


def table_body(ctx, body, shadows, owner):
    sx, sy = ctx.get_target().get_device_scale()
    matrix = ctx.get_matrix()
    scale = hypot(matrix.xx*sx, matrix.yx*sy)
    bounds, layers = card_plan(body, tuple(shadows), owner[0], owner[2], scale)
    rect, radius = bounds[:4], bounds[4]
    for mode, rgba, x, y, w, h, r, sigma in layers:
        ctx.save()
        try:
            cast = x, y, w, h
            inset = bool(mode & 8)
            if mode & 16:
                clip_outside(ctx, rect, radius)
            if inset:
                body_path(ctx, rect, radius)
                ctx.clip()
            ctx.set_source_rgba(*rgb(rgba >> 8), (rgba & 255)/255)
            action = mode & 7
            if action == 4:
                ctx.paint()
            elif action == 2:
                blurred_body(ctx, cast, r, sigma, scale, inset)
            elif action in (1, 3):
                body_path(ctx, cast, r)
                if inset or action == 3:
                    ctx.set_fill_rule(cairo.FILL_RULE_EVEN_ODD)
                    if inset:
                        left, top, right, bottom = ctx.clip_extents()
                        ctx.rectangle(left, top, right-left, bottom-top)
                    else:
                        body_path(ctx, rect, radius)
                ctx.fill()
            else:
                raise ValueError("Invalid card operation.")
        finally:
            ctx.restore()
    return rect


@lru_cache(maxsize=1)
def field_bank():
    # Rune measures with these exact static faces, even on machines where
    # "Inter" resolves to another family. Keep the font map process-local.
    fonts = PangoCairo.FontMap.new()
    if not hasattr(fonts, "add_font_file"):
        return PangoCairo.FontMap.get_default(), ()
    digests = []
    with (HERE / "build/desktop.faces").open("rb") as bank, ExitStack() as pending:
        count = int.from_bytes(bank.read(4), "little")
        if count not in (4, 5):
            raise ValueError("Invalid desktop font count.")
        for _ in range(count):
            length = int.from_bytes(bank.read(4), "little")
            data = bank.read(length) if 0 < length <= 4 * 1024 * 1024 else b""
            if not data or len(data) != length:
                raise ValueError("Invalid desktop font size.")
            digests.append(sha256(data).hexdigest())
            stream = pending.enter_context(os.fdopen(os.memfd_create("p3-face"), "wb"))
            stream.write(data)
            stream.flush()
            fonts.add_font_file(f"/proc/self/fd/{stream.fileno()}")
        if bank.read(1):
            raise ValueError("Invalid desktop font data.")
        # Pango can reopen the file for a different weight or size.
        atexit.register(pending.pop_all().close)
    return fonts, tuple(digests)


def field_fonts():
    return field_bank()[0]


def field_layout(ctx):
    line = PangoCairo.create_layout(ctx)
    line.get_context().set_font_map(field_fonts())
    line.get_context().set_round_glyph_positions(False)
    return line


@lru_cache(maxsize=1)
def mixed_fonts():
    fonts, digests = field_bank()
    if len(digests) != 5:
        return None
    context = fonts.create_context()
    faces = []
    for name, index in (("Noto Sans Arabic", 4), ("Inter", 0)):
        desc = Pango.FontDescription.from_string(name+" 14px")
        font = fonts.load_font(context, desc)
        if not font or font.describe().get_family() != name or not hasattr(font, "get_scaled_font"):
            return None
        # Glyph numbers are specific to the actual file selected by the font map.
        if not hasattr(font, "serialize"):
            return None
        description = json.loads(font.serialize().get_data())
        if description.get("checksum") != digests[index]:
            return None
        faces.append(font.get_scaled_font())
    return tuple(faces)


def paint_mixed(ctx, field, x, y, faces, color):
    # Rune has already shaped the whole field. Preserve its visual order
    # and the mark offsets within each cluster, even across font changes.
    y += field.origin
    for _, left, top, right, bottom in field.boxes:
        box(ctx, (x+left, y+top, right-left, bottom-top), 0x2F5AA4)
    ctx.set_source_rgb(*rgb(color))
    start = 0
    while start < len(field.glyphs):
        face = field.glyphs[start][0]
        end = start+1
        while end < len(field.glyphs) and field.glyphs[end][0] == face:
            end += 1
        ctx.set_scaled_font(faces[face])
        ctx.show_glyphs([(glyph, x+dx, y+dy) for _, glyph, dx, dy in field.glyphs[start:end]])
        start = end


def paint_field(ctx, node, window, font, painter, color, accent, editor, underline):
    data = node.text.encode()
    field = window.geometry(None, len(data)) if editor < 0 else window.mixed_pane(editor, None)
    if field is None or field.underlines is None:
        return False
    x, y, _, _ = node.rect
    if not field.lines:
        faces = mixed_fonts()
        if not faces:
            return False
        paint_mixed(ctx, field, x, y, faces, color)
    painter.native[node.key] = field
    # Rasterize the visible byte spans on Rune's baselines. Pango must
    # not rewrap them or round the advance of every glyph independently.
    line = field_layout(ctx)
    line.set_font_description(font)
    for row in field.lines:
        dx, dy, width, height = row.selection
        if width and height:
            box(ctx, (x + dx, y + dy, width, height), 0x2F5AA4)
        text = data[row.start:row.end].decode().rstrip("\r\n\v\f\x85\u2028\u2029")
        if text:
            line.set_text(text, -1)
            ctx.move_to(x, y + row.baseline - line.get_baseline() / Pango.SCALE)
            ctx.set_source_rgb(*rgb(color))
            PangoCairo.show_layout(ctx, line)
    if underline:
        for dx, dy, width, height in field.underlines:
            box(ctx, (x + dx, y + dy, width, height), accent)
    dx, dy, width, height = field.caret
    if width and height:
        painter.ime_cursor = (x + dx, y + dy, width, height)
        if window.anchor == window.focus:
            box(ctx, painter.ime_cursor, accent)
    return True


def code_baseline(layout, size, weight, extra):
    # Pango centers leading separately for each font. Keep the smaller
    # line box inside the larger one without adding a second line gap.
    ctx = layout.get_context()
    base = ctx.get_metrics(layout.get_font_description(), None)
    desc = Pango.FontDescription.from_string(f"Liberation Mono weight={weight}")
    desc.set_absolute_size(size)
    mono = ctx.get_metrics(desc, None)
    delta = base.get_ascent()-base.get_descent()-mono.get_ascent()+mono.get_descent()
    return (delta-min(extra, max(-extra, delta))) // 2


def style_ranges(attrs, spans, surface, accent, code_size, syntax=(), code_weight=400,
                 code_line=0, rise=0, inline_inks=(None, None), strong_style=(670, None)):
    def channels(color):
        return tuple(round(c * 65535) for c in rgb(color))

    def color_range(start, end, packed, fallback, color, alpha):
        attr = color(*channels(fallback if packed is None else packed >> 8))
        attr.start_index, attr.end_index = start, end
        if packed is None:
            attrs.insert(attr)
            return
        # Pango treats zero alpha as unspecified. Use the smallest
        # value that rounds to byte zero.
        attrs.change(attr)
        opacity = alpha(max(1, (packed & 255) * 257))
        opacity.start_index, opacity.end_index = start, end
        attrs.change(opacity)

    def weighted(value):
        # AttrInt permits intermediate weights outside the named enum.
        attr = Pango.attr_weight_new(Pango.Weight.NORMAL)
        attr.as_int().value = value
        return attr

    for start, end, face in spans:
        styles = []
        if face >= 64:
            styles.append(Pango.attr_foreground_new(*channels(syntax[face-64])))
            face = 0
        if face >= 32:
            styles.append(Pango.attr_strikethrough_new(True))
            face -= 32
        if face >= 16:
            styles.append(Pango.attr_style_new(Pango.Style.ITALIC))
            face -= 16
        if face == 7:
            styles.append(weighted(ceil(strong_style[0])))
            if strong_style[1] is not None:
                color_range(start, end, strong_style[1], accent, Pango.attr_foreground_new,
                            Pango.attr_foreground_alpha_new)
        if face in (8, 15):
            color_range(start, end, inline_inks[1], surface, Pango.attr_background_new,
                        Pango.attr_background_alpha_new)
        if face in (8, 10):
            styles.extend((Pango.attr_family_new("Liberation Mono"),
                           Pango.attr_size_new_absolute(code_size), weighted(code_weight)))
            if rise:
                styles.append(Pango.attr_rise_new(rise))
            if code_line:
                height = Pango.attr_line_height_new_absolute(code_line)
                height.start_index, height.end_index = start, end
                attrs.change(height)
            if face == 8:
                color_range(start, end, inline_inks[0], accent, Pango.attr_foreground_new,
                            Pango.attr_foreground_alpha_new)
        for attr in styles:
            attr.start_index, attr.end_index = start, end
            attrs.insert(attr)


def code_padding(attrs, layout, spans, text, inset):
    # Shape only the two narrow spaces. A zero-width break or isolate
    # can share the same range and must never acquire an advance.
    raw = None
    for a, b, face in spans:
        if face not in (15, 47):
            continue
        if raw is None:
            raw = text.encode()
            font = layout.get_context().get_metrics(layout.get_font_description(), None)
            box = Pango.Rectangle()
            box.y = -font.get_ascent()
            box.height = font.get_ascent() + font.get_descent()
            box.width = round(inset * Pango.SCALE / 2)
        for start in range(a, b, 3):
            if raw[start:start+3] == b"\xe2\x80\xaf":
                attr = Pango.attr_shape_new(Pango.Rectangle(), box)
                attr.start_index, attr.end_index = start, start+3
                attrs.insert(attr)


def shortcut_shapes(attrs, spans, shortcuts, metrics, layout):
    side = metrics[0]
    font = layout.get_context().get_metrics(layout.get_font_description(), None)
    baseline = (side*Pango.SCALE + font.get_ascent() - font.get_descent()) // 2
    # Keep UTF-8 indices stable. The first narrow space holds the advance
    # and the remaining authored bytes occupy no horizontal space.
    hits = []
    ranges = ((a, b, face) for a, b, face in spans if face in (9, 25, 41, 57))
    for (a, b, face), (width, strokes) in zip(ranges, shortcuts, strict=True):
        if b-a < 13:
            raise ValueError("short keycap span")
        for start, end, advance in ((a, a+3, width), (a+3, b, 0)):
            logical = Pango.Rectangle()
            logical.width = int(advance * Pango.SCALE)
            logical.height = side * Pango.SCALE
            logical.y = -baseline
            attr = Pango.attr_shape_new(Pango.Rectangle(), logical)
            attr.start_index, attr.end_index = start, end
            attrs.insert(attr)
        keep = Pango.attr_allow_breaks_new(False)
        keep.start_index, keep.end_index = a, b
        attrs.insert(keep)
        hits.append((a, face >= 32, strokes))
    return hits


def keycap_border(ctx, rect, radius, color, opacity):
    # Rune uses a half-point inset shadow. Center the stroke a quarter
    # point inside the fill so it never expands the cap or its hit area.
    ctx.save()
    ctx.set_source_rgba(*rgb(color), opacity/255)
    rounded_path(ctx, 2, rect, radius, (.5, 0, 0, 0), pen_first=True)
    ctx.stroke()
    ctx.restore()


def draw_shortcuts(ctx, layout, hits, x, top, surface, ink, opacity, metrics, leading,
                   inline_inks=(None, None), border=None):
    def rgba(packed, fallback):
        if packed is None:
            return (*rgb(fallback), opacity/255)
        return (*rgb(packed >> 8), (packed & 255)*opacity/65025)

    foreground = rgba(inline_inks[0], ink)
    background = rgba(inline_inks[1], surface)
    side, _, _, radius, size, tracking = metrics
    label = field_layout(ctx)
    font = text_font(0, int(size*Pango.SCALE), 500)
    font.set_variations("wght=530")
    label.set_font_description(font)
    attrs = Pango.AttrList()
    attrs.insert(Pango.attr_letter_spacing_new(tracking))
    attrs.insert(Pango.attr_font_features_new("tnum=1,lnum=1"))
    label.set_attributes(attrs)
    # Snap the line origin and the cap inset independently, including
    # fractional body leading. Pango centers each logical shape in its line.
    step = -leading / Pango.SCALE if leading < 0 else leading
    inset = (step-side)/2
    for start, strike, strokes in hits:
        pos = layout.index_to_pos(start)
        left = x + pos.x/Pango.SCALE
        y = top + round(pos.y/Pango.SCALE-inset) + floor(inset)
        for stroke in strokes:
            for cap, dx, width in stroke:
                ctx.set_source_rgba(*background)
                # Snap each edge independently. A half-point origin can
                # shorten a fractional cap by a pixel at unit scale.
                x0, y0 = ctx.user_to_device(left+dx, y)
                x1, y1 = ctx.user_to_device(left+dx+width, y+side)
                x0, y0 = ctx.device_to_user(floor(x0+.5), floor(y0+.5))
                x1, y1 = ctx.device_to_user(floor(x1+.5), floor(y1+.5))
                rect = (x0, y0, x1-x0, y1-y0)
                box_path(ctx, rect, radius)
                ctx.fill()
                if border is not None:
                    keycap_border(ctx, rect, radius, border, opacity)
                label.set_text(cap, -1)
                bounds, logical = label.get_extents()
                rect = bounds if len(cap) == 1 else logical
                cx = left+dx+width/2 - (rect.x+rect.width/2)/Pango.SCALE
                cy = y+side/2 - (rect.y+rect.height/2)/Pango.SCALE
                ctx.set_source_rgba(*foreground)
                ctx.move_to(cx, cy)
                PangoCairo.show_layout(ctx, label)
                if strike:
                    ctx.rectangle(left+dx+3, y+(side-1)/2, width-6, 1)
                    ctx.fill()


def text_font(flags, size, weight):
    # Table headers can inherit intermediate strong weights such as 670.
    font = Pango.FontDescription.from_string(f"weight={weight}")
    font.set_family("Liberation Mono" if flags & 1 else "Inter")
    font.set_absolute_size(size)
    return font


def run(ctx, n, window, ink, accent, painter, alignment, editor, flags, size, weight, leading, opacity=255, *, departing=False, header_ink=False, plan=None):
    x, y, w, h = n.rect
    ctx.rectangle(x, y, w, h)
    ctx.clip()
    if plan is None:
        key = text_key(n, RGBA_TEXT if header_ink else TEXT, alignment, flags, size, leading)
        plan = text_plan(vector_plan(pack("<4sI", b"P3V2", 1) + key), 0)
    x += plan.inset
    h = plan.height
    flags = plan.flags
    header_ink = plan.header
    font = text_font(flags, size, weight)
    underline = flags & 8
    layout = field_layout(ctx) if plan.field else PangoCairo.create_layout(ctx)
    layout.set_font_description(font)
    layout.set_width(plan.width)
    if plan.fractional and not plan.field:
        layout.get_context().set_round_glyph_positions(False)
    if plan.flow == 0:
        layout.set_ellipsize(Pango.EllipsizeMode.END)
    elif plan.flow in (1, 2):
        layout.set_wrap(Pango.WrapMode.WORD if plan.flow == 1 else Pango.WrapMode.WORD_CHAR)
    if plan.direction:
        layout.set_auto_dir(False)
        layout.get_context().set_base_dir(Pango.Direction.RTL if plan.direction == 2 else Pango.Direction.LTR)
    if plan.align:
        layout.set_alignment(Pango.Alignment.CENTER if plan.align == 1 else Pango.Alignment.RIGHT)
    text, spans, links = n.marked or (n.text, n.spans, n.links)
    if plan.tab and "\t" in text:
        tabs = Pango.TabArray.new(1, False)
        tabs.set_tab(0, Pango.TabAlign.LEFT, plan.tab)
        layout.set_tabs(tabs)
    layout.set_text(text, -1)
    editing = editor < 0
    hits = ()
    inline_inks = n.inline_inks
    # A header's text alpha belongs to its base ink. Keep backgrounds,
    # links and explicitly colored runs independent, even at alpha zero.
    if header_ink:
        if inline_inks[0] is None:
            inline_inks = (ink << 8 | opacity, inline_inks[1])
        header_alpha = max(1, opacity * 257)
        opacity = 255
    if leading or n.spans or links or flags & 32:
        attrs = Pango.AttrList()
        if n.table_tracking:
            attrs.insert(Pango.attr_letter_spacing_new(plan.tracking))
            for start, end, style in spans:
                if style % 16 in (9, 15):
                    gap = Pango.attr_letter_spacing_new(0)
                    gap.start_index, gap.end_index = start, end
                    attrs.change(gap)
        if header_ink:
            attrs.insert(Pango.attr_foreground_alpha_new(header_alpha))
        if flags & 32:
            attrs.insert(Pango.attr_font_features_new("tnum=1"))
        if leading:
            attrs.insert(Pango.attr_line_height_new_absolute(plan.line))
        if n.spans:
            rise = code_baseline(layout, plan.code_size, plan.code_weight, plan.extra) if n.inline_code_line else 0
            style_ranges(attrs, spans, painter.palette[2], accent, plan.code_size,
                         painter.palette[10:], plan.code_weight, plan.code_line, rise, inline_inks, n.strong_style)
            code_padding(attrs, layout, spans, text, n.inline_code_pad)
            if n.shortcuts:
                hits = shortcut_shapes(attrs, spans, n.shortcuts, n.shortcut_style, layout)
        span_iter = iter(spans)
        span = next(span_iter, None)
        for i, (start, end, _, _) in enumerate(links):
            active = ((painter.hover_node is n and painter.hover_index == i)
                      or (not departing and window.link_focus == (n.ordinal, i)))
            # Both ranges are ordered. A URL detected inside code keeps
            # the chip's ink until hover or keyboard focus.
            while span and span[1] <= start:
                span = next(span_iter, None)
            in_code = (span and span[0] <= start and end <= span[1]
                       and span[2] < 64 and span[2] % 16 == 8)
            if in_code and not active:
                continue
            # Pango underline ink is opaque. Mix the resting 40% accent
            # against the page background, then use full ink on hover.
            line_ink = rgb(accent) if active else tuple(
                .4*c + .6*b for c, b in zip(rgb(accent), rgb(painter.palette[0])))
            for attr in (Pango.attr_foreground_new(*(round(c*65535) for c in rgb(accent))),
                         Pango.attr_underline_color_new(*(round(c*65535) for c in line_ink)),
                         Pango.attr_underline_new(Pango.Underline.SINGLE)):
                attr.start_index, attr.end_index = start, end
                attrs.change(attr)
            if header_ink or (in_code and inline_inks[0] is not None) or n.strong_style[1] is not None:
                alpha = Pango.attr_foreground_alpha_new(65535)
                alpha.start_index, alpha.end_index = start, end
                attrs.change(alpha)
        layout.set_attributes(attrs)
    if editor and paint_field(ctx, n, window, font, painter, ink, accent, editor, underline):
        painter.prompts.append((n, ctx.clip_extents(), layout, y + painter.native[n.key].origin))
        return
    if editing and underline:
        origin = ranges(window)[0][0]
        for start, end, target in clauses(window):
            style = Pango.Underline.DOUBLE if target else Pango.Underline.SINGLE
            attr = Pango.attr_underline_new(style)
            attr.start_index, attr.end_index = origin + start, origin + end
            attrs.change(attr)
        layout.set_attributes(attrs)
    if editing and window.anchor != window.focus:
        selection = Pango.attr_background_new(12000, 23000, 42000)
        selection.start_index, selection.end_index = sorted((window.anchor, window.focus))
        attrs.insert(selection)
        layout.set_attributes(attrs)
    height = layout.get_pixel_size()[1]
    cursor = None
    if n.role == 5:
        clip = ctx.clip_extents()
        caret = layout.get_cursor_pos(window.focus)[0] if editing else None
        top, cursor = window.fallback_field(n, height, caret, clip)
        painter.prompts.append((n, clip, layout, top))
    else:
        top = y + max(0, (h - height) / 2)
    if n.links and not departing:
        painter.links.append((n, ctx.clip_extents(), layout, top))
    ctx.move_to(x, top)
    ctx.set_source_rgba(*rgb(ink), opacity / 255)
    PangoCairo.show_layout(ctx, layout)
    if hits:
        draw_shortcuts(ctx, layout, hits, x, top, painter.palette[2], ink, opacity,
                       n.shortcut_style, leading, inline_inks,
                       painter.palette[3] if n.shortcut_border else None)
    if editing and cursor:
        painter.ime_cursor = cursor
        box(ctx, cursor, accent)


def space_metrics(layout, rect, tracking):
    if rect.width:
        return 0, 0
    space = layout.copy()
    space.set_width(-1)
    space.set_text(" ", -1)
    return space.get_size()[0], round(tracking * Pango.SCALE)


def link_line_box(window, node, layout, top, hit, index):
    """Measure the glyphs requested by the desktop for this link and line."""
    line_no, _ = layout.index_to_line_x(index, False)
    line = layout.get_line_readonly(line_no)
    endpoints, space = window.link_runs(node, hit, index, line)
    lines = layout.get_iter()
    for _ in range(line_no):
        lines.next_line()
    extra = (0, 0, 0)
    if space >= 0:
        rect = layout.index_to_pos(space)
        extra = rect.x, *space_metrics(layout, rect, node.table_tracking)
    data = bytearray(pack("<5i", *lines.get_line_yrange(), *extra))
    for at in endpoints:
        rect = layout.index_to_pos(at)
        data.extend(pack("<ii", rect.x, rect.width))
    x, y, width, height = unpack_from("<4d", window.link_metrics(2, None, data, 32))
    return node.rect[0]+x, top+y, width, int(height)


@lru_cache(maxsize=64)
def picture_help_plan(rect, viewport, measured, scales):
    x, y, w, h = rect
    vx, vy, vw, vh = viewport
    coords = (round(v*64) for v in (x-vx, y-vy, w, h, vw, vh))
    key = pack("<4s8i2f", b"P3H1", *coords, *measured, *scales)
    left, top, width, height, px, py, pw, ph = unpack_from("<8f", artwork.read(key, 0, 0, 32))
    sx, sy = scales
    return ((vx+left, vy+top, width, height), (vx+px/sx, vy+py/sy, pw/sx, ph/sy))


def picture_help(ctx, node, viewport, dark):
    layout = field_layout(ctx)
    layout.set_font_description(Pango.FontDescription.from_string("Inter 12px"))
    layout.set_text(node.picture_title, -1)
    attrs = Pango.AttrList()
    attrs.insert(Pango.attr_line_height_new_absolute(16 * Pango.SCALE))
    layout.set_attributes(attrs)
    layout.set_width(300 * Pango.SCALE)
    layout.set_wrap(Pango.WrapMode.WORD_CHAR)
    layout.set_alignment(Pango.Alignment.LEFT)
    bounds, rect = picture_help_plan(tuple(node.rect), tuple(viewport), tuple(layout.get_pixel_size()),
                                     tuple(ctx.get_target().get_device_scale()))
    ctx.save()
    box(ctx, rect, 0x2b2b2b if dark else 0xfafafa, 5)
    box_path(ctx, rect, 5)
    ctx.set_source_rgba(*((1, 1, 1, .14) if dark else (0, 0, 0, .16)))
    ctx.set_line_width(1)
    ctx.stroke()
    ink = .93 if dark else .11
    ctx.set_source_rgb(ink, ink, ink)
    ctx.move_to(rect[0] + 7, rect[1] + 4)
    PangoCairo.show_layout(ctx, layout)
    ctx.restore()
    return bounds


class Painter:
    def __init__(self, scene):
        self.prompts = []
        self.links = []
        self.link_tree = None
        self.hover_node = None
        self.hover_index = -1
        self.ime_cursor = None
        self.native = {}

    def link_position(self, window, x, y):
        if self.link_tree is not window.tree:
            return None
        for node, clip, layout, top in reversed(self.links):
            left, upper, right, lower = clip
            if left <= x < right and upper <= y < lower:
                px, py = round((x-node.rect[0])*Pango.SCALE), round((y-top)*Pango.SCALE)
                inside, index, _ = layout.xy_to_index(px, py)
                if inside:
                    return node, index, layout, top
                rect = layout.index_to_pos(index)
                if not rect.width:
                    data = pack("<I7i", index, px, py, layout.get_size()[1], rect.x, rect.width,
                                *space_metrics(layout, rect, node.table_tracking))
                    if unpack_from("<I", window.link_metrics(0, node, data, 4))[0]:
                        return node, index, layout, top
        return None

    def link_at(self, window, x, y):
        position = self.link_position(window, x, y)
        if position:
            node, index, _, _ = position
            hit = window.text_hit(node, index, marked=bool(node.marked))
            if 0 <= hit < len(node.links):
                return node.links[hit][2:]
        return None

    def link_motion(self, window, point, callback=None):
        """Use the same clipped, painted byte offsets for clicks and hover."""
        position = self.link_position(window, *point) if point is not None else None
        if position:
            node, index, layout, top = position
            hit, events = window.link_motion(node, index)
        else:
            hit, events = window.link_motion()
        self.hover_node = node if hit >= 0 else None
        self.hover_index = hit
        if callback and events & 1:
            callback(None, None)
        if callback and events & 2:
            callback(node.links[hit][2], link_line_box(window, node, layout, top, hit, index))
        return hit >= 0

    def route(self, window, mode, x, y, flags):
        # A redraw can lag a frame. Only pass metrics for unchanged nodes.
        fields = []
        painted = []
        for prompt in self.prompts:
            node, clip, layout, _ = prompt
            index = window.prompt_indices.get(node)
            if index is None:
                continue
            field = self.native.get(node.key)
            height = field.height if field else layout.get_pixel_size()[1]
            fields.append((index, 0, height, field is not None, clip))
            painted.append(prompt)
        code, arg, slot, extra = window.pointer_route(mode, x, y, fields, flags, managed=True)
        return code, arg, painted[slot - 1] if slot else None, extra

    def scroll_event(self, window, x, y, delta, page=0):
        code, arg, _, _ = self.route(window, 5 if delta > 0 else 4, x, y, page * 2)
        return code, arg

    def wheel(self, window, x, y, delta):
        return self.scroll_event(window, x, y, delta)[0] == 87

    def press(self, window, x, y, extend=False, count=1, page=0):
        code, arg, prompt, extra = self.route(window, min(count, 3), x, y, page * 2 + int(extend))
        if code in (38, 39):
            return (code, arg, round(x * 64), round(y * 64)), extra
        if code in (19, 20):
            node, _, layout, origin = prompt
            _, arg, trailing = layout.xy_to_index(round((x - node.rect[0]) * Pango.SCALE),
                                                  round((y - origin) * Pango.SCALE))
            if trailing:
                current = window.tree[window.prompt_indices[node]]
                arg = window.text_hit(current, arg, trailing)
                if arg < 0:
                    return (0, 0, 0, 0), 0
        return (code, arg, max(0, int(x)), max(0, int(y))), extra

    def pointer_event(self, window, x, y, extend=False):
        return self.press(window, x, y, extend)[0]

    def draw(self, ctx, window):
        self.ime_cursor = None
        self.prompts.clear()
        self.links.clear()
        self.link_tree = window.tree
        self.native.clear()
        self.palette = window.palette
        ctx.set_source_rgb(*rgb(self.palette[0]))
        ctx.paint()
        self.paint_items(ctx, window, ((window.tree[op[0]], op) for op in window.commands))

        if window.picture_help is not None:
            picture_help(ctx, window.picture_help, window.tree[0].rect, sum(rgb(self.palette[0])) < 1.5)

    def paint_items(self, ctx, window, items, *, departing=False):
        fades = []
        growth = []
        shadows = []
        body = card_rect = None
        for n, op, plan in planned_items(items, self.palette):
            if op[1] in VECTOR_VERBS and op[1] != PUSH:
                ctx.save()
                try:
                    draw_vector(ctx, plan)
                finally:
                    ctx.restore()
                continue
            index, verb, ink, a, b, c, d, e, f = op
            if verb == GROWTH_PUSH:
                rect = growth_bounds(ctx, n.rect, a/64)
                ctx.save()
                ctx.rectangle(*rect)
                ctx.clip()
                if b:
                    ctx.push_group()
                growth.append((rect, b))
                continue
            if verb == GROWTH_POP:
                rect, ramp = growth.pop()
                if ramp:
                    ctx.pop_group_to_source()
                    ctx.mask(edge_mask(ctx, rect, 0, ramp, 1, 16384, vertical=True))
                ctx.restore()
                continue
            if verb == TABLE_BODY:
                body = a, b, c, d, e, f
                shadows.clear()
                continue
            if verb == TABLE_SHADOW:
                shadows.append((a, b, c, d, e, f))
                continue
            if verb == TABLE_DRAW:
                card_rect = table_body(ctx, body, shadows, n.rect)
                continue
            if verb == BODY_CLIP:
                ctx.save()
                body_path(ctx, card_rect or (a/128, b/128, c/128, d/128), e/128)
                card_rect = None
                ctx.clip()
                continue
            if verb == BODY_POP:
                ctx.restore()
                continue
            if verb == BLOCK_EXIT:
                ctx.push_group()
                self.paint_items(ctx, window, window.departures[b], departing=True)
                ctx.pop_group_to_source()
                ctx.paint_with_alpha(a / 65535)
                continue
            if verb == TASK_TICK:
                continue
            if verb == TASK_ENTER:
                if b:
                    enter_alpha = a / 65535
                    ctx.push_group()
                else:
                    ctx.pop_group_to_source()
                    ctx.paint_with_alpha(enter_alpha)
                continue
            if verb == TASK_EXIT:
                if a:
                    exit_alpha = a / 65535
                    ctx.push_group()
                else:
                    ctx.pop_group_to_source()
                    ctx.paint_with_alpha(exit_alpha)
                continue
            if verb == PUSH:
                ctx.save()
                vector_path(ctx, plan[0], *plan[2:7])
                ctx.clip()
                if c:
                    ctx.push_group()
                    fades.append((index, a, b, c, d))
                continue
            if verb == POP:
                if fades and fades[-1][0] == index:
                    _, left, right, width, offsets = fades.pop()
                    ctx.pop_group_to_source()
                    ctx.mask(edge_mask(ctx, n.rect, left, right, width, offsets, vertical=n.kind == 41))
                ctx.restore()
                continue
            color = self.palette[ink]
            ctx.save()
            if verb == PICTURE:
                if f:
                    ctx.set_source_rgba(*rgb(f), .5)
                    outline_path(ctx, (b, c, d, e), 7, 3)
                    ctx.stroke()
                _, width, height, pixels = n.picture
                x, y, w, h = n.rect
                box_path(ctx, n.rect, a)
                ctx.clip()
                ctx.translate(x, y)
                ctx.scale(w / width, h / height)
                ctx.set_source_surface(surface(pixels, height))
                ctx.get_source().set_extend(cairo.EXTEND_PAD)
                ctx.paint()
            elif verb == BRAND:
                image = brand(a)
                x, y, w, h = n.rect
                ctx.translate(x, y)
                ctx.scale(w / image.get_width(), h / image.get_height())
                ctx.set_source_surface(image)
                ctx.paint()
            elif verb == RGBA_TEXT:
                run(ctx, n, window, (b & 0xffffffff) >> 8, self.palette[6], self, a, 0, c, d, e, f, b & 255,
                    departing=departing, plan=plan)
            elif verb == TEXT:
                run(ctx, n, window, color, self.palette[6], self, a, b, c, d, e, f, departing=departing, plan=plan)
            elif verb == CONTROL:
                control(ctx, n, color)
            elif verb == PROVIDER:
                provider_mark(ctx, n, color == 0)
            ctx.restore()
