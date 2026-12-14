"""Pipe adapter for a single long-lived Kern desktop task."""
from contextlib import contextmanager
from dataclasses import dataclass
from pathlib import Path
import struct
import subprocess

HERE = Path(__file__).resolve().parent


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


class Window:
    def __init__(self, task):
        self.task = task
        self.receive()

    def receive(self):
        stream = self.task.stdout
        count, self.active, self.anchor, self.focus, *self.scroll = map(int, stream.readline().split())
        if not 1 <= count <= 4096:
            raise ValueError("bad desktop tree size")
        self.tree = []
        lines = []
        for _ in range(count):
            line = stream.readline().decode()
            lines.append(line)
            parent, role, key, x, y, w, h, _ = line.rstrip("\n").split("\t")
            kind, face, clip, wrap, size = map(int, stream.readline().split())
            if not 0 <= size <= 1048576:
                raise ValueError("bad desktop run length")
            rect = tuple(int(v) / 64 for v in (x, y, w, h))
            run = stream.read(size)
            if len(run) != size:
                raise ValueError("short desktop run")
            self.tree.append(Node(int(parent), int(role), key, rect, kind, face, clip, wrap, run.decode()))
        self.layout = "".join(lines)

    def reveal(self, top, extent, view):
        """Ask Rune for the vertical delta in logical points at scale one."""
        self.request(18, round(top * 64) + 2147483647, round(extent * 64), round(view * 64), "")
        return int(self.task.stdout.readline()) / 128

    def divider(self, x, y):
        for n in reversed(self.tree):
            if n.role == 4:
                left, top, w, h = n.rect
                if left <= x < left + w and top <= y < top + h:
                    return "row-resize" if n.key == "rows" else "col-resize"
        return None

    def request(self, key, mods, x, y, value):
        data = value.encode()
        if 21 <= key <= 24:
            if not -65536 <= x <= 65536 or not -65536 <= y <= 65536:
                raise ValueError("divider coordinate outside supported range")
            x, y = x & 0xffffffff, y & 0xffffffff
        self.task.stdin.write(struct.pack("<5I", key, mods, x, y, len(data)) + data)
        self.task.stdin.flush()

    def send(self, key, mods=0, x=0, y=0, value=""):
        self.request(key, mods, x, y, value)
        self.receive()


@contextmanager
def connect(scene):
    state = scene if isinstance(scene, Path) else HERE / "reference" / f"{scene}.kn"
    cmd = [HERE / "build/desktop", state, "--live"]
    with subprocess.Popen(cmd, stdin=subprocess.PIPE, stdout=subprocess.PIPE) as task:
        try:
            yield Window(task)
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
