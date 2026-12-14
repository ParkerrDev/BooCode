"""Draw the task's frame with Pango and Cairo, without a display connection."""
import atexit
from contextlib import ExitStack
from functools import lru_cache
from hashlib import sha256
import json
from math import ceil, pi
import os
import re

import cairo
import gi

from host import HERE, layout_file
from ime import ranges, underlines

gi.require_foreign("cairo")
gi.require_version("Pango", "1.0")
gi.require_version("PangoCairo", "1.0")
gi.require_version("Rsvg", "2.0")
from gi.repository import Pango, PangoCairo, Rsvg

ROOT = HERE.parents[1]
ICONS = dict(re.findall(r'^    (\w+), "[^"]+", "([^"]+)";',
                       (ROOT / "desktop/src/controls.rs").read_text(), re.M))
SYMBOLS = {
    "queue-next": "ArrowRight", "queue-up": "Up", "queue-down": "Down",
    "queue-edit": "Edit", "queue-withdraw": "UndoEdit",
    "draft": "Prompt", "edit-draft": "Edit", "remove-draft": "Trash",
    "sidebar": "Sidebar", "find": "Search", "new": "New", "new-bar": "New",
    "prompts": "Catalog", "models": "Models", "actions": "Actions", "organize": "Organize",
    "project": "Add", "manage": "Edit", "fold": "Down", "thread-more": "More",
    "settings": "Settings", "settings-bar": "Settings", "providers": "People",
    "upstream": "Pull", "inbox": "Reports", "help": "Keyboard", "tree": "Branch",
    "find-in-thread": "Search", "delegate": "People", "changes": "Git", "github": "Pull",
    "reload": "Refresh", "split": "Split", "split-full": "Split", "inspector": "Panel",
    "maximize": "Expand", "close": "X", "copy": "Copy", "fork": "Branch", "reply": "Reply",
    "edit": "Edit", "attach": "Clip", "path": "Folder", "save-draft": "SaveFile",
    "model": "Models", "send": "Send", "scroll-end": "Down", "turn-previous": "Up",
    "turn-next": "Down", "bring-history": "Folder", "pair-device": "Devices",
    "start-Explore project": "Folder", "start-Review changes": "Git", "start-Run tests": "Flask",
}
PRIMARY = {"revision-save", "draft-commit", "sent-search", "project-open", "picker-confirm"}
FACES = [(12, 400), (14, 400), (14, 500), (9.8, 700), (14, 600), (13, 400),
         (12, 400), (14, 670), (12.6, 400), (27, 560), (26, 620)]


def rgb(color):
    return tuple(((color >> shift) & 255) / 255 for shift in (16, 8, 0))


@lru_cache(maxsize=128)
def symbol(key, provider, dark, color):
    if provider == "antigravity":
        return Rsvg.Handle.new_from_file(str(ROOT / "desktop/providers/antigravity.svg"))
    if provider in {"claudeAgent", "codex", "opencode", "cursor", "grok", "kiro", "muse", "openrouter", "pi"}:
        mode = "dark" if dark else "light"
        return Rsvg.Handle.new_from_file(str(ROOT / f"desktop/providers/{provider}-{mode}.svg"))
    if provider == "terminal":
        name = "Terminal"
    elif key.startswith("account-"):
        name = "Chevron"
    elif key.endswith("/providers"):
        name = "Down"
    else:
        name = SYMBOLS[re.sub(r"-\d+$", "", key.split("/")[-1])]
    svg = (f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24">'
           f'<path d="{ICONS[name]}" fill="none" stroke="#{color:06x}" stroke-width="1.65" '
           'stroke-linecap="round" stroke-linejoin="round"/></svg>')
    return Rsvg.Handle.new_from_data(svg.encode())


@lru_cache(maxsize=3)
def brand(kind):
    name = {4: "plain", 5: "mark", 6: "code"}[kind]
    pixels = (ROOT / f"assets/brain/{name}.rgba").read_bytes()
    width = len(pixels) // (146 * 4)
    data = bytearray(len(pixels))
    for i in range(0, len(data), 4):
        r, g, b, a = pixels[i:i + 4]
        data[i:i + 4] = bytes((b * a // 255, g * a // 255, r * a // 255, a))
    return cairo.ImageSurface.create_for_data(data, cairo.FORMAT_ARGB32, width, 146)


def box(ctx, rect, color, radius=0, outline=False):
    x, y, w, h = rect
    r = min(radius, w / 2, h / 2)
    ctx.set_source_rgb(*rgb(color))
    if r:
        ctx.new_sub_path()
        for i, (cx, cy) in enumerate(((x+w-r, y+r), (x+w-r, y+h-r), (x+r, y+h-r), (x+r, y+r))):
            ctx.arc(cx, cy, r, (i-1)*pi/2, i*pi/2)
        ctx.close_path()
    else:
        ctx.rectangle(*rect)
    if outline:
        ctx.set_line_width(1)
        ctx.stroke()
    else:
        ctx.fill()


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


def paint_field(ctx, node, window, font, painter, color, accent):
    data = node.text.encode()
    offset = painter.offsets.get(node.key, 0)
    if node.key == f"pane-{window.active}/prompt":
        field = window.geometry(offset, len(data))
    else:
        field = window.mixed_pane(int(node.key[5]), offset)
    if field and field.scroll != field.reveal and node.key not in painter.scrolled:
        field = window.geometry(field.reveal, len(data))
    if field is None:
        return False
    x, y, _, _ = node.rect
    if not field.lines:
        faces = mixed_fonts()
        if not faces:
            return False
        paint_mixed(ctx, field, x, y, faces, color)
    painter.offsets[node.key] = field.scroll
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
    if node.kind == 9:
        for dx, dy, width, height in underlines(window, field.scroll, len(data)):
            box(ctx, (x + dx, y + dy, width, height), accent)
    dx, dy, width, height = field.caret
    if width and height:
        painter.ime_cursor = (x + dx, y + dy, width, height)
        if window.anchor == window.focus:
            box(ctx, painter.ime_cursor, accent)
    return True


def run(ctx, n, window, ink, muted, accent, painter):
    x, y, w, h = n.rect
    ctx.rectangle(x, y, w, h)
    ctx.clip()
    size, weight = FACES[max(n.face, 0)] if n.face >= 0 else (14, 400)
    font = Pango.FontDescription()
    font.set_family("Liberation Mono" if n.face in (5, 6, 8) else "Inter")
    font.set_absolute_size(size * Pango.SCALE)
    font.set_weight(Pango.Weight.BOLD if weight >= 600 else Pango.Weight.MEDIUM if weight >= 500 else Pango.Weight.NORMAL)
    layout = field_layout(ctx) if n.role == 5 else PangoCairo.create_layout(ctx)
    layout.set_font_description(font)
    # Pango rounds advances to pixels. In a fractional Rune box this
    # can elide a whole suffix or wrap the last word below the clip.
    # Keep the original clip and the exact editor hit-test width.
    layout.set_width(int(w * Pango.SCALE) if n.role == 5 else ceil(w) * Pango.SCALE)
    if n.wrap:
        if n.role != 5:
            layout.get_context().set_round_glyph_positions(False)
        layout.set_wrap(Pango.WrapMode.WORD_CHAR)
    elif n.face == 3 and len(n.text) <= 2:
        # Project initials fill the badge. Never replace both with an ellipsis.
        layout.get_context().set_round_glyph_positions(False)
        layout.set_width(-1)
    else:
        layout.set_ellipsize(Pango.EllipsizeMode.END)
    layout.set_text(n.text, -1)
    editing = n.key == f"pane-{window.active}/prompt"
    if n.role == 5:
        attrs = Pango.AttrList()
        attrs.insert(Pango.attr_line_height_new_absolute(22 * Pango.SCALE))
        layout.set_attributes(attrs)
    other = (n.role == 5 and len(n.text) <= 4096 and re.fullmatch(r"pane-[1-4]/prompt", n.key)
             and re.search(r"[\u0600-\u06ff]", n.text))
    if (editing or other) and paint_field(ctx, n, window, font, painter,
                                         muted if n.face == 0 else ink, accent):
        painter.prompts.append((n, ctx.clip_extents(), layout, y + painter.native[n.key].origin))
        return
    if editing and n.kind == 9:
        _, mark, target = ranges(window)
        for style, (start, end) in ((Pango.Underline.SINGLE, mark), (Pango.Underline.DOUBLE, target)):
            if start < end:
                attr = Pango.attr_underline_new(style)
                attr.start_index, attr.end_index = start, end
                attrs.change(attr)
        layout.set_attributes(attrs)
    if editing and window.anchor != window.focus:
        selection = Pango.attr_background_new(12000, 23000, 42000)
        selection.start_index, selection.end_index = sorted((window.anchor, window.focus))
        attrs.insert(selection)
        layout.set_attributes(attrs)
    height = layout.get_pixel_size()[1]
    if n.role == 5:
        view = min(h, window.tree[n.parent].rect[3])
        limit = max(0, height - view)
        offset = min(painter.offsets.get(n.key, 0), limit)
        if editing:
            caret, _ = layout.get_cursor_pos(window.focus)
            if limit and n.key not in painter.scrolled:
                # Pango centers the glyph caret inside the 22-point line.
                # Reveal the entire row, including its leading.
                middle = (caret.y + caret.height / 2) / Pango.SCALE
                row = int(middle // 22) * 22
                delta = window.reveal(row - offset, 22, view)
                offset = min(limit, max(0, offset + delta))
        painter.offsets[n.key] = offset
        page = window.tree[0].key
        detached = page in ("revision", "project-drafts", "queued-edit") or (
            page == "new-project" and n.key == "pane-2/prompt")
        top = y + (0 if detached else max(0, (view - height) / 2)) - offset
        painter.prompts.append((n, ctx.clip_extents(), layout, top))
    else:
        top = y + max(0, (h - height) / 2)
    ctx.move_to(x, top)
    ctx.set_source_rgb(*rgb(muted if n.face == 0 else ink))
    PangoCairo.show_layout(ctx, layout)
    if editing:
        # As in query 36, keep candidate placement inside the viewport
        # even if the user manually scrolls away from the composition.
        cx = x + caret.x / Pango.SCALE
        cy = top + caret.y / Pango.SCALE
        left, upper, right, lower = ctx.clip_extents()
        left, upper = max(left, cx), max(upper, cy)
        right = min(right, cx + 1.5)
        lower = min(lower, cy + caret.height / Pango.SCALE)
        if left < right and upper < lower:
            painter.ime_cursor = (left, upper, right-left, lower-upper)
            box(ctx, painter.ime_cursor, accent)


class Painter:
    def __init__(self, scene):
        state = layout_file(scene).read_text()
        self.offsets = {}
        self.prompts = []
        self.ime_cursor = None
        self.native = {}
        self.scrolled = set()
        self.palette = tuple(map(int, state.split("table palette {")[1].splitlines()[2].split()))

    def wheel(self, window, x, y, delta):
        for node, (left, top, right, bottom), layout, _ in reversed(self.prompts):
            if not (left <= x < right and top <= y < bottom) or node not in window.tree:
                continue
            view = min(node.rect[3], window.tree[node.parent].rect[3])
            field = self.native.get(node.key)
            limit = (field.height if field else layout.get_pixel_size()[1]) - view
            if limit <= 0:
                continue
            self.scrolled.add(node.key)
            step = 48 if delta > 0 else -48
            self.offsets[node.key] = min(limit, max(0, self.offsets[node.key] + step))
            return True
        return False

    def pointer_event(self, window, x, y, extend=False):
        """Use the last painted layout, including its scroll and clipping."""
        at = max(0, int(x)), max(0, int(y))
        for node, (left, top, right, bottom), layout, origin in reversed(self.prompts):
            if not (left <= x < right and top <= y < bottom) or node not in window.tree:
                continue
            offset = self.offsets[node.key]
            fallback = node.key not in self.native and re.search(r"[\u0600-\u06ff]", node.text)
            if not fallback and window.pointer_byte(x, y, offset) >= 0:
                # Keep both sides of a soft wrap, even at the same byte.
                return (39 if extend else 38), round(offset * 64), round(x * 64), round(y * 64)
            _, index, trailing = layout.xy_to_index(round((x - node.rect[0]) * Pango.SCALE),
                                                   round((y - origin) * Pango.SCALE))
            # Pango returns a byte index but counts trailing characters.
            if trailing:
                tail = node.text.encode()[index:].decode()
                index += len(tail[:trailing].encode())
            return (20 if extend else 19), index, *at
        return 13, 0, *at

    def draw(self, ctx, window):
        self.ime_cursor = None
        self.prompts.clear()
        self.native.clear()
        background, rail, surface, ink, muted, line, accent, _ = self.palette
        ctx.set_source_rgb(*rgb(background))
        ctx.paint()
        clips = []
        for i, n in enumerate(window.tree):
            parent = window.tree[n.parent] if n.parent >= 0 else None
            while clips and clips[-1] > n.parent:
                ctx.restore()
                clips.pop()
            if n.clip and n.role == 0:
                ctx.save()
                clips.append(i)
                ctx.rectangle(*n.rect)
                ctx.clip()
            if min(n.rect[2:]) <= 0:
                continue
            ctx.save()
            if n.key == "project-sidebar":
                box(ctx, n.rect, rail)
            elif n.kind == 1:
                box(ctx, n.rect, accent if n.key == f"pane-{window.active}" else line, 15, True)
            elif n.key in PRIMARY and n.role == 1:
                box(ctx, n.rect, accent, 12)
            elif n.kind in (2, 3, 8) or n.role == 7 or n.key.startswith(("account-", "start-")):
                box(ctx, n.rect, surface, 12)
            elif n.kind in (4, 5, 6):
                image = brand(n.kind)
                x, y, w, h = n.rect
                ctx.translate(x, y)
                ctx.scale(w / image.get_width(), h / image.get_height())
                ctx.set_source_surface(image)
                ctx.paint()
            elif n.role in (2, 5):
                active_ink = background if parent and parent.key in PRIMARY else ink
                run(ctx, n, window, active_ink, muted, accent, self)
            elif n.role == 3:
                rect = Rsvg.Rectangle()
                rect.x, rect.y, rect.width, rect.height = n.rect
                symbol(parent.key, n.text, background == 0, muted).render_document(ctx, rect)
            elif n.key.startswith("tick-") or (parent and parent.role == 4):
                box(ctx, n.rect, muted, 1)
            elif n.key == f"tab-{window.active}" or n.key in ("split", "bring-history"):
                box(ctx, n.rect, surface, 7)
            ctx.restore()
        for _ in clips:
            ctx.restore()
