"""Inspect the non-speaking local region on a desktop isolated by a private display socket."""
from pathlib import Path
from struct import unpack
from unittest.mock import patch
import os
import select as poll
import subprocess
import sys
import tempfile

from private_window_test import Window
import citation_window_test as cite

LABEL = b"Quote added to draft"
MARK = "\u200b".encode()


def instrument(source):
    replacements = [
        ("  var ax_revision;", "  var ax_revision;\n  var ax_updates;\n  buf ax_probe[16];"),
        ("    ax_length=n_;", "    ax_updates=ax_updates+1;\n    ax_length=n_;"),
        ("    if sent_==1 { ax_frame(); }", """    if sent_==1 {
      ax_frame();
      store32(ax_probe,0,ax_updates); store32(ax_probe,4,ax_revision);
      store32(ax_probe,8,ax_priority); store32(ax_probe,12,ax_length);
      write(1,ax_probe,0,16);
      if ax_length>0 { write(1,ax_label,0,ax_length); }
    }"""),
    ]
    for original, probe in replacements:
        assert source.count(original) == 1
        source = source.replace(original, probe)
    return source


def exact(w, size):
    data = bytearray()
    while len(data) < size:
        assert poll.select([w.child.stdout], [], [], 5)[0], "missing observation"
        more = os.read(w.child.stdout.fileno(), size - len(data))
        assert more
        data.extend(more)
    return bytes(data)


def observe(self):
    data = original_frame(self)
    updates, revision, priority, size = unpack("<4I", exact(self, 16))
    assert size <= 4099
    self.observation = (updates, revision, priority, exact(self, size))
    if not hasattr(self, "history"):
        self.history = []
    self.history.append(self.observation)
    return data


original_frame = Window.frame


def verify(w, count):
    label = LABEL + (MARK if count % 2 == 0 else b"") if count else b""
    expected = (count, count, int(count > 0), label)
    assert expected == w.observation, ("region", expected, w.observation)


def action(app, root, name):
    db, args = cite.setup(app, root)
    with cite.window(app, root, None, args=args, size=cite.SIZE) as w:
        cite.bind(w)
        cite.mouse(w)
        w.key(30)
        verify(w, 0)
        count = 0
        repeats = {"repeat": 3, "limit": 17}.get(name, 1)
        for iteration in range(repeats):
            start = len(w.history)
            cite.select(w)
            assert all(row[0] == count for row in w.history[start:]), "selection announcement"
            if name in ("enter", "space", "cancel"):
                w.key(15)
                verify(w, count)
                w.key({"enter": 28, "space": 57, "cancel": 1}[name])
            else:
                cite.click(w, 466, 177)
            if name not in ("cancel", "refusal") and iteration < 16:
                count += 1
            verify(w, count)
        if name == "source":
            cite.click(w, 485, 717)
            verify(w, count)
            w.key(1)
        if name == "undo":
            w.key(44, 4)
            verify(w, count)
            w.key(44, 5)
        if name == "remove":
            cite.click(w, 1180, 717)
        verify(w, count)
        for code in (105, 106, 105, 106):
            w.key(code)
            verify(w, count)
        frames = len(w.history)
        w.close()
    wanted = cite.PREFIX * (0 if name == "remove" else count) + b"a"
    actual = cite.saved(app, db, args).split(b"\n", 3)[-1]
    assert actual == wanted, ("saved draft", len(actual), len(wanted))
    with cite.window(app, root, None, args=args, size=cite.SIZE) as reopened:
        verify(reopened, 0)
        reopened.key(105)
        verify(reopened, 0)
        reopened.close()
    print("PASS live", name, "updates", count, "frames", frames, "reopen 0", flush=True)


def check(app, cases):
    with patch.object(Window, "frame", observe):
        for name in cases:
            with tempfile.TemporaryDirectory() as folder:
                action(app, Path(folder), name)


CASES = ("source", "enter", "space", "cancel", "undo", "remove", "repeat", "limit")


def probe(app, folder):
    import build
    from shutil import copy2

    tree = Path(os.environ["KERN_TREE"])
    compiler = tree / "kern-cross"
    if not compiler.is_file():
        compiler = tree / "slop-cross"
    out = folder / app.name
    wrapped = app.with_name(app.name + ".arm")
    original = wrapped if wrapped.is_file() else app
    with original.open("rb") as binary:
        header = binary.read(20)
    assert header[:6] == b"\x7fELF\x02\x01"
    machine = int.from_bytes(header[18:20], "little")
    assert machine in (62, 183)
    arm = machine == 183
    args = ["--target", "aarch64"] if arm else []
    image = folder / (app.name + ".arm") if arm else out
    source = build.source()
    path = folder / "live.kn"
    for code in (source, instrument(source)):
        path.write_text(code)
        subprocess.run([compiler, "build", path, "--io", "--spawn", "--opt", "--include", tree,
                        *args, "-o", image], timeout=90, check=True)
        if code == source:
            assert image.read_bytes() == original.read_bytes(), "desktop mismatch"
    for name in app.parent.iterdir():
        if name.is_file() and name.name not in (app.name, image.name, path.name):
            copy2(name, folder / name.name)
    if arm:
        from shlex import quote
        from shutil import which
        emulator = which("qemu-aarch64-static")
        assert emulator
        out.write_text('#!/bin/sh\nexec ' + quote(emulator) + ' -0 "$0" ' + quote(str(image)) + ' "$@"\n')
        out.chmod(0o700)
    return out


if __name__ == "__main__":
    with tempfile.TemporaryDirectory() as work:
        check(probe(Path(sys.argv[1]).resolve(), Path(work)), sys.argv[2:] or CASES)
