"""Pipe adapter for a single long-lived Kern desktop task."""
from collections.abc import Callable
from contextlib import ExitStack, contextmanager
from dataclasses import dataclass, field
import fcntl
from math import isfinite
import os
from pathlib import Path
import struct
import subprocess
from threading import Timer

HERE = Path(__file__).resolve().parent
TRANSFER = HERE / "build/transfer"


@dataclass(frozen=True)
class Workspace:
    directory: Path
    threads: tuple = ()
    editable: bool = False

    def __post_init__(self):
        if self.editable and self.threads:
            raise ValueError("A writable window needs the saved pane order.")


def transfer_packet(data, handles=()):
    result = subprocess.run([TRANSFER], input=data, pass_fds=handles, capture_output=True, timeout=5)
    if result.returncode or result.stderr:
        raise ValueError(result.stderr.decode(errors="replace").strip() or "Invalid editor state.")
    return result.stdout


def editor_transfer(mode, state, threads, extra=b"", *, slot=0, count=0, size=0, target=0, origin=0, handles=()):
    """Pass opaque snapshots to the native editor transfer task."""
    if (type(state) is not bytes or not 1 <= len(threads) <= 4
            or not 0 <= slot <= len(threads)
            or any(type(t) is not int or not 0 <= t < 2**63 for t in (*threads, target, origin))):
        raise ValueError("Invalid editor state.")
    command = {"switch": 1, "compare": 2, "validate": 3, "redirect": 4}[mode]
    if (mode == "switch") != bool(handles):
        raise ValueError("Missing or unexpected editor storage.")
    if handles:
        if len(handles) != count+1 or count > 64:
            raise ValueError("Invalid editor directory.")
        extra = struct.pack(f"<{count}I", *handles[1:]) + extra
    header = struct.pack("<6I2q4q", command, len(threads), slot, count, len(state), handles[0] if handles else size,
                         target, origin, *threads, *([0] * (4-len(threads))))
    data = transfer_packet(header + state + extra, handles)
    expected = len(state) if mode == "redirect" else 0
    if mode != "switch" and len(data) != expected:
        raise ValueError("Invalid editor state.")
    return data


@dataclass(frozen=True)
class NativePage:
    command: list
    fallback: str
    prefix: bytes
    body: bytes | None = field(default=None, repr=False)
    retain: Callable[[int, int], None] | None = field(default=None, repr=False)

    def read(self, output=subprocess.PIPE):
        return page_bytes(self.command, self.fallback, self.body, output=output)


def page_bytes(cmd, fallback, body=None, *, output=subprocess.PIPE, handles=()):
    """Read one detached native page or report the store's refusal."""
    stdin = subprocess.DEVNULL if body is None else None
    result = subprocess.run(cmd, stdin=stdin, input=body, stdout=output, stderr=subprocess.PIPE,
                            pass_fds=handles, timeout=15)
    if result.returncode:
        raise ValueError(result.stderr.decode(errors="replace").strip() or fallback)
    return result.stdout


def read_calls(scene, args):
    if not isinstance(scene, Workspace) or not scene.editable or len(args) != 4:
        raise ValueError("Select a saved reply to see its tool calls.")
    task = subprocess.run([HERE / "build/store", scene.directory, "reply-tools", *map(str, args)],
                          stdin=subprocess.DEVNULL, capture_output=True, timeout=15)
    if task.returncode or task.stderr or not 80 <= len(task.stdout) <= 132688:
        raise ValueError("Could not read saved tools. Refresh the workspace and try again.")
    return task.stdout


def layout_file(scene):
    if isinstance(scene, Path):
        return scene
    if isinstance(scene, Workspace):
        return HERE / "workspace.kn"
    return HERE / "reference" / f"{scene}.kn"


@contextmanager
def scene_file(scene, preview=None):
    layout = layout_file(scene)
    if not isinstance(scene, Workspace):
        yield layout, ()
        return
    # The store exits and releases its shared lock before the event loop.
    # Pass the snapshot as an anonymous file, never as a named transcript.
    command = "desktop-view" if scene.editable else "workspace"
    cmd = [HERE / "build/store", scene.directory, command, *map(str, scene.threads)]
    with os.fdopen(os.memfd_create("p3-workspace", os.MFD_CLOEXEC | os.MFD_ALLOW_SEALING), "wb") as state:
        state.write(layout.read_bytes())
        if isinstance(preview, NativePage):
            state.write((HERE / "catalog.kn").read_bytes())
            state.flush()
            start = state.tell()
            preview.read(state)
            if os.pread(state.fileno(), len(preview.prefix), start) != preview.prefix:
                raise ValueError(preview.fallback)
        elif preview is None:
            state.flush()
            page_bytes(cmd, "Cannot load workspace.", output=state)
        else:
            state.write(preview)
            state.flush()
        if state.tell() >= 1048576:
            raise ValueError("Workspace exceeds the desktop text limit. Open fewer threads.")
        if isinstance(preview, NativePage) and preview.retain is not None:
            seals = fcntl.F_SEAL_WRITE | fcntl.F_SEAL_SHRINK | fcntl.F_SEAL_GROW | fcntl.F_SEAL_SEAL
            fcntl.fcntl(state, fcntl.F_ADD_SEALS, seals)
            preview.retain(state.fileno(), start)
        yield Path(f"/proc/self/fd/{state.fileno()}"), (state.fileno(),)


@dataclass(frozen=True)
class Node:
    parent: int
    role: int
    key: str
    rect: tuple
    kind: int
    face: int
    clip: int
    wrap: int
    text: str
    spans: tuple = ()
    drawing: bytes = b""
    links: tuple = ()
    ordinal: int = field(default=-1, compare=False, repr=False)
    marked: tuple = ()
    picture: tuple = field(default=(), compare=False, repr=False)
    picture_title: str = ""
    picture_alt: str = ""
    shortcuts: tuple = ()
    shortcut_style: tuple = ()
    inline_code_pad: float = 3.5
    inline_code_font: tuple = (0.9, 400)
    inline_code_line: float = 0
    inline_inks: tuple = (None, None)
    shortcut_border: bool = False
    strong_style: tuple = (670, None)
    table_tracking: float = 0.0

    @property
    def heading(self):
        return self.kind - 10 if self.role == 2 and 11 <= self.kind <= 16 else 0


@dataclass(frozen=True)
class FieldLine:
    start: int
    end: int
    baseline: float
    selection: tuple


@dataclass(frozen=True)
class Geometry:
    height: float
    scroll: float
    reveal: float
    origin: float
    caret: tuple
    lines: tuple
    glyphs: tuple = ()
    boxes: tuple = ()
    underlines: tuple | None = ()


def composition_lines(stream):
    prefix = stream.read(4)
    if len(prefix) != 4:
        raise ValueError("Incomplete composition count.")
    count = int.from_bytes(prefix, "little")
    if count == 0xffffffff:
        return None
    if count > 8192:
        raise ValueError("Invalid composition count.")
    data = stream.read(count * 16)
    if len(data) != count * 16:
        raise ValueError("Incomplete composition lines.")
    lines = []
    for x, y, w, h in struct.iter_unpack("<4I", data):
        if not w or not 0 < h <= 128 or max(x + w, y + h) > 2147483647:
            raise ValueError("Invalid composition rectangle.")
        lines.append((x / 64, y / 64, w / 64, h / 64))
    return tuple(lines)


def mixed_geometry(stream, *, include_marks=False):
    header = stream.readline(320)
    if header == b"-1\n":
        return None
    values = tuple(map(int, header.split()))
    if len(values) != 11 or not header.endswith(b"\n"):
        raise ValueError("Invalid mixed field header.")
    count, boxes, height, view, scroll, reveal, origin = values[:7]
    if not 0 <= count <= 16384 or not 0 <= boxes <= 65536 or min(view, height) <= 0:
        raise ValueError("Invalid mixed field dimensions.")
    raw = stream.read(16*count + 20*boxes)
    if len(raw) != 16*count + 20*boxes:
        raise ValueError("Incomplete mixed field geometry.")
    glyphs = tuple(struct.iter_unpack("<IIff", raw[:16*count]))
    if any(face > 1 or glyph > 65535 for face, glyph, _, _ in glyphs):
        raise ValueError("Invalid mixed field glyph.")
    regions = tuple(struct.iter_unpack("<Iffff", raw[16*count:]))
    return Geometry(height/64, scroll/64, reveal/64, origin/64,
                    tuple(v/64 for v in values[-4:]), (), glyphs, regions,
                    composition_lines(stream) if include_marks else ())


def rich_ranges(stream, run, count, *, syntax=False):
    if not 0 <= count <= len(run):
        raise ValueError("bad desktop span count")
    records = stream.read(9 * count)
    if len(records) != 9 * count:
        raise ValueError("short desktop spans")
    spans = tuple(struct.iter_unpack("<IIB", records))
    valid = range(64, 81) if syntax else (7, 8, 9, 10, 15, 17, 23, 24, 25, 26, 33, 39, 40, 41, 42, 47, 49, 55, 56, 57, 58)
    previous = 0
    for start, end, face in spans:
        if not previous <= start < end <= len(run) or face not in valid:
            raise ValueError("invalid desktop span")
        if run[start] & 192 == 128 or (end < len(run) and run[end] & 192 == 128):
            raise ValueError("desktop span splits a character")
        previous = end
    return spans


# The 17-point H1 must fit the 1024-point shaper limit on a binary32 round trip.
MAX_INLINE_SCALE = struct.unpack("<f", struct.pack("<f", 1024/17))[0]


def check_table_font(size, weight, line_height, tracking):
    if any(type(v) not in (int, float) or not 1 <= v <= limit
           for v, limit in ((size, 256), (weight, 1000), (line_height, 1024))):
        raise ValueError("invalid table font size, weight or line height")
    if type(tracking) not in (int, float) or not -16 <= tracking <= 16:
        raise ValueError("expected table tracking from -16 to 16 points")


def pack_table_shadows(shadows):
    if not isinstance(shadows, (list, tuple)) or len(shadows) > 8:
        raise ValueError("expected up to eight table shadows")
    payload = bytearray()
    for shadow in shadows:
        if not isinstance(shadow, (list, tuple)) or len(shadow) != 6:
            raise ValueError("invalid table shadow fields")
        x, y, blur, spread, rgba, inset = shadow
        if (any(type(v) not in (int, float) or not -128 <= v <= 128 for v in (x, y, blur, spread))
                or blur < 0 or type(rgba) is not int or not 0 <= rgba <= 0xffffffff
                or type(inset) not in (int, bool) or inset not in (0, 1)):
            raise ValueError("invalid table shadow")
        payload.extend(struct.pack("<ffffII", x, y, blur, spread, rgba, inset))
    return payload


def inline_font_pair(pair):
    if (not isinstance(pair, (tuple, list)) or len(pair) != 2
            or any(type(v) not in (float, int) for v in pair)):
        raise TypeError("inline_code_font must be a numeric scale and weight pair")
    scale, weight = pair
    if not 1/13 <= scale <= MAX_INLINE_SCALE or not 1 <= weight <= 1000:
        raise ValueError("inline code font exceeds the desktop shaper range")
    return scale, weight


def read_strong(stream):
    raw = stream.read(5)
    if len(raw) != 5:
        raise ValueError("short strong style")
    weight, present = struct.unpack("<fB", raw)
    if not 1 <= weight <= 1000 or present > 1:
        raise ValueError("invalid strong style")
    if not present:
        return weight, None
    color = stream.read(4)
    if len(color) != 4:
        raise ValueError("short strong color")
    return weight, int.from_bytes(color, "little")


def inline_colors(stream, groups):
    flags = stream.read(1)
    if len(flags) != 1 or flags[0] > (7 if groups else 3):
        raise ValueError("invalid inline code colors")
    values = []
    for bit in (1, 2):
        if flags[0] & bit:
            raw = stream.read(4)
            if len(raw) != 4:
                raise ValueError("short inline code color")
            values.append(int.from_bytes(raw, "little"))
        else:
            values.append(None)
    return tuple(values), bool(flags[0] & 4)


def shortcut_style(stream):
    data = stream.read(6)
    if len(data) != 6 or not all(data):
        raise ValueError("invalid shortcut metrics")
    side, gap, stroke, radius, font, tracking = data
    if not 12 <= side <= 34 or radius > side or font > 84:
        raise ValueError("invalid shortcut dimensions")
    return side, gap/2, stroke/2, radius/2, font/4, tracking


def shortcut_run(stream, metrics):
    side, gap, stroke_gap = metrics[:3]
    def byte(limit):
        value = stream.read(1)
        if not value or not 1 <= value[0] <= limit:
            raise ValueError("invalid shortcut field")
        return value[0]

    def offset():
        raw = stream.read(4)
        if len(raw) != 4:
            raise ValueError("short shortcut position")
        return int.from_bytes(raw, "little") / 2

    advance = offset()
    right = 0
    strokes = []
    for _ in range(byte(3)):
        stroke = []
        for _ in range(byte(9)):
            size, width, x = byte(12), byte(255) / 2, offset()
            label = stream.read(size)
            if len(label) != size or width < side or x != right + (gap if stroke else stroke_gap if strokes else 1):
                raise ValueError("invalid keycap")
            right = x + width
            stroke.append((label.decode(), x, width))
        strokes.append(tuple(stroke))
    if advance != right + 1:
        raise ValueError("invalid shortcut width")
    return advance, tuple(strokes)


def marked_run(stream, size, original, spans, links):
    if not original < size <= 7*original or (size-original) % 6:
        raise ValueError("Invalid marked text size.")
    raw = stream.read(size)
    pairs = stream.read(8*(len(spans)+len(links)))
    if len(raw) != size or len(pairs) != 8*(len(spans)+len(links)):
        raise ValueError("Short marked text.")
    offsets = struct.iter_unpack("<II", pairs)

    def mapped(ranges):
        previous = 0
        for entry in ranges:
            a, b = next(offsets)
            if (not previous <= a < b <= size or raw[a] & 192 == 128
                    or (b < size and raw[b] & 192 == 128)):
                raise ValueError("Invalid marked range.")
            previous = b
            yield (a, b, *entry[2:])

    return raw.decode(), tuple(mapped(spans)), tuple(mapped(links))


LINK = struct.Struct("<IIIq")


def link_ranges(stream, run, size):
    if not LINK.size <= size <= 655360:
        raise ValueError("Invalid desktop link size.")
    raw = stream.read(size)
    if len(raw) != size:
        raise ValueError("Short desktop links.")
    links = []
    pos = previous = 0
    while pos < size:
        if size-pos < LINK.size:
            raise ValueError("Incomplete desktop link.")
        start, end, length, thread = LINK.unpack_from(raw, pos)
        pos += LINK.size
        if (not previous <= start < end <= len(run) or length > size-pos
                or run[start] & 192 == 128 or (end < len(run) and run[end] & 192 == 128)):
            raise ValueError("Invalid desktop link range.")
        url = raw[pos:pos+length].decode()
        if thread and (thread < 0 or url != f"p3code://thread/{url[16:48]}/{thread}"
                       or len(url[16:48]) != 32 or any(c not in "0123456789abcdef" for c in url[16:48])):
            raise ValueError("Invalid desktop thread link.")
        links.append((start, end, url, thread))
        previous = end
        pos += length
    return tuple(links)


def control_path(stream, cache, identity, count):
    if not 1 <= identity <= 63 or not 0 <= count <= 1024:
        raise ValueError("bad desktop path header")
    if count == 0:
        if identity not in cache:
            raise ValueError("unknown desktop path")
        return cache[identity]
    if identity in cache:
        raise ValueError("duplicate desktop path")
    raw = stream.read(28 * count)
    if len(raw) != 28 * count:
        raise ValueError("short desktop path")
    # Preserve the exact binary32 path as the artwork worker's lookup key.
    if struct.unpack_from("<I", raw)[0] != 77 or any(
            verb not in (77, 76, 67, 90) or not all(map(isfinite, values))
            for verb, *values in struct.iter_unpack("<I6f", raw)):
        raise ValueError("invalid desktop path")
    cache[identity] = raw
    return raw


PAINT_HEADER = struct.Struct("<4sI28I")
PAINT_OP = struct.Struct("<HBB6i")
PUSH, POP, BOX, STROKE, BRAND, TEXT, CONTROL, PROVIDER, RGBA_FILL, BOTTOM_FILL, TASK_PAINT, RGBA_TEXT = range(1, 13)
TASK_EXIT = 13
TASK_ENTER = 14
TASK_TICK = 15
BLOCK_EXIT = 16
PICTURE = 17
TABLE_BODY, TABLE_SHADOW, TABLE_DRAW, BODY_CLIP, BODY_POP = range(18, 23)
TABLE_BAR = 23
GROWTH_PUSH, GROWTH_POP = 24, 25
QUOTE_TEXT = RGBA_TEXT


def paint_commands(stream, tree, replay=None):
    header = stream.read(PAINT_HEADER.size)
    if len(header) != PAINT_HEADER.size:
        raise ValueError("short paint header")
    magic, count, *palette, code_size = PAINT_HEADER.unpack(header)
    # A body card may add eight shadows, a fill and draw, and a clip pair.
    limit = 7 * len(tree) + 7*1024
    if count > limit:
        limit += 12 * sum(n.kind in (24, 37) for n in tree)
    if magic != b"P3D4" or count > limit or max(palette) > 0xffffff:
        raise ValueError("invalid paint header")
    if not 1 <= code_size <= 128 * 1024:
        raise ValueError("invalid inline code size")
    body = stream.read(PAINT_OP.size * count)
    if len(body) != PAINT_OP.size * count:
        raise ValueError("short paint list")
    commands = []
    stack = []
    entering = exiting = None
    parts = groups = 0
    departing = set()
    moving_tasks = False
    card = None
    cards = set()
    body_clips = set()
    body_ops = 0
    for command in PAINT_OP.iter_unpack(body):
        index, verb, ink, a, b, c, d, e, f = command
        keep = bool(verb & 128)
        if keep:
            verb &= 127
            if (verb in (TASK_ENTER, TASK_EXIT, TASK_TICK, BLOCK_EXIT, CONTROL, PROVIDER, BRAND)
                    or exiting is not None or (verb == TEXT and b)):
                raise ValueError("invalid retained drawing")
            command = (index, verb, ink, a, b, c, d, e, f)
            if replay is not None:
                replay.append(command)
        commands.append(command)
        if index >= len(tree) or ink >= len(palette) or not PUSH <= verb <= GROWTH_POP:
            raise ValueError("invalid paint command")
        node = tree[index]
        if card is not None and (verb not in (TABLE_SHADOW, TABLE_DRAW) or card != (index, keep)):
            raise ValueError("interrupted table body")
        if TABLE_BODY <= verb <= BODY_POP:
            if ink or exiting is not None or node.role != 0 or node.kind not in (24, 37):
                raise ValueError("invalid table body target")
            body_ops += 1
            if verb == TABLE_BODY:
                if (index in cards or min(c, d) <= 0 or not 0 <= e <= 0xffffff
                        or not 0 <= f >> 8 <= 1024 * 128):
                    raise ValueError("invalid table body")
                cards.add(index)
                card = index, keep
                shadows = 0
            elif verb == TABLE_SHADOW:
                if (card is None or shadows >= 8 or c < 0 or max(abs(a), abs(b), c, abs(d)) > 128 * 128
                        or not 0 <= e <= 0xffffff or not 0 <= f <= 511):
                    raise ValueError("invalid table shadow")
                shadows += 1
            elif verb == TABLE_DRAW:
                if card is None or any((a, b, c, d, e, f)):
                    raise ValueError("invalid table draw")
                card = None
            elif verb == BODY_CLIP:
                if node.kind != 24 or index in body_clips or min(c, d) <= 0 or not 0 <= e <= 1024 * 128 or f:
                    raise ValueError("invalid table body clip")
                body_clips.add(index)
                stack.append((index, keep, BODY_POP))
            elif (node.kind != 24 or any((a, b, c, d, e, f))
                  or not stack or stack.pop() != (index, keep, BODY_POP)):
                raise ValueError("unmatched table body clip")
            continue
        if verb in (GROWTH_PUSH, GROWTH_POP):
            if (node.kind != 37 or node.role or not node.clip or ink or exiting is not None
                    or any((c, d, e, f))):
                raise ValueError("invalid table growth target")
            if verb == GROWTH_PUSH:
                if not 0 < a <= round(node.rect[3]*64)+1 or not 0 <= b <= 0x4e00:
                    raise ValueError("invalid table growth mask")
                stack.append((index, keep, GROWTH_POP))
            elif a or b or not stack or stack.pop() != (index, keep, GROWTH_POP):
                raise ValueError("unmatched table growth mask")
            continue
        if verb == TABLE_BAR:
            if (node.kind != 37 or node.role != 0 or not node.clip or ink or exiting is not None
                    or (0 <= node.parent < index and tree[node.parent].role == 7)
                    or min(c, d) <= 0 or not 0 <= e <= 0xffffff or not 0 <= f <= 255):
                raise ValueError("invalid table scroll bar")
            continue
        if verb == PICTURE:
            if (node.role != 8 or node.kind != 38 or not node.picture or a != 4
                    or ink or exiting is not None or (not f and any((b, c, d, e)))
                    or (f and (f not in (0x007aff, 0x0a84ff) or min(d, e) < 6))):
                raise ValueError("invalid picture command")
            continue
        if verb == BLOCK_EXIT:
            if (any((ink, e, f)) or exiting is not None or not 1 <= a <= 65535
                    or b <= 0 or b in departing or not 0 < c <= d < 4096
                    or len(departing) >= 1024):
                raise ValueError("invalid departing block")
            departing.add(b)
            continue
        if verb == TASK_TICK:
            if moving_tasks or any((index, ink, a, b, c, d, e, f)):
                raise ValueError("invalid task clock")
            moving_tasks = True
            continue
        if verb == TASK_ENTER:
            prose = node.role == 2 and (node.kind == 0 or 11 <= node.kind <= 16)
            container = (node.role == 8 and node.kind == 38) or node.role == 7 or (node.role == 0 and node.kind in (0, 10, 24, 37, 39, 40, 41))
            if (exiting is not None or (not prose and not container and node.kind not in (17, 18, 20, 21, 22, 23))
                    or any((ink, c, d, e, f)) or not 0 <= a <= 65535):
                raise ValueError("invalid task entrance")
            if b == 1 and entering is None:
                entering = index, len(stack)
            elif not b and not a and entering == (index, len(stack)):
                entering = None
            else:
                raise ValueError("unbalanced task entrance")
            continue
        if verb == TASK_EXIT:
            if any((ink, b, c, d, e, f)) or not 0 <= a <= 65535:
                raise ValueError("invalid task opacity")
            if a and exiting is None and groups < 1024:
                exiting, parts = index, 0
                groups += 1
            elif not a and exiting == index and parts:
                exiting = None
            else:
                raise ValueError("invalid task group")
            continue
        if exiting is not None:
            parts += 1
            if index != exiting or verb not in (BOX, TASK_PAINT) or parts > 5:
                raise ValueError("invalid departing checkbox")
        if verb == PUSH:
            if node.role not in (0, 7) or not node.clip or e < 0 or (node.role == 7 and e > 65536) or f not in (0, 1) or (f and node.kind != 24):
                raise ValueError("invalid clip target")
            if node.kind == 25 and (e >> 10 > 1 or e & 1023 > 704):
                raise ValueError("invalid table header clip")
            if node.kind == 41 and node.rect[3] > 0:
                if (a, c, d, e, f) != (0, 1, 16384, 0, 0) or b <= 0:
                    raise ValueError("invalid paragraph fade")
            elif any((a, b, c, d)) and (node.kind != 37 or not 0 <= d < 32768 or e not in (0, 6) or f or not 0 < c <= 4192256
                                      or min(a, b) < 0 or not 0 < max(a, b) <= 65536):
                raise ValueError("invalid scroll fade")
            # Only a code viewport takes a binary32 width below 1/64 point.
            code_view = node.kind == 37 and 0 <= node.parent < index and tree[node.parent].role == 7
            minimum = 1 if code_view and c == 1 else 9216
            if d & 16384 and any(value and not minimum <= value <= 31743 for value in (a, b)):
                raise ValueError("invalid binary16 ramp")
            stack.append((index, keep, POP))
        elif verb == POP:
            if not stack or stack.pop() != (index, keep, POP):
                raise ValueError("unmatched clip")
        elif verb == BOX and (min(c, d, e) < 0 or (node.role == 7 and e > 65536) or f not in (0, 1)):
            raise ValueError("invalid paint rectangle")
        elif verb == RGBA_FILL and (ink or min(c, d) <= 0 or not 0 <= e <= 0xffffff or not 0 <= f <= 255):
            raise ValueError("invalid RGBA rectangle")
        elif verb == TASK_PAINT and exiting is None and node.role == 7:
            if (ink or min(c, d) <= 0 or not 0 <= e <= 0xffffff
                    or not 0 <= f >> 10 <= 131072 or f & 512):
                raise ValueError("invalid code block paint")
        elif verb == TASK_PAINT and exiting is None and node.kind in (24, 37):
            # A six-point frame accepts fill, ordinary outline or inset ring.
            if (ink or min(c, d) <= 0 or not 0 <= e <= 0xffffff
                    or f >> 10 != 6 * 128 or (f >> 8) & 3 == 3):
                raise ValueError("invalid table frame")
        elif verb == TASK_PAINT and exiting is None and node.kind == 23:
            if (ink not in (0, 5) or (ink and e) or not 0 < c <= 131072 or d <= 0
                    or not 0 <= e <= 0xffffff or f >> 10 != min(128, c // 2) or f & 768):
                raise ValueError("invalid quote rule")
        elif verb == TASK_PAINT:
            # An opaque focus outline can extend half a point on each side.
            outset = 64 if not ink and (f & 1023) == 511 else 0
            if ((exiting is None and node.kind not in (20, 21, 22)) or min(c, d) <= 0 or max(c, d) > 131072+2*outset
                    or not 0 <= e <= 0xffffff or not 0 <= f >> 10 <= 131072+outset or (ink and e)
                    or ((f >> 8) & 3 == 3 and (c != d or f >> 10
                        or (exiting is None and node.kind != 21 and not moving_tasks)))):
                raise ValueError("invalid task paint")
        elif verb == BOTTOM_FILL and (
            ink or node.kind != 26 or min(c, d) <= 0 or not 0 <= e <= 0xffffff
            or not 0 <= f >> 8 <= 704 or not (f & 255)
            or (a, b, c, d) != tuple(round(v*128) for v in node.rect)
        ):
            raise ValueError("invalid row fill")
        elif verb == BRAND and a not in (4, 5, 6):
            raise ValueError("invalid brand")
        elif verb in (TEXT, RGBA_TEXT) and (
            node.role not in (2, 5) or a not in (0, 1, 2) or (verb == TEXT and not -1 <= b <= 4)
            or (verb == RGBA_TEXT and (ink or node.role != 2 or not (
                (node.face == -1 and not node.kind) or
                (node.face == -1 and 27 <= node.kind <= 29 and 0 <= node.parent < index
                 and 0 <= tree[node.parent].parent < node.parent
                 and tree[tree[node.parent].parent].kind == 25) or
                (node.face == 5 and node.kind in (0, 36) and 0 <= node.parent < index
                 and tree[node.parent].role == 7) or
                (node.face == 5 and node.kind in (0, 31) and 0 <= node.parent < index
                 and tree[node.parent].role == 0 and 30 <= tree[node.parent].kind <= 33))))
            or not 0 <= c < 64*65537 or c & 6 == 6
            or (c >= 64 and not (node.kind == 19 and c & 32 and a in (0, 2)))
            or not (1024 <= d <= 256 * 1024 if 27 <= node.kind <= 29 else 1 <= d <= 128 * 1024)
            or (c & 16 and not (node.role == 2 and (node.face == -1 or node.heading) and node.kind != 36))
            or (c & 32 and not (node.role == 2 and (node.kind == 19 or 27 <= node.kind <= 29)))
            or (e not in (400, 500, 600, 700) and not (27 <= node.kind <= 29 and 1 <= e <= 1000))
            or (not -1024 * 1024 <= f <= -1024 if 27 <= node.kind <= 29 else f not in (0, 20, 22, 24, -22938))
            or (f < 0 and not (node.role == 2 and node.face == -1))
            or (not f and (node.role == 5 or e == 600 or (node.spans and node.kind != 36) or node.links))
        ):
            raise ValueError("invalid text target")
        elif verb in (CONTROL, PROVIDER) and (node.role != 3 or bool(node.drawing) != (verb == CONTROL)):
            raise ValueError("invalid artwork target")
    if card is not None:
        raise ValueError("unfinished table body")
    if entering is not None or exiting is not None or count > 7 * len(tree) + groups*6 + len(departing) + body_ops:
        raise ValueError("invalid task groups")
    if stack:
        raise ValueError("unclosed clip")
    return tuple(palette), tuple(commands), code_size


KEY_EVENT = struct.Struct("<II12BH5B")
IME_EVENT = struct.Struct("<4s5BI9xB4x")
DOCUMENT_ACTIONS = ("cancel", "down", "up", "next", "previous", "space", "enter")


def deferred_text(route, pending, unicode_of):
    """Drain the failed transition without replaying shortcuts in the current editor."""
    count = len(pending)
    if not count:
        return ""
    flags = route(0, 0, False, 0, 0, 1, False, False, False, False, False, False,
                  False, False, count, phase=4)
    text = "".join(chr(unicode_of(item[1])) for item, keep in zip(pending, flags, strict=True) if keep)
    pending.clear()
    return text


def keyboard_signal(route, key=None, *, busy=False, captured=False):
    """Send a release, or clear held keys when focus or a gesture is cancelled."""
    return route(key or 0, 0, False, 0, 0, 1, busy, False, False, captured, False, False,
                 False, False, 0, phase=2 if key is None else 1)


@contextmanager
def keyboard_router():
    """Keep keyboard traffic off the workspace and renderer pipes."""
    with subprocess.Popen([HERE / "build/keyboard"], stdin=subprocess.PIPE,
                          stdout=subprocess.PIPE) as router:
        def route(*fields, phase=0, targets=False, focused=False, help_visible=False, marked=False):
            router.stdin.write(KEY_EVENT.pack(*fields, phase, targets, focused, help_visible, marked))
            router.stdin.flush()
            response = router.stdout.read(4)
            if phase == 4:
                count = fields[-1]
                if not 0 <= count <= 256 or response != struct.pack("<BHB", 22, count, 0):
                    raise ValueError("invalid keyboard recovery count")
                flags = router.stdout.read(count)
                if len(flags) != count or any(flag > 1 for flag in flags):
                    raise ValueError("invalid keyboard recovery flags")
                return flags
            if len(response) != 4 or response[0] > 21 or response[3] > 6:
                raise ValueError("invalid keyboard route")
            if response[0] == 20 and response[1] not in (0, 3, 4, 5, 6):
                raise ValueError("invalid keyboard route")
            return response

        def composition(signal, marked=False, *, available=True, consumed=False, cancel_miss=False, value=0):
            packet = IME_EVENT.pack(b"IME1", signal, marked, available, consumed, cancel_miss, value, 5)
            router.stdin.write(packet)
            router.stdin.flush()
            data = router.stdout.read(5)
            if len(data) != 5:
                raise ValueError("incomplete IME decision")
            op, token = struct.unpack("<BI", data)
            if op > 9 or bool(token) != (op in (7, 9)):
                raise ValueError("invalid IME decision")
            return op, token

        route.composition = composition
        try:
            yield route
        finally:
            router.stdin.close()
            router.stdout.close()
            try:
                router.wait(timeout=3)
            except subprocess.TimeoutExpired:
                router.kill()
                router.wait()
                raise
        if router.returncode:
            raise subprocess.CalledProcessError(router.returncode, router.args)


class Window:
    def __init__(self, task):
        self.task = task
        self.paths = {}
        self._hover_tasks = False
        self.hovering_link = False
        self.departures = {}
        self.pictures = {}
        self.receive()

    def read_paint(self, previous=None):
        replay = []
        palette, commands, size = paint_commands(self.task.stdout, self.tree, replay)
        retained = {}
        capture = {}
        for _, verb, _, _, identity, first, last, *_ in commands:
            if verb != BLOCK_EXIT:
                continue
            if identity in self.departures:
                retained[identity] = self.departures[identity]
                continue
            if previous is None or last >= len(previous):
                raise ValueError("missing prior block")
            retained[identity] = []
            for index in range(first, last + 1):
                if index in capture or (index > first and previous[index].parent < first):
                    raise ValueError("invalid prior block span")
                capture[index] = retained[identity]
        if capture:
            for command in self.replay:
                index = command[0]
                if index in capture:
                    capture[index].append((previous[index], command))
        self.replay = replay
        self.departures = retained
        self.exiting_tasks = bool(retained) or any(op[1] == TASK_EXIT for op in commands)
        self.palette, self.commands, self.code_size = palette, commands, size
        # A hidden thumb still participates in hover and wheel animation.
        self.tracks_bars = any(op[1] == TABLE_BAR for op in commands)
        self.color_tasks = any(op[1] == TASK_TICK for op in commands)
        self.entering_tasks = any(op[1] == TASK_ENTER for op in commands)

    def receive(self):
        previous = getattr(self, "tree", None)
        self.task_focus = 0
        self.picture_focus = 0
        self.link_focus = None
        self.tracks_links = False
        stream = self.task.stdout
        header = stream.readline()
        if not header:
            raise ValueError("The Kern desktop closed before returning a frame.")
        count, self.active, self.anchor, self.focus, *self.scroll = map(int, header.split())
        if not 1 <= count <= 4096:
            raise ValueError("bad desktop tree size")
        self.tree = []
        lines = []
        for _ in range(count):
            line = stream.readline().decode()
            lines.append(line)
            parent, role, key, x, y, w, h, _ = line.rstrip("\n").split("\t")
            kind, face, clip, wrap, size, *extra = map(int, stream.readline().split())
            tracking = 0.0
            if extra and extra[0] == -1:
                if (role != "2" or not 27 <= kind <= 29 or len(extra) < 2
                        or not 0 <= extra[1] <= 0xffffffff):
                    raise ValueError("invalid table tracking field")
                tracking, = struct.unpack("<f", struct.pack("<I", extra[1]))
                if not -16 <= tracking <= 16:
                    raise ValueError("invalid table tracking")
                del extra[:2]
            if role == "0" and kind == 18 and extra == [1]:
                if self.task_focus or not self.tree:
                    raise ValueError("invalid focused task")
                self.task_focus = len(self.tree)
                extra = []
            picture = ()
            title_size = picture_flags = 0
            if kind == 38:
                if role != "8" or len(extra) != 3 or extra[0] not in self.pictures:
                    raise ValueError("unregistered Markdown picture")
                picture_flags = extra.pop()
                if not 0 <= picture_flags <= 3:
                    raise ValueError("invalid picture flags")
                if picture_flags & 2:
                    if self.picture_focus or not self.tree:
                        raise ValueError("invalid focused picture")
                    self.picture_focus = len(self.tree)
                title_size = extra.pop()
                if not 0 <= title_size <= 1048576:
                    raise ValueError("invalid picture title length")
                picture = self.pictures[extra.pop()]
            focused_link = 0
            if role == "2" and len(extra) == 4:
                focused_link = extra.pop()
                if not focused_link or self.link_focus is not None:
                    raise ValueError("invalid keyboard link")
                if extra[-1] == 0:
                    extra.pop()
            if extra and (role, len(extra)) not in (("2", 1), ("2", 2), ("2", 3), ("3", 2)):
                raise ValueError("invalid desktop drawing attributes")
            if not 0 <= size <= (2097152 if role == "2" and not extra else 1048576):
                raise ValueError("bad desktop run length")
            rect = tuple(int(v) / 64 for v in (x, y, w, h))
            run = stream.read(size)
            if len(run) != size:
                raise ValueError("short desktop run")
            spans = rich_ranges(stream, run, extra[0], syntax=kind == 36) if extra and role == "2" else ()
            groups = sum(style in (9, 25, 41, 57) for _, _, style in spans)
            inset = 3.5
            if any(style in (15, 47) for _, _, style in spans):
                data = stream.read(4)
                if len(data) != 4 or not 0 <= (inset := struct.unpack("<f", data)[0]) <= 65504:
                    raise ValueError("invalid inline code padding")
            code_font = (0.9, 400)
            code_line = 0
            if any(style < 64 and style % 16 in (8, 10) for _, _, style in spans):
                data = stream.read(12)
                if len(data) != 12:
                    raise ValueError("short inline code font")
                scale, weight, code_line = struct.unpack("<fff", data)
                code_font = inline_font_pair((scale, weight))
                if not 0 < code_line <= (65536 if 27 <= kind <= 29 else 2048):
                    raise ValueError("invalid inline code line height")
            colors, border = (None, None), False
            if any(style < 64 and style % 16 in (8, 9) for _, _, style in spans):
                colors, border = inline_colors(stream, groups)
            strong = (670, None)
            if any(style in (7, 23, 39, 55) for _, _, style in spans):
                strong = read_strong(stream)
            metrics = shortcut_style(stream) if groups else ()
            shortcuts = tuple(shortcut_run(stream, metrics) for _ in range(groups))
            marked = len(extra) == 3
            links = link_ranges(stream, run, extra[1]) if role == "2" and (
                len(extra) == 2 or (marked and extra[1])) else ()
            if links:
                self.tracks_links = True
            if focused_link:
                if not 1 <= focused_link <= len(links):
                    raise ValueError("invalid keyboard link index")
                self.link_focus = len(self.tree), focused_link - 1
            projection = marked_run(stream, extra[2], size, spans, links) if marked else ()
            drawing = control_path(stream, self.paths, *extra) if extra and role == "3" else b""
            title = stream.read(title_size) if title_size else b""
            if len(title) != title_size:
                raise ValueError("short picture title")
            label = run.decode()
            alt = label if picture and not picture_flags & 1 else ""
            self.tree.append(Node(int(parent), int(role), key, rect, kind, face, clip, wrap,
                                  label, spans, drawing, links, len(self.tree), projection, picture, title.decode(), alt, shortcuts, metrics, inset, code_font, code_line, colors, border, strong, tracking))
        self.read_paint(previous)
        if sum(map(bool, (self.picture_focus, self.link_focus, self.task_focus))) > 1:
            raise ValueError("multiple Markdown focus targets")
        self.prompt_indices = {n: i for i, n in enumerate(self.tree) if n.role == 5}
        self.layout = "".join(lines)
        self.tracks_tasks = any(n.kind in (20, 21, 22) for n in self.tree)
        self.picture_help = None
        self.tracks_images = any(n.picture for n in self.tree)
        self.tracks_titles = any(n.picture_title for n in self.tree)
        self.tracks_rows = any(op[1] == PUSH and op[-1] for op in self.commands)

    def markdown_reveal_lines(self, maps):
        """Replace final paragraph line limits by reply key. None removes a limit."""
        if len(maps) > 64:
            raise ValueError("too many reveal owners")
        packet = bytearray()
        for owner, lines in maps.items():
            if not isinstance(owner, str) or not 1 <= len(owner.encode()) <= 64:
                raise ValueError("invalid reveal owner")
            if lines is None:
                continue
            if type(lines) not in (int, float):
                raise ValueError("expected a line count")
            if abs(lines) > 3.4028234663852886e38 or not isfinite(lines):
                continue
            name = owner.encode()
            packet.extend(struct.pack("<If", len(name), max(0, lines)))
            packet.extend(name)
        self.send(136, value=packet)

    def markdown_code_wrap(self, maps):
        """Replace block overrides by reply key. A key is an index or (index, source)."""
        if len(maps) > 64:
            raise ValueError("too many code wrap owners")
        packet = bytearray(4)
        owners = 0
        for owner, overrides in maps.items():
            if not isinstance(owner, str) or not 1 <= len(owner.encode()) <= 64:
                raise ValueError("invalid code wrap owner")
            if not overrides:
                continue
            if len(overrides) > 8192:
                raise ValueError("too many code wrap overrides")
            owners += 1
            packet.extend(struct.pack("<II", len(owner.encode()), len(overrides)))
            packet.extend(owner.encode())
            records = {}
            total = len(packet)
            for key, enabled in overrides.items():
                index, source = key if isinstance(key, tuple) else (key, None)
                if type(index) is not int or not 0 <= index <= 0xffffffff or index in records:
                    raise ValueError("invalid or duplicate code index")
                if type(enabled) is not bool:
                    raise TypeError("code wrapping requires a boolean")
                if source is not None and (not isinstance(source, str) or len(source) > 65536):
                    raise ValueError("invalid code source")
                data = b"" if source is None else source.encode()
                total += 12 + len(data)
                if len(data) > 65536 or total > 524288:
                    raise ValueError("code wrap map too large")
                records[index] = (enabled, source is not None, data)
            for index, (enabled, match, data) in sorted(records.items()):
                packet.extend(struct.pack("<III", index, enabled, len(data)+int(match)))
                packet.extend(data)
        struct.pack_into("<I", packet, 0, owners)
        self.send(135, value=packet)

    def markdown_block_keys(self, maps, *, replace=None):
        """Replace all owner maps, optionally editing (pane, message, text) in the same frame."""
        if len(maps) > 64:
            raise ValueError("too many Markdown block key maps")
        packet = bytearray(struct.pack("<I", len(maps)))
        records = 0
        for owner, pairs in maps.items():
            if not isinstance(owner, str) or not 1 <= len(owner.encode()) <= 64:
                raise ValueError("invalid Markdown owner")
            start = len(packet)
            packet.extend(struct.pack("<II", len(owner.encode()), 0))
            packet.extend(owner.encode())
            count = 0
            for at, key in pairs:
                if (type(at) is not int or not 0 <= at <= 0xffffffff or not isinstance(key, str)
                        or len(key.encode()) > 256 or key == "~" or any(ord(c) < 32 or ord(c) == 127 for c in key)):
                    raise ValueError("invalid Markdown block key")
                count += 1
                records += 1
                data = key.encode()
                packet.extend(struct.pack("<II", at, len(data)))
                packet.extend(data)
                if records > 8192 or len(packet) > 524288:
                    raise ValueError("Markdown block key map too large")
            struct.pack_into("<I", packet, start + 4, count)
        if len(packet) > 524288:
            raise ValueError("Markdown block key map too large")
        pane = message = size = 0
        if replace is not None:
            pane, message, text = replace
            if (type(pane) is not int or not 1 <= pane <= 4 or type(message) is not int
                    or not 1 <= message <= 0xffffffff or not isinstance(text, str)
                    or len(text.encode()) > 65536):
                raise ValueError("invalid Markdown replacement")
            data = text.encode()
            packet.extend(data)
            size = len(data)
        self.send(134, pane, message, size, packet)

    def markdown_image(self, source, width=0, height=0, rgba=None, *, key=None):
        """Install decoded straight RGBA pixels for one source, or drop it by source alone."""
        if not isinstance(source, str) or not 1 <= len(source.encode()) <= 4096:
            raise ValueError("invalid Markdown image source")
        if key is not None and (not isinstance(key, str) or not 1 <= len(key.encode()) <= 256
                                or key == "~" or any(ord(c) < 32 or ord(c) == 127 for c in key)
                                or rgba is None):
            raise ValueError("invalid Markdown image key")
        slot = next((i for i, value in self.pictures.items() if value[0] == source), None)
        if rgba is None:
            if width or height:
                raise ValueError("missing image pixels")
            if slot is None:
                return False
            del self.pictures[slot]
            self.send(131, slot)
            return True
        if (type(width) is not int or type(height) is not int
                or not 1 <= width <= 16384 or not 1 <= height <= 16384
                or width * height > 4194304 or not isinstance(rgba, (bytes, bytearray))
                or len(rgba) != width * height * 4):
            raise ValueError("invalid RGBA dimensions or byte count")
        if slot is None:
            slot = next((i for i in range(1, 65) if i not in self.pictures), None)
        used = sum(len(value[3]) for i, value in self.pictures.items() if i != slot)
        if slot is None or used + len(rgba) > 64 * 1024 * 1024:
            raise ValueError("Markdown image cache full")
        pixels = bytearray()
        for offset in range(0, len(rgba), 1 << 20):
            chunk = rgba[offset:offset + (1 << 20)]
            self.request(132, 0, 0, 0, chunk)
            block = self.task.stdout.read(len(chunk))
            if len(block) != len(chunk):
                raise ValueError("short image conversion")
            pixels.extend(block)
        self.pictures[slot] = (source, width, height, pixels)
        key = key or ""
        self.send(131, slot | len(key.encode()) << 8, width, height, source + key)
        return True

    def task_style(self, *, size=16, radius=4, left=None, top=None, active="dot",
                   indent=32, nested=None, gap=4, colors=None, markers_outside=False):
        """Set Markdown list and checkbox style. Omitted options restore their defaults."""
        def dimension(value, optional=False):
            if optional and value is None:
                return 0
            if type(value) not in (int, float) or not 0 <= value <= 1024:
                raise ValueError("expected a finite dimension from 0 to 1024 points")
            result = round(value*64) + int(optional)
            if result > 65536:
                raise ValueError("explicit task offsets must be below 1024 points")
            return result

        if type(markers_outside) is not bool:
            raise ValueError("expected a boolean marker placement")
        bullets, numbers = (indent, indent) if nested is None else nested
        shape = ("dot", "dash", "ring").index(active)
        palette = (0,)*7 if colors is None else tuple(colors)
        if len(palette) != 7 or any(type(c) is not int or not 0 <= c <= 0xffffffff for c in palette):
            raise ValueError("expected seven packed RGBA task colors")
        data = struct.pack("<16I", dimension(size), dimension(left, True), dimension(top, True),
                           dimension(indent), dimension(bullets), dimension(numbers), dimension(gap),
                           dimension(radius), shape, *palette)
        self.request(121, int(colors is not None) | (markers_outside << 1), 0, 0, data)
        return self._style_response()

    def diff_style(self, *, text=None, hunk=None, added_text=None, removed_text=None,
                   added=None, removed=None, increased=False):
        """Set packed RGBA overrides and the contrast floor for diff rows."""
        if type(increased) is not bool:
            raise ValueError("expected a contrast flag")
        colors = (text, hunk, added_text, removed_text, added, removed)
        flags = int(increased) << 6
        for i, color in enumerate(colors):
            if color is not None:
                if type(color) is not int or not 0 <= color <= 0xffffffff:
                    raise ValueError("expected a packed RGBA color")
                flags |= 1 << i
        self.request(127, flags, 0, 0, struct.pack("<6I", *(v or 0 for v in colors)))
        return self._style_response()

    def table_font(self, size=14, weight=400, line_height=22.4, tracking=0):
        """Set table text size, body weight, absolute line height and tracking in points."""
        check_table_font(size, weight, line_height, tracking)
        payload = struct.pack("<fff", size, weight, line_height)
        if tracking:
            payload += struct.pack("<f", tracking)
        self.request(142, 0, 0, 0, payload)
        return self._style_response()

    def table_scroll_bar(self, thumb=None, thumb_hover=None):
        """Enable a horizontal table thumb with two packed RGBA colors, or disable it."""
        enabled = thumb is not None or thumb_hover is not None
        if enabled and any(type(v) is not int or not 0 <= v <= 0xffffffff for v in (thumb, thumb_hover)):
            raise ValueError("expected both table scroll bar colors or neither")
        self.request(147, int(enabled), thumb or 0, thumb_hover or 0, "")
        return self._style_response()

    def table_card(self, dark=True, *, layer=..., border=..., base=..., faint=...,
                   size=..., line_height=..., shadows=()):
        """Apply a neutral card or supply all resolved kit colors, text metrics and optional shadows."""
        if type(dark) is not bool:
            raise ValueError("expected a boolean table card theme")
        colors = layer, border, base, faint
        layers = pack_table_shadows(shadows)
        if not layers and all(v is ... for v in (*colors, size, line_height)):
            self.request(145, int(dark), 0, 0, b"")
        else:
            if any(type(v) is not int or not 0 <= v <= 0xffffffff for v in colors):
                raise ValueError("expected all four packed RGBA table card colors")
            check_table_font(size, 400, line_height, 0)
            payload = struct.pack("<4I2f", *colors, size, line_height) + layers
            self.request(145, 2, len(shadows), 0, payload)
        return self._style_response()

    def table_like(self, *, size, weight, line_height, tracking=0, cell_pad, row_height, rule, header_text):
        """Apply table typography, spacing, rule color and header text color together."""
        check_table_font(size, weight, line_height, tracking)
        if any(type(v) not in (int, float) or not 0 <= v <= 1024 for v in (cell_pad, row_height)):
            raise ValueError("expected table cell padding and row height from 0 to 1024 points")
        if any(type(v) is not int or not 0 <= v <= 0xffffffff for v in (rule, header_text)):
            raise ValueError("expected packed RGBA rule and header text colors")
        payload = struct.pack("<6fII", size, weight, line_height, tracking, cell_pad, row_height, rule, header_text)
        self.request(146, 0, 0, 0, payload)
        return self._style_response()

    def table_min_column(self, points=120):
        """Cap the minimum content width of a shrinking table column, in points."""
        if type(points) not in (int, float):
            raise ValueError("expected a numeric table column minimum")
        try:
            bits, = struct.unpack("<I", struct.pack("<f", points))
        except (OverflowError, struct.error) as exc:
            raise ValueError("table column minimum outside binary32 range") from exc
        self.request(141, 0, bits, 0, "")
        return self._style_response()

    def table_body(self, fill=None, radius=4, shadows=()):
        """Set a table body card with up to eight (x, y, blur, spread, rgba, inset) shadows."""
        if fill is not None and (type(fill) is not int or not 0 <= fill <= 0xffffffff):
            raise ValueError("expected a packed RGBA table body fill or None")
        if type(radius) not in (int, float) or not 0 <= radius <= 1024:
            raise ValueError("expected a table body radius from 0 to 1024 points")
        layers = pack_table_shadows(shadows)
        if fill is None and layers:
            raise ValueError("table shadows require a body fill")
        payload = struct.pack("<If", fill or 0, radius if fill is not None else 0) + layers
        self.request(144, int(fill is not None), len(shadows), 0, payload)
        return self._style_response()

    def table_frame(self, fill, ring, pad=2):
        """Set the table frame fill, inset ring and padding in points."""
        if any(type(v) is not int or not 0 <= v <= 0xffffffff for v in (fill, ring)):
            raise ValueError("expected packed RGBA table frame colors")
        if type(pad) not in (int, float) or not 0 <= pad <= 1024:
            raise ValueError("expected table frame padding from 0 to 1024 points")
        self.request(143, 0, 0, 0, struct.pack("<IIf", fill, ring, pad))
        return self._style_response()

    def table_outline(self, color=...):
        """Remove the border with None, set packed RGBA, or omit to restore the theme."""
        if color is ... or color is None:
            self.request(140, int(color is None), 0, 0, "")
        elif type(color) is int and 0 <= color <= 0xffffffff:
            self.request(140, 2, color, 0, "")
        else:
            raise ValueError("expected a packed RGBA color or None")
        return self._style_response()

    def table_colors(self, *, rules=None, header_rule=None, header_fill=None, header_text=None):
        """Replace horizontal rule and header colors. None restores inheritance."""
        colors = (rules, header_rule, header_fill, header_text)
        flags = 0
        for bit, color in enumerate(colors):
            if color is not None:
                if type(color) is not int or not 0 <= color <= 0xffffffff:
                    raise ValueError("expected a packed RGBA color or None")
                flags |= 1 << bit
        self.request(139, flags, 0, 0, struct.pack("<4I", *(v or 0 for v in colors)))
        return self._style_response()

    def table_header_weight(self, weight=None):
        """Set plain table header weight. None follows Markdown strong weight."""
        if weight is not None and (type(weight) not in (int, float) or not 1 <= weight <= 1000):
            raise ValueError("expected a header weight from 1 to 1000 or None")
        bits, = struct.unpack("<I", struct.pack("<f", weight or 0))
        self.request(138, 0, bits, 0, "")
        return self._style_response()

    def markdown_strong(self, *, weight=670, color=None):
        """Set the weight and optional packed RGBA ink for strong spans."""
        if type(weight) not in (int, float) or not 1 <= weight <= 1000:
            raise ValueError("expected a strong weight from 1 to 1000")
        if color is not None and (type(color) is not int or not 0 <= color <= 0xffffffff):
            raise ValueError("expected a packed RGBA color or None")
        bits, = struct.unpack("<I", struct.pack("<f", weight))
        self.request(137, int(color is not None), bits, color or 0, "")
        return self._style_response()

    def code_inks(self, *, text=None, plain=None, shell=None, inline_text=None, inline_bg=None,
                  forced_colors=False):
        """Set code colors, including independent inline text and background RGBA."""
        if type(forced_colors) is not bool:
            raise TypeError("expected a forced colors flag")
        if shell is not None and (type(shell) is not tuple or len(shell) != 3):
            raise ValueError("expected a shell fill, border and text tuple")
        values = (text, plain, *(shell or (None, None, None)), inline_text, inline_bg)
        for i, color in enumerate(values):
            if color is None and (i not in (2, 3, 4) or shell is None):
                continue
            if type(color) is not int or not 0 <= color <= 0xffffffff:
                raise ValueError("expected a packed RGBA color")
        flags = int(text is not None) | (int(plain is not None) << 1) | (int(shell is not None) << 2)
        flags |= (int(inline_text is not None) << 3) | (int(inline_bg is not None) << 4)
        flags |= int(forced_colors) << 5
        if flags < 8:
            values = values[:5]
        self.request(126, flags, 0, 0, struct.pack(f"<{len(values)}I", *(v or 0 for v in values)))
        return self._style_response()

    def code_colors(self, *, fill=None, border=None):
        """Override the code and diff card colors. None follows the palette."""
        for color in (fill, border):
            if color is not None and (type(color) is not int or not 0 <= color <= 0xffffffff):
                raise ValueError("expected a packed RGBA color or None")
        flags = int(fill is not None) | (int(border is not None) << 1)
        self.request(125, flags, 0, 0, struct.pack("<2I", fill or 0, border or 0))
        return self._style_response()

    def code_frame(self, *, x=12, y=12, radius=6):
        """Set horizontal and vertical code padding and the card radius in points."""
        values = (x, y, radius)
        if any(type(v) not in (int, float) or not 0 <= v <= 1024 for v in values):
            raise ValueError("expected a code frame dimension from 0 to 1024 points")
        self.request(124, 0, 0, 0, struct.pack("<3I", *(round(v*64) for v in values)))
        return self._style_response()

    def markdown_margins(self, **pairs):
        """Replace top and bottom margins in points. Omitted kinds revert to defaults."""
        names = ("paragraph", "h1", "h2", "h3", "h4", "image", "code", "table", "list", "quote", "rule")
        data = bytearray(88)
        mask = 0
        for name, pair in pairs.items():
            slot = names.index(name)
            top, bottom = pair
            for value in (top, bottom):
                if type(value) not in (int, float) or not 0 <= value <= 1024:
                    raise ValueError("expected a margin from 0 to 1024 points")
            mask |= 1 << slot
            struct.pack_into("<2I", data, 8*slot, round(top*64), round(bottom*64))
        self.request(123, mask, 0, 0, data)
        return self._style_response()

    def quote_style(self, *, width=2, pad=12, rule=None, text=None):
        """Set Markdown quote dimensions in points and optional packed RGBA colors."""
        for value in (width, pad):
            if type(value) not in (float, int) or not 0 <= value <= 1024:
                raise ValueError("expected a quote dimension from 0 to 1024 points")
        for color in (rule, text):
            if color is not None and (type(color) is not int or not 0 <= color <= 0xffffffff):
                raise ValueError("expected a packed RGBA color or None")
        data = struct.pack("<4I", round(width*64), round(pad*64), rule or 0, text or 0)
        self.request(122, int(rule is not None) | ((text is not None) << 1), 0, 0, data)
        return self._style_response()

    def _style_response(self):
        result = self.task.stdout.read(4)
        if result == struct.pack("<I", 2):
            return False
        if result != struct.pack("<I", 1):
            raise ValueError("invalid style response")
        self.receive()
        return True

    def task_event(self, action, on_task=None, x=0, y=0, *, read_only=False, on_link=None, on_image=None):
        """Route Markdown input. Links report their URL and thread ID, tasks report the source edit."""
        mode = DOCUMENT_ACTIONS.index(action)
        keyboard = on_link is not None and mode not in (1, 2)
        if keyboard and not callable(on_link):
            raise TypeError("on_link must be callable")
        tasks = not read_only and on_task is not None
        if on_image is not None and not callable(on_image):
            raise TypeError("on_image must be callable")
        images = on_image is not None and self.tracks_images
        if not tasks and not keyboard and not images:
            if not self.task_focus and self.link_focus is None and not self.picture_focus:
                return False
            mode = 0
        elif tasks and not callable(on_task):
            raise TypeError("on_task must be callable")
        if not all(isfinite(v) and abs(v) < 33554432 for v in (x, y)):
            raise ValueError("invalid task coordinate")
        if images:
            flags = mode | int(tasks) << 3 | int(keyboard) << 4
            self.request(133, flags, round(x*64) & 0xffffffff, round(y*64) & 0xffffffff, "")
        elif keyboard:
            self.request(130, mode, int(tasks), 0, "")
        else:
            self.request(120, mode, round(x*64) & 0xffffffff, round(y*64) & 0xffffffff, "")
        raw = self.task.stdout.read(16)
        if len(raw) != 16:
            raise ValueError("short task response")
        result, block, offset, focus = struct.unpack("<4I", raw)
        self.link_focus = None
        self.picture_focus = 0
        if result & 16:
            if (not images or focus or offset or not 0 < block < len(self.tree)
                    or not self.tree[block].picture or (result & ~4) not in (17, 18)
                    or mode == 0 or (result & 2 and mode not in (2, 5))):
                raise ValueError("invalid picture action")
            self.picture_focus = block
            result &= 7
        if result & 8:
            if (not keyboard or focus or not 0 < block < len(self.tree)
                    or not 1 <= offset <= len(self.tree[block].links)
                    or (result & ~4) != (10 if mode in (5, 6) else 9) or mode == 0):
                raise ValueError("invalid keyboard link response")
            self.link_focus = block, offset - 1
            result &= 7
        if result > 7 or focus >= len(self.tree) or (focus and self.tree[focus].kind != 18):
            raise ValueError("invalid task response")
        if result & 4:
            self.read_paint()
        self.task_focus = focus
        status = result & 3
        if self.picture_focus and status == 2:
            node = self.tree[block]
            on_image(node.picture[0], node.picture_alt, node)
        elif self.link_focus and status == 2:
            on_link(*self.tree[block].links[offset - 1][2:])
        elif status >= 2:
            if mode not in (2, 5) or not 0 < block < len(self.tree) or not focus or offset >= 65536:
                raise ValueError("invalid task activation")
            top = self.tree[block]
            owner = self.tree[self.tree[top.parent].parent]
            on_task(owner.key, top.key, offset, status == 3)
        return bool(status)

    def table_motion(self, point=None, elapsed_us=0, *, tasks=False):
        """Pass None to leave or Ellipsis to advance the current pointer."""
        if not (self.tracks_titles or self.color_tasks or self.entering_tasks or self.exiting_tasks or self.tracks_rows
                or self.tracks_bars
                or (self.tracks_tasks and (tasks or self._hover_tasks))):
            return False, False
        self._hover_tasks = tasks
        x = y = 0xffffffff
        if point is Ellipsis:
            x = 0xfffffffe
        elif point is not None:
            x, y = (round(v*64) for v in point)
            if min(x, y) < 0 or max(x, y) > 0x7fffffff:
                x = y = 0xffffffff
        self.request(128 if tasks else 118, min(0xffffffff, max(0, elapsed_us)), x, y, "")
        raw = self.task.stdout.read(4)
        status = int.from_bytes(raw, "little")
        if len(raw) != 4 or status > 15 or (status & 8 and not status & 1):
            raise ValueError("invalid motion response")
        if status & 4:
            raw = self.task.stdout.read(4)
            index = int.from_bytes(raw, "little")
            if len(raw) != 4 or index >= len(self.tree) or (index and not self.tree[index].picture_title):
                raise ValueError("invalid picture help target")
            self.picture_help = self.tree[index] if index else None
        if status & 8:
            # A geometry tick keeps node order. Remap any visible help
            # to its new position after replacing the tree.
            help_index = self.picture_help.ordinal if self.picture_help is not None else None
            self.receive()
            if help_index is not None and 0 <= help_index < len(self.tree) and self.tree[help_index].picture_title:
                self.picture_help = self.tree[help_index]
        elif status & 1:
            self.read_paint()
        return bool(status & 5), bool(status & 2)

    def reveal(self, top, extent, view):
        """Ask Rune for the vertical delta in logical points at scale one."""
        self.request(18, round(top * 64) + 2147483647, round(extent * 64), round(view * 64), "")
        return int(self.task.stdout.readline()) / 128

    def pointer_byte(self, x, y, offset):
        self.request(34, round(offset * 64), round(x * 64), round(y * 64), "")
        return int(self.task.stdout.readline(16))

    def viewport(self, pane):
        """Read an editor's offset and manual flag. Pane zero resets the view."""
        self.request(92, pane, 0, 0, "")
        raw = self.task.stdout.read(8)
        if len(raw) != 8:
            raise ValueError("short viewport status")
        offset, manual = struct.unpack("<II", raw)
        if offset > 2147483647 or manual > 1:
            raise ValueError("invalid viewport status")
        return offset / 64, bool(manual)

    def link_metrics(self, mode, node, data, size):
        if len(data) > 1048576:
            raise ValueError("Link measurements exceed the desktop buffer.")
        self.request(149, mode, node.ordinal if node else 0, int(bool(node and node.marked)), data)
        reply = self.task.stdout.read(size)
        if len(reply) != size:
            raise ValueError("Short link geometry response.")
        return reply

    def link_runs(self, node, hit, index, line):
        data = bytearray(struct.pack("<4I", hit, index, line.start_index, line.length))
        for run in line.runs:
            data.extend(struct.pack("<II", run.item.offset, run.item.length))
        count, space = struct.unpack("<II", self.link_metrics(1, node, data, 8))
        if not 1 <= count <= max(1, (len(data)-16)//8):
            raise ValueError("Invalid link run count.")
        raw = self.task.stdout.read(8*count)
        if len(raw) != 8*count:
            raise ValueError("Short link endpoints.")
        return struct.unpack(f"<{2*count}I", raw), space-1

    def link_motion(self, node=None, offset=0):
        """Return the hit index and ordered leave and enter flags from SlopLang."""
        if node is None and not self.hovering_link:
            return -1, 0
        if node is not None and (not 0 <= node.ordinal < len(self.tree) or self.tree[node.ordinal] is not node):
            node = None
        self.request(129, node.ordinal if node else 0xffffffff, offset,
                     int(bool(node and node.marked)), "")
        raw = self.task.stdout.read(4)
        if len(raw) != 4:
            raise ValueError("short link hover response")
        index, events = struct.unpack("<HH", raw)
        if (events > 3 or index > (len(node.links) if node else 0)
                or (events & 2 and not index) or (events == 1 and index)):
            raise ValueError("invalid link hover response")
        self.hovering_link = bool(index)
        return index - 1, events

    def text_hit(self, node, offset, trailing=0, *, marked=False):
        """Return the link index or prompt caret in this frame, or -1 on a miss."""
        i = node.ordinal
        if not 0 <= i < len(self.tree) or self.tree[i] is not node:
            return -1
        self.request(117 if marked else 115, i, offset, trailing, "")
        raw = self.task.stdout.read(4)
        if len(raw) != 4:
            raise ValueError("Short text hit response.")
        return int.from_bytes(raw, "little") - 1

    def fallback_field(self, node, height, caret, clip):
        index = self.prompt_indices[node]
        if caret is None:
            self.request(91, index, height, 0xffffffff, "")
            return node.rect[1] + int(self.task.stdout.readline(16)) / 128, None
        data = struct.pack("<3i4x4d", caret.x, caret.y, caret.height, *clip)
        self.request(91, index, height, 0, data)
        reply = self.task.stdout.read(40)
        if len(reply) != 40:
            raise ValueError("short viewport caret")
        top, x, y, width, height = struct.unpack("<5d", reply)
        return top, (x, y, width, height) if width and height else None

    def mixed_pane(self, pane, offset):
        """A second pane shares the same shaped layout without a caret."""
        self.request(90 if offset is None else 82, round((offset or 0) * 64), pane, 0, "")
        return mixed_geometry(self.task.stdout)

    def geometry(self, offset, size):
        """Read the visible part of the active editor in logical points."""
        units = round((offset or 0) * 64)
        self.request(95 if offset is None else 36, units, self.anchor, self.focus, "")
        stream = self.task.stdout
        header = stream.readline(384)
        if header == b"-1\n":
            self.request(96 if offset is None else 81, units, self.anchor, self.focus, "")
            return mixed_geometry(stream, include_marks=offset is None)
        values = tuple(map(int, header.split()))
        if not header.endswith(b"\n") or len(values) != 15:
            raise ValueError("Invalid desktop caret response.")
        count, total, height, view, scroll, reveal, active = values[:7]
        if not 0 < count <= min(746, total) or not 0 <= active < total or view <= 0 or height <= 0:
            raise ValueError("Invalid desktop line count.")
        lines = []
        for _ in range(count):
            row = stream.readline(320)
            cells = tuple(map(int, row.split()))
            if not row.endswith(b"\n") or len(cells) != 12:
                raise ValueError("Invalid desktop line response.")
            index, start, end, top, baseline, step = cells[:6]
            if not 0 <= start <= end <= size or not 0 <= index < total or step <= 0:
                raise ValueError("Invalid desktop line range.")
            if lines and lines[-1].end != start:
                raise ValueError("Discontinuous desktop lines.")
            lines.append(FieldLine(start, end, baseline / 64, tuple(v / 64 for v in cells[-4:])))
        return Geometry(height / 64, scroll / 64, reveal / 64, (top - index * step) / 64,
                        tuple(v / 64 for v in values[-4:]), tuple(lines),
                        underlines=composition_lines(stream) if offset is None else ())

    def paste_target(self, frame, size):
        if self.tree is not frame:
            return "changed"
        if size > 131072 or self.action(16, size)[0] != "fits":
            return "limit"
        return "fits"

    def clipboard_request(self, mode, text=""):
        self.request(150, mode, self.anchor, self.focus, text)
        raw = self.task.stdout.read(4)
        if len(raw) != 4:
            raise ValueError("Incomplete clipboard reply.")
        return int.from_bytes(raw, "little")

    def paste(self, frame, text):
        if self.tree is not frame:
            return "changed"
        if len(text) > 131072 or len(text.encode()) > 131072:
            return "limit"
        status = self.clipboard_request(2, text)
        if status > 3:
            raise ValueError("Invalid paste response.")
        if status == 1:
            self.receive()
        return ("empty", "inserted", "limit", "changed")[status]

    def selection(self, *, cut=False):
        size = self.clipboard_request(int(cut))
        if size > 262144 or (size and size != abs(self.anchor-self.focus)):
            raise ValueError("Invalid clipboard selection.")
        data = self.task.stdout.read(size)
        if len(data) != size:
            raise ValueError("Short clipboard selection.")
        return data.decode()

    def pointer_route(self, mode, x, y, fields=(), flags=0, *, managed=False):
        if not (isfinite(x) and isfinite(y) and max(abs(x), abs(y)) <= 33554432):
            raise ValueError("invalid pointer position")
        if len(fields) > 4:
            raise ValueError("too many painted prompts")
        body = bytearray(struct.pack("<dd", x, y))
        for index, offset, height, native, clip in fields:
            body.extend(struct.pack("<4I4d", index, round(offset * 64), round(height * 64), native, *clip))
        self.task.stdin.write(struct.pack("<5I", 93 if managed else 87, mode, flags, 0, len(body)) + body)
        self.task.stdin.flush()
        raw = self.task.stdout.read(16)
        if len(raw) != 16:
            raise ValueError("short pointer decision")
        code, arg, slot, extra = struct.unpack("<4I", raw)
        if code not in (0, 13, 17, 19, 20, 21, 38, 39, 63, 64, 75, 87):
            raise ValueError("invalid pointer decision")
        if code in (19, 20, 38, 39, 87):
            if not 1 <= slot <= len(fields) or extra > 1 or arg > 2147483647:
                raise ValueError("invalid prompt decision")
        elif code == 21:
            allowed = mode == 0 and ((extra == 3 and flags in (1, 3)) or (extra == 4 and flags in (2, 3)))
            if slot or (extra > 2 and not allowed):
                raise ValueError("invalid pointer cursor")
        elif slot or extra:
            raise ValueError("invalid pointer target")
        return code, arg, slot, extra

    def cursor(self, x, y, *, tasks=False, images=False):
        flags = int(tasks and self.tracks_tasks) | int(images and self.tracks_images) << 1
        return (None, "col-resize", "row-resize", "pointer", "zoom-in")[self.pointer_route(0, x, y, flags=flags)[3]]

    def divider(self, x, y):
        return self.cursor(x, y)

    def request(self, key, mods, x, y, value):
        binary = (key in (151, 149, 146, 144, 143, 142, 139, 136, 135, 134, 132, 99, 104, 105, 108, 109, 111,
                          121, 122, 123, 124, 125, 126, 127)
                  or (key in (91, 114, 145) and isinstance(value, (bytes, bytearray))))
        data = value if binary else value.encode()
        if 21 <= key <= 24:
            if not -65536 <= x <= 65536 or not -65536 <= y <= 65536:
                raise ValueError("divider coordinate outside supported range")
            x, y = x & 0xffffffff, y & 0xffffffff
        self.task.stdin.write(struct.pack("<5I", key, mods, x, y, len(data)) + data)
        self.task.stdin.flush()

    def send(self, key, mods=0, x=0, y=0, value=""):
        self.request(key, mods, x, y, value)
        self.receive()

    def table_bar_pointer(self, action, x=0, y=0):
        """Route thumb gestures in logical points, including captured motion outside the viewport."""
        mode = ("press", "move", "release", "cancel").index(action) + 1
        if any(type(v) not in (int, float) or not -33554432 <= v < 33554432 for v in (x, y)):
            raise ValueError("invalid table scroll bar coordinates")
        a, b = round(x * 64), round(y * 64)
        if max(a, b) >= 1 << 31:
            raise ValueError("table scroll bar coordinate exceeds signed range")
        self.request(148, mode, a & 0xffffffff, b & 0xffffffff, "")
        raw = self.task.stdout.read(4)
        status = int.from_bytes(raw, "little")
        if len(raw) != 4 or status > 2:
            raise ValueError("invalid table scroll bar response")
        if status == 1:
            self.receive()
        return bool(status)

    def table_scroll(self, x, y, dx):
        """Send a horizontal wheel delta in points. Positive moves content right."""
        if not all(isfinite(v) and abs(v) < 33554432 for v in (x, y, dx)):
            raise ValueError("invalid table wheel coordinates")
        if min(x, y) < 0 or not dx:
            return False
        delta = round(dx*64)
        if delta >= 1 << 31:
            raise ValueError("horizontal scroll exceeds signed range")
        self.request(119, delta & 0xffffffff, round(x*64), round(y*64), "")
        status = self.task.stdout.read(4)
        if status == bytes(4):
            return False
        if status != struct.pack("<I", 1):
            raise ValueError("invalid horizontal scroll response")
        self.receive()
        return True

    def markdown_dialect(self, *, html_as_text=False, hard_breaks=False, autolink=True,
                         autolink_code=False, math_allow_suffix=False, missing_image="glyph",
                         stream_tables=False, streaming_motion=True, table_growth=False, windowed_cards=False,
                         windowed_rows=False,
                         table_tabular_figures=True,
                         table_widest_first=False, table_full_width=False, table_column_rules=None,
                         table_flush_left=False, table_column_align=True,
                         table_cell_padding=(10, 6), table_header_pad=None, table_row_hover=None,
                         scroll_wide=False, table_fade=None, table_text_width=None,
                         prose_width=None, prose_center=False, dir_tentative=None, wrap_anywhere=False,
                         wrap_code=False, wide_fade=None, shortcut_keycaps=True, inline_code_pad=3.5,
                         inline_code_font=(0.9, 400)):
        options = html_as_text, hard_breaks, autolink, autolink_code, math_allow_suffix
        if any(type(value) is not bool for value in (*options, stream_tables, streaming_motion, table_growth, windowed_cards, windowed_rows, table_tabular_figures,
                                                     table_widest_first, table_full_width,
                                                     table_flush_left, table_column_align, scroll_wide, prose_center, wrap_anywhere, wrap_code, shortcut_keycaps)):
            raise TypeError("Markdown options must be booleans")
        flags = sum(int(value) << bit for bit, value in enumerate(options)) ^ 4
        flags |= ("glyph", "alt_text", "hidden").index(missing_image) << 5
        flags |= (None, "ltr", "rtl").index(dir_tentative) << 16
        flags |= int(not shortcut_keycaps) << 20
        flags |= int(not streaming_motion) << 21
        flags |= int(table_growth) << 22
        flags |= int(windowed_cards) << 23
        flags |= int(windowed_rows) << 24
        flags |= int(wrap_anywhere) << 18 | int(wrap_code) << 19
        flags |= int(stream_tables) << 7 | int(not table_tabular_figures) << 8
        flags |= int(table_widest_first) << 9 | int(table_full_width) << 10
        flags |= int(table_flush_left) << 12 | int(not table_column_align) << 13
        if table_column_rules is not None:
            if type(table_column_rules) is not int or not 0 <= table_column_rules <= 0xffffffff:
                raise ValueError("table_column_rules must be a packed RGBA color or None")
            flags |= 1 << 11
        header = table_cell_padding if table_header_pad is None else table_header_pad
        for pair in (table_cell_padding, header):
            if (not isinstance(pair, (tuple, list)) or len(pair) != 2
                    or any(type(n) not in (int, float) for n in pair)):
                raise TypeError("table padding must be a pair of point values")
        padding = struct.pack("<4f", *table_cell_padding, *header)
        if table_row_hover is not None:
            if type(table_row_hover) is not int or not 0 <= table_row_hover <= 0xffffffff:
                raise ValueError("table_row_hover must be a packed RGBA color or None")
            padding += struct.pack("<I", table_row_hover)
        flags |= int(scroll_wide) << 14
        fade = 0
        if table_fade is not None:
            if not scroll_wide or type(table_fade) not in (int, float) or not 0 <= table_fade <= 65504:
                raise ValueError("table_fade requires wide scrolling and 0 to 65504 points")
            fade = 1 + round(table_fade*64)
        measure = 0
        if prose_width is not None:
            if type(prose_width) not in (int, float):
                raise TypeError("prose_width must be numeric")
            if prose_width > 0 and isfinite(prose_width):
                if not .001 <= prose_width <= 65504:
                    raise ValueError("positive prose_width must be .001 to 65504 points")
                measure = 2*round(prose_width*1000) + int(prose_center)
        if table_text_width is not None:
            if (not scroll_wide or type(table_text_width) not in (int, float)
                    or not .001 <= table_text_width <= 65504):
                raise ValueError("table_text_width requires wide scrolling and .001 to 65504 points")
        if type(inline_code_pad) not in (int, float):
            raise TypeError("inline_code_pad must be numeric")
        if inline_code_pad <= 0 or not isfinite(inline_code_pad):
            inline_code_pad = 0
        if inline_code_pad > 65504:
            raise ValueError("inline_code_pad exceeds the desktop coordinate range")
        font = inline_font_pair(inline_code_font)
        custom_font = font != (0.9, 400)
        if (inline_code_pad != 3.5 or custom_font) and wide_fade is None:
            wide_fade = 12
        if wide_fade is not None:
            if type(wide_fade) not in (int, float):
                raise TypeError("wide_fade must be numeric")
            if not 0 < wide_fade <= 3.4028234663852886e38:
                wide_fade = 0
        if table_text_width is not None or measure or wide_fade is not None:
            if table_row_hover is None:
                padding += bytes(4)
            padding += struct.pack("<I", 2*round((table_text_width or 0)*1000) + int(table_row_hover is not None))
            if measure or wide_fade is not None:
                padding += struct.pack("<I", measure)
            if wide_fade is not None:
                padding += struct.pack("<f", wide_fade)
        if inline_code_pad != 3.5 or custom_font:
            padding += struct.pack("<f", inline_code_pad)
        if custom_font:
            padding += struct.pack("<ff", *font)
        self.request(114, flags, table_column_rules or 0, fade, padding)
        status = self.task.stdout.read(4)
        if status == struct.pack("<I", 2):
            return False
        if status != struct.pack("<I", 1):
            raise ValueError("Markdown dialect change failed")
        self.receive()
        return True

    def action(self, shortcut=0, x=0, y=0):
        self.request(27, shortcut, x, y, "")
        response = self.task.stdout.readline(512)
        if not response.endswith(b"\n"):
            raise ValueError("Incomplete workspace command.")
        action, *args = response.decode("ascii").split()
        return action, tuple(map(int, args))

    def saved_calls(self, slot, turn):
        self.request(85, slot, 0, 0, turn)
        response = self.task.stdout.readline(512)
        if not response.endswith(b"\n"):
            raise ValueError("Incomplete activity request.")
        action, *args = response.split()
        if action == b"reply-tools" and len(args) == 4:
            return tuple(map(int, args))
        return None

    def install_calls(self, data):
        if not 80 <= len(data) <= 132688:
            raise ValueError("Invalid tool list size.")
        self.task.stdin.write(struct.pack("<5I", 83, 0, 0, 0, len(data)) + data)
        self.task.stdin.flush()
        if self.task.stdout.read(4) != bytes((1, 0, 0, 0)):
            raise ValueError("Tool history changed. Refresh the workspace and try again.")
        self.receive()

    def handover(self):
        self.request(28, 1, 0, 0, "")
        return self._block(40, 262296) + self._block(8, 4208744)

    def measured_rows(self):
        self.request(28, 2, 0, 0, "")
        data = self._block(8, 1048576)
        return data if len(data) > 8 else None

    def _block(self, minimum, maximum):
        prefix = self.task.stdout.read(4)
        size = int.from_bytes(prefix, "little")
        if len(prefix) != 4 or not minimum <= size <= maximum:
            raise ValueError("Invalid editor state size.")
        data = prefix + self.task.stdout.read(size - 4)
        if len(data) != size:
            raise ValueError("Incomplete editor state.")
        return data

    def editors(self, slot=0):
        self.request(30, slot, 0, 0, "")
        prefix = self.task.stdout.read(4)
        size = int.from_bytes(prefix, "little")
        if len(prefix) != 4 or not 2 <= size <= 262786:
            raise ValueError("Invalid private editor size.")
        data = self.task.stdout.read(size)
        if len(data) != size:
            raise ValueError("Incomplete private editor data.")
        return data

    def change_editor(self, before, text):
        old, new = before.text.encode(), text.encode()
        if max(len(old), len(new)) > 262144:
            return False
        try:
            header = struct.pack("<3q4I", before.project, before.thread, before.parent,
                                 before.pane, before.anchor, before.caret, len(old))
        except struct.error:
            return False
        self.request(105, 0, 0, 0, header + old + new)
        status = self.task.stdout.read(1)
        if status == b"\x02":
            self.receive()
        elif status not in (b"\x00", b"\x01"):
            raise ValueError("Incomplete delivery edit response.")
        return status != b"\x00"

    def restore_editors(self, block):
        self.request(104, 0, 0, 0, block)
        reply = self.task.stdout.readline(128)
        if reply != b"ok\n":
            raise ValueError(reply.decode(errors="replace").strip() or "Private recovery interrupted.")
        self.receive()

    def record(self, row=0):
        self.request(33, row, 0, 0, "")
        version_size = 0 if row == 0 or row >= 18 or self.tree[0].key == "sent" else 32
        maximum = 1048576 if row >= 19 else 262144
        return self.read_record(maximum, version_size)

    def read_record(self, maximum, version_size=None):
        header = self.task.stdout.readline(64)
        if not header.endswith(b"\n"):
            raise ValueError("Incomplete draft header.")
        version, size = header.rsplit(b" ", 1)
        n = int(size)
        if (version_size is not None and len(version) != version_size) or not 0 <= n <= maximum:
            raise ValueError("Invalid draft record.")
        body = self.task.stdout.read(n)
        if len(body) != n:
            raise ValueError("Incomplete draft text.")
        return version.decode("ascii"), body


@contextmanager
def deadline(task):
    timer = Timer(15, task.kill)
    timer.start()
    try:
        yield
    finally:
        timer.cancel()


@contextmanager
def connect(scene, *, preview=None, state=None, measured=None):
    with scene_file(scene, preview) as (path, handles):
        mode = "--live" if state is None else "--resume"
        if state is not None:
            end = int.from_bytes(state[:4], "little")
            if not 40 <= end <= min(len(state), 262296):
                raise ValueError("Invalid workspace handover size.")
            if end < len(state):
                size = int.from_bytes(state[end:end+4], "little")
                if not 8 <= size <= 4208744 or end + size != len(state):
                    raise ValueError("Invalid editor history size.")
                mode = "--resume-edits"
        if measured is not None:
            if (mode != "--resume-edits" or not 8 <= len(measured) <= 1048576
                    or int.from_bytes(measured[:4], "little") != len(measured)):
                raise ValueError("Invalid measured history.")
            mode = "--resume-measured"
        cmd = [HERE / "build/desktop", path, mode]
        child = subprocess.Popen(cmd, stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                                 stderr=subprocess.PIPE, pass_fds=handles)
    with child as task:
        try:
            with deadline(task):
                if state is not None:
                    task.stdin.write(state)
                    if measured is not None:
                        task.stdin.write(measured)
                    task.stdin.flush()
                try:
                    window = Window(task)
                    window.scene = scene
                except ValueError as error:
                    task.kill()
                    reason = task.stderr.read().decode(errors="replace").strip()
                    raise ValueError(reason or str(error)) from error
            yield window
        finally:
            task.stdin.close()
            task.stdout.close()
            try:
                task.wait(timeout=3)
            except subprocess.TimeoutExpired:
                task.kill()
                task.wait()
                raise
        if task.returncode:
            raise subprocess.CalledProcessError(task.returncode, cmd)


@contextmanager
def staged_change(scene, args, body=None):
    """Keep the lock only until a complete replacement frame has loaded."""
    if not isinstance(scene, Workspace) or not scene.editable:
        raise ValueError("This snapshot is read-only.")
    if not args or (args[0] in (7, 10)) != (body is not None):
        raise ValueError("Unexpected or missing message text.")
    if body is not None and len(body) > 2097152:
        raise ValueError("Message exceeds 2 MiB.")
    cmd = [HERE / "build/store", scene.directory, "pane-change", *map(str, args)]
    with subprocess.Popen(cmd, stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                          stderr=subprocess.PIPE) as task, deadline(task):
        try:
            if body is not None:
                task.stdin.write(struct.pack("<I", len(body)) + body)
                task.stdin.flush()
            prefix = task.stdout.read(4)
            if len(prefix) != 4:
                reason = task.stderr.read().decode(errors="replace").strip()
                raise ValueError(reason or "Workspace busy. Try again.")
            size = int.from_bytes(prefix, "little")
            if not 0 < size < 1048576:
                raise ValueError("Invalid workspace preview.")
            preview = task.stdout.read(size)
            if len(preview) != size:
                raise ValueError("Incomplete workspace preview.")
            yield preview
            task.stdin.write(b"\1")
            task.stdin.flush()
            if task.wait(timeout=15):
                reason = task.stderr.read().decode(errors="replace").strip()
                raise ValueError(reason or "Save interrupted. Reload to check the workspace.")
        finally:
            if task.poll() is None:
                task.kill()


class Display:
    """A renderer with its own lifetime. Keep the old one until commit succeeds."""

    def __init__(self, scene, state=None, args=None, recovery=None, *, page=None, body=None, measured=None):
        with ExitStack() as cleanup:
            with ExitStack() as transaction:
                preview = page
                if args is not None:
                    preview = transaction.enter_context(staged_change(scene, args, body))
                self.window = cleanup.enter_context(connect(scene, preview=preview, state=state, measured=measured))
                if recovery is not None:
                    recovery.restore(self.window)
            self._cleanup = cleanup.pop_all()

    def close(self):
        self._cleanup.close()
