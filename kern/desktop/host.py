"""Pipe adapter for a single long-lived Kern desktop task."""
from contextlib import ExitStack, contextmanager
from collections.abc import Callable
from dataclasses import dataclass, field
from math import isfinite
import fcntl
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


KEY_EVENT = struct.Struct("<II12BH5B")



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
        self.receive()

    def receive(self):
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
            kind, face, clip, wrap, size = map(int, stream.readline().split())
            if not 0 <= size <= (2097152 if role == "2" else 1048576):
                raise ValueError("bad desktop run length")
            rect = tuple(int(v) / 64 for v in (x, y, w, h))
            run = stream.read(size)
            if len(run) != size:
                raise ValueError("short desktop run")
            self.tree.append(Node(int(parent), int(role), key, rect, kind, face, clip, wrap, run.decode()))
        self.layout = "".join(lines)
        self.prompt_indices = {n: i for i, n in enumerate(self.tree) if n.role == 5}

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

    def text_hit(self, node, offset, trailing=0):
        """Return the prompt caret in this frame, or -1 on a miss."""
        i = self.prompt_indices.get(node, -1)
        if not 0 <= i < len(self.tree) or self.tree[i] is not node:
            return -1
        self.request(115, i, offset, trailing, "")
        raw = self.task.stdout.read(4)
        if len(raw) != 4:
            raise ValueError("Short text hit response.")
        return int.from_bytes(raw, "little") - 1

    def fallback_origin(self, node, height, middle):
        self.request(91, self.prompt_indices[node], height, middle, "")
        return int(self.task.stdout.readline(16)) / 128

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
            if slot or extra > 2:
                raise ValueError("invalid pointer cursor")
        elif slot or extra:
            raise ValueError("invalid pointer target")
        return code, arg, slot, extra

    def divider(self, x, y):
        return (None, "col-resize", "row-resize")[self.pointer_route(0, x, y)[3]]

    def request(self, key, mods, x, y, value):
        data = value if key in (99, 104, 105, 108, 109, 111, 151) else value.encode()
        if 21 <= key <= 24:
            if not -65536 <= x <= 65536 or not -65536 <= y <= 65536:
                raise ValueError("divider coordinate outside supported range")
            x, y = x & 0xffffffff, y & 0xffffffff
        self.task.stdin.write(struct.pack("<5I", key, mods, x, y, len(data)) + data)
        self.task.stdin.flush()

    def send(self, key, mods=0, x=0, y=0, value=""):
        self.request(key, mods, x, y, value)
        self.receive()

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
