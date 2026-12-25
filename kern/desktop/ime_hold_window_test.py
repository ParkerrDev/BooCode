"""An IME preedit that starts during a hold must protect the user's draft."""
from pathlib import Path
import select
import socket
import struct
import sys
import tempfile
import time

from pixel_test import image
from private_window_test import session, window
from send_window_test import fixture, messages
from wayland_test import expect, message, string


class TextInput:
    def __init__(self, w):
        self.w = w
        self.serial = 0
        self.context = None
        self.frames = 0
        manager = string(b"zwp_text_input_manager_v3")
        w.peer.sendall(message(2, 0, 71, manager, 2))
        expect(w.peer, message(2, 0, 71, manager, 1, 15), message(15, 1, 16, 3))
        w.peer.sendall(message(16, 0, 8))
        self.sync()
        assert self.serial == 1 and self.context == b"a", (self.serial, self.context)

    def pump(self):
        peer = self.w.peer
        obj = peer.recv(1, socket.MSG_PEEK)
        if obj == b"\x05":
            image(peer, *self.w.size, None, before_release=self.updates, slots=(12, 17, 20))
            self.frames += 1
        else:
            self.update()

    def updates(self):
        self.w.peer.sendall(message(6, 0, 456))
        while self.w.peer.recv(1, socket.MSG_PEEK) == b"\x10":
            self.update()

        expect(self.w.peer, message(6, 3, 456))

    def update(self):
        peer = self.w.peer
        header = peer.recv(8, socket.MSG_WAITALL)
        assert len(header) == 8, header
        obj, op, n = struct.unpack("<IHH", header)
        assert obj == 16 and 8 <= n <= 4096, (obj, op, n)
        body = peer.recv(n - 8, socket.MSG_WAITALL) if n > 8 else b""
        if op == 7:
            self.serial += 1
        if op == 3:
            count, = struct.unpack_from("<I", body)
            self.context = body[4:3+count]

    def sync(self):
        peer = self.w.peer
        peer.sendall(message(6, 0, 123))
        for _ in range(64):
            if peer.recv(1, socket.MSG_PEEK) == b"\x06":
                expect(peer, message(6, 3, 123))
                return
            self.pump()
        raise AssertionError("No compositor pong")

    def hold(self, seconds):
        end = time.monotonic() + seconds
        for _ in range(160):
            delay = end - time.monotonic()
            if delay <= 0 or not select.select([self.w.peer], [], [], delay)[0]:
                return
            self.pump()
        raise AssertionError("Unexpectedly many presentation updates")


def check(program, commit):
    with tempfile.TemporaryDirectory() as d:
        root = Path(d)
        db, args = fixture(program, root, ids=(61,))
        with window(program, root, None, args=args) as w:
            w.key(30)
            ti = TextInput(w)
            start = time.monotonic()
            w.peer.sendall(message(11, 3, 4, 5, 28, 1) + message(11, 3, 6, 7, 28, 0))
            for _ in range(64):
                if ti.frames >= 2:
                    break
                ti.pump()
            assert ti.frames >= 2, "hold not displayed"
            assert time.monotonic() - start < 2.9, "missed hold interval"
            text = "é".encode()
            w.peer.sendall(message(16, 2, string(text), len(text), len(text)) + message(16, 5, ti.serial))
            ti.hold(3.6)
            rows = messages(program, db)
            assert not rows, ("original draft sent during composition", rows)
            assert ti.context == b"a", ("preedit escaped into context", ti.context)
            if commit:
                w.peer.sendall(message(16, 3, string(text)) + message(16, 5, ti.serial))
            else:
                w.peer.sendall(message(16, 1, 8))
            ti.hold(.5)
            w.close()
        identity = (db / "sync-id").read_bytes().hex()
        data = session(program, args[3], b"list\n", identity)
        expected = b"a" + (text if commit else b"")
        assert data.endswith(b"\n" + expected), data
        assert not messages(program, db)
        print("PASS preedit during hold cancelled send, recovered exact draft", expected)


if __name__ == "__main__":
    for commit in (True, False):
        check(Path(sys.argv[1]).resolve(), commit)
