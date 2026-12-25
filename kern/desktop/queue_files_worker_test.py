"""Offline desktop attachment queue checks. Pass the path to p3-metal."""
import os
from pathlib import Path
import re
import select
import struct
import subprocess
import sys
import tempfile
import time

from send_window_test import fixture, messages

DEFAULT = b"Review the attached files."
U32 = struct.Struct("<I")


class Worker:
    def __init__(self, program, root):
        self.program = program
        self.root = root
        self.db, args = fixture(program, root)
        self.private = args[3]
        self.private.mkdir(mode=0o700)
        self.scope = self.store("workspace-id").decode().strip()
        self.draft = self.private / f"{self.scope}.desktop.1.files.61.ktb"
        self.digest = self.add("hello.txt", b"good")
        self.queued = self.private / f"{self.scope}.desktop.1.queued.61.{self.digest.decode()}.ktb"
        self.start()

    def store(self, *args, data=b""):
        return subprocess.run([self.program.with_name("store"), self.db, *map(str, args)],
                              input=data, stdout=subprocess.PIPE, check=True, timeout=20).stdout

    def add(self, name, contents, previous=bytes(64)):
        path = self.root / name
        path.write_bytes(contents)
        reply = self.store("desktop-pick-local", 61, 3, 1, self.scope, self.private, 1,
                           data=bytes(4)+previous+os.fsencode(path))
        assert len(reply) == U32.unpack_from(reply, 4)[0]
        return reply[12:76]

    def start(self):
        self.proc = subprocess.Popen([self.program.with_name("send"), self.db, self.private,
                                      self.scope, "1"], stdin=subprocess.PIPE, stdout=subprocess.PIPE)

    def close(self):
        self.proc.stdin.close()
        self.proc.stdout.close()
        try:
            status = self.proc.wait(timeout=12)
        except subprocess.TimeoutExpired:
            self.proc.kill()
            self.proc.wait()
            raise
        assert status == 0, status

    def read(self, size):
        data = bytearray()
        end = time.monotonic()+20
        while len(data) < size:
            assert select.select([self.proc.stdout], [], [], max(0, end-time.monotonic()))[0], "timeout"
            piece = os.read(self.proc.stdout.fileno(), size-len(data))
            assert piece, ("EOF", self.proc.poll())
            data.extend(piece)
        return bytes(data)

    def write(self, body):
        self.proc.stdin.write(b"\x01"+body)
        self.proc.stdin.flush()

    def expect(self, code):
        for _ in range(1024):
            pair = self.read(2)
            if pair in (b"\x01P", b"\x01B"):
                size, = U32.unpack(self.read(4))
                assert 1 <= size <= 4090
                self.read(size)
                continue
            assert pair == b"\x01"+code, (pair, code)
            return
        raise AssertionError("unbounded preview stream")

    def open_row(self, mode=b"S"):
        text = b"hello" if mode == b"S" else b""
        exe = os.fsencode(self.program.with_name("local-echo"))
        self.write(mode+struct.pack("<QQIII", 61, 3, 6, len(exe), len(text))+b"Claude"+exe+text)
        if mode == b"S":
            self.expect(b"H")
            self.release()
            return self.accepted()

    def release(self):
        self.expect(b"R")
        self.write(b"\x01")

    def accepted(self):
        self.expect(b"A")
        thread, key = struct.unpack_from("<QQ", self.read(48))
        assert thread == 61 and key > 0
        return key

    def command(self, code, index=0, *, stale=False):
        key = self.token if code in (89, 96, 97) else self.version
        self.write(struct.pack("<BQB", code, key+int(stale), index))

    def push(self, key, data, digest=None, *, action=None, final=True, pos=0):
        code = action or (71 if digest else 81)
        extra = U32.pack(1)+digest if digest and not pos else b""
        self.write(struct.pack("<BQII", code, key, pos, len(data)+4096*final)+extra+data)

    def panel(self, action, counts, *, text=None):
        self.expect(b"Q")
        header = self.read(18)
        assert header[0] == action and header[2] == len(counts)-1, (header, action, counts)
        size, self.token = struct.unpack_from("<IQ", header, 6)
        assert 16 <= size <= 5092
        thread, self.version = struct.unpack_from("<QQ", self.read(size))
        assert thread == 61 and header[5] == int(any(counts))
        if header[5]:
            assert self.read(10) == bytes(counts).ljust(10, b"\0")
        if text is not None:
            assert U32.unpack(self.read(4))[0] == len(text) and self.read(len(text)) == text
        if action == 6:
            assert self.draft.exists() and self.queued.exists()

    def restart(self):
        self.close()
        self.start()
        self.open_row(b"I")


def transfers(w):
    key = w.open_row()
    for text, digest in ((b"bad", b"a"*64), (b"/brain abc", w.digest)):
        w.push(key, text, digest)
        w.expect(b"X")
    w.push(key, b"abc", w.digest, final=False)
    w.expect(b"V")
    w.push(key, b"abc", pos=3)
    w.expect(b"X")
    assert w.draft.exists() and not w.queued.exists()
    print("PASS bad digest, local command and mixed fragment refusal")

    w.push(key, b"", w.digest)
    w.panel(1, [0, 1])
    assert not w.draft.exists() and w.queued.exists()
    w.panel(3, [1])
    w.command(89)
    w.panel(4, [0, 1])
    w.restart()
    w.panel(4, [0, 1])
    w.command(98)
    w.panel(7, [0, 1], text=DEFAULT)
    w.push(w.version, b"", action=100)
    w.expect(b"X")
    print("PASS file-only admission, held owner, park, restart and blank edit rejection")

    for code, stale in ((99, False), (95, True)):
        w.command(94)
        w.panel(6, [0, 1], text=b"")
        w.command(code, stale=stale)
        if stale:
            w.expect(b"X")
        else:
            w.panel(5, [0, 1])
        assert not w.draft.exists() and w.queued.exists()
    w.command(94)
    w.panel(6, [0, 1], text=b"")
    w.add("new.txt", b"new", w.digest)
    replacement = w.draft.read_bytes()
    w.command(95)
    w.expect(b"X")
    assert w.draft.read_bytes() == replacement and w.queued.exists()
    w.draft.rename(w.root/"kept.ktb")
    w.command(94)
    w.panel(6, [0, 1], text=b"")
    w.command(95)
    w.expect(b"2")
    assert w.draft.exists() and not w.queued.exists()
    print("PASS aborted, stale, replaced and successful withdrawal with exact empty text")

    w.push(w.open_row(), b"new", w.digest)
    w.panel(1, [0, 1])
    w.panel(3, [1])
    w.command(97)
    w.panel(6, [0, 1], text=b"new")
    w.command(99)
    w.panel(5, [0, 1])
    w.command(98)
    w.panel(7, [0, 1], text=b"new")
    w.push(w.version, b"changed", action=100)
    w.panel(8, [0, 1])
    w.command(91)
    w.panel(3, [1])
    w.command(96)
    w.release()
    w.accepted()
    w.expect(b"5")
    rows = messages(w.program, w.db)
    assert b"changed" in rows[-2] and b"hello.txt" in rows[-1]
    assert not w.draft.exists() and not w.queued.exists()
    print("PASS undo, amendment, send now, delivery and verified retirement")


def mixed(w):
    key = w.open_row()
    w.push(key, b"head")
    w.panel(1, [0, 0])
    blank = "\u2002".encode()
    w.push(key, blank, w.digest)
    w.panel(1, [0, 0, 1])
    w.panel(3, [0, 1])
    w.command(98)
    w.panel(7, [0, 0, 1], text=DEFAULT)
    w.command(94, 1)
    w.panel(6, [0, 0, 1], text=blank)
    w.restart()
    w.panel(4, [0, 0, 1])
    assert not w.draft.exists() and w.queued.exists()
    print("PASS countdown edit, shifted attachment, Unicode whitespace and interrupted withdrawal")

    w.command(92, 1)
    w.panel(5, [0, 1, 0])
    w.command(91)
    w.panel(3, [1, 0])
    w.command(96)
    w.release()
    w.accepted()
    w.panel(3, [0])
    assert not w.queued.exists()
    w.command(96)
    w.release()
    w.accepted()
    w.expect(b"5")
    rows = messages(w.program, w.db)
    assert DEFAULT in rows[-4] and b"hello.txt" in rows[-3] and b"head" in rows[-2]
    assert b"hello.txt" not in rows[-1].rsplit(b"Current request:", 1)[-1]
    print("PASS reorder, default prompt and automatic advance without attachment carryover")


# Hold the watcher response across a forced worker exit. The first launch
# uses the real watcher normally. Only the queued dispatch is intercepted.
WATCH = """#!/usr/bin/python3
from pathlib import Path
import os, sys, subprocess, time
real = Path(__file__).with_name('watch.real')
if 'host-picked' not in sys.argv:
    os.execv(real, [str(real), *sys.argv[1:]])
root = Path(sys.argv[2]).parent
header = sys.stdin.buffer.read(4)
data = header + sys.stdin.buffer.read(int.from_bytes(header, 'little'))
if (root/'accepted').exists():
    reply = subprocess.run([real, *sys.argv[1:]], input=data, capture_output=True, timeout=20, check=True)
    assert reply.stdout.startswith(b'started ')
(root/'stage').write_text(sys.argv[-1])
for _ in range(1000):
    if (root/'done').exists():
        break
    time.sleep(0.02)
(root/'exiting').touch()
"""


def wait_for(path):
    for _ in range(1250):
        if path.exists():
            return
        time.sleep(0.02)
    raise AssertionError(path.name)


def interrupted(w, accepted):
    if accepted:
        (w.root/"accepted").touch()
    w.push(w.open_row(), b"", w.digest)
    w.panel(1, [0, 1])
    w.panel(3, [1])
    w.command(96)
    w.release()
    wait_for(w.root/"stage")
    w.proc.kill()
    w.proc.wait(timeout=10)
    w.proc.stdin.close()
    w.proc.stdout.close()
    (w.root/"done").touch()
    wait_for(w.root/"exiting")
    # A forced kill skips the worker's normal stage cleanup.
    stage = Path((w.root/"stage").read_text())
    assert re.fullmatch(r"/var/tmp/p3-files-[a-f0-9]{32}", str(stage))
    assert stage.is_dir() and not stage.is_symlink() and stage.stat().st_uid == os.getuid()
    for item in stage.iterdir():
        assert item.name in ("picked.ktb", "file-0.txt")
        item.unlink()
    stage.rmdir()
    assert w.queued.exists()
    w.start()
    w.open_row(b"I")
    rows = messages(w.program, w.db)
    if accepted:
        w.expect(b"0")
        assert not w.queued.exists() and not w.draft.exists()
        assert len(rows) == 4 and DEFAULT in rows[-2]
        print("PASS unseen acceptance retires the queued copy without replay")
    else:
        w.panel(4, [0, 1])
        assert w.queued.exists() and not w.draft.exists() and len(rows) == 2
        print("PASS sealed absence restores queued files without replay")


def run(program, case, *args):
    with tempfile.TemporaryDirectory() as tmp:
        root = Path(tmp)
        if case is interrupted:
            for name in ("send", "durable", "projects", "store", "local-echo", "provider",
                         "preview-wire", "receipt", "watch"):
                link = root/("watch.real" if name == "watch" else name)
                link.symlink_to(program.with_name(name))
            (root/"watch").write_text(WATCH)
            (root/"watch").chmod(0o700)
            program = root/"p3-metal"
        worker = Worker(program, root)
        try:
            case(worker, *args)
        finally:
            if worker.proc.poll() is None:
                worker.close()


if __name__ == "__main__":
    binary = Path(sys.argv[1]).absolute()
    run(binary, transfers)
    run(binary, mixed)
    run(binary, interrupted, False)
    run(binary, interrupted, True)
