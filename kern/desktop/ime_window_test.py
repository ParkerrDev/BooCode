"""Drive keyboard, registry and serial changes over a disposable Wayland socket."""
from pathlib import Path
import socket
import struct
import sys
import tempfile

from pixel_test import image
from private_window_test import LAYOUT, session, window
from wayland_test import expect, maps, message, string

MANAGER = string(b"zwp_text_input_manager_v3")
SEAT = string(b"wl_seat")
OLD = b"Keep this draft."


def text(op, *args):
    return message(16, op, *args)


def commit(data, serial):
    return text(3, string(data)) + text(5, serial)


def mark(data, serial):
    return text(2, string(data), len(data), len(data)) + text(5, serial)


def receive(peer, size):
    data = bytearray()
    while len(data) < size:
        chunk = peer.recv(size - len(data))
        assert chunk
        data.extend(chunk)
    return bytes(data)


class Input:
    def __init__(self, w):
        self.window = w
        self.peer = w.peer
        self.serial = 0
        self.selected = w.key(30, 4)
        self.manager(71)
        self.enable(OLD)

    def manager(self, name):
        self.peer.sendall(message(2, 0, name, MANAGER, 2))
        expect(self.peer, message(2, 0, name, MANAGER, 1, 15), message(15, 1, 16, 3))
        self.serial = 0

    def sync(self):
        self.peer.sendall(message(6, 0, 704))
        for _ in range(24):
            header = self.peer.recv(8, socket.MSG_PEEK | socket.MSG_WAITALL)
            assert len(header) == 8, header
            obj, op, size = struct.unpack("<IHH", header)
            if obj == 5:
                assert self.frame is None
                self.frame = image(self.peer, *self.window.size, before_release=self.drain)
                return
            if self.packet(obj, op, size):
                return
        raise AssertionError("unexpected volume of Wayland output")

    def drain(self):
        for _ in range(24):
            obj, op, size = struct.unpack("<IHH", self.peer.recv(8, socket.MSG_PEEK | socket.MSG_WAITALL))
            if self.packet(obj, op, size):
                return
        raise AssertionError("no compositor pong before frame release")

    def packet(self, obj, op, size):
        assert size >= 8 and size % 4 == 0 and obj in (6, 16), (obj, op, size)
        wire = receive(self.peer, size)
        if obj == 6:
            assert wire == message(6, 3, 704)
            return True
        assert op in (1, 2, 3, 4, 5, 6, 7)
        self.ops.append(op)
        if op == 6:
            x, y, width, height = struct.unpack("<iiii", wire[8:])
            assert 0 <= x < self.window.size[0] and 0 <= y < self.window.size[1]
            assert width == 1 and height > 0
            self.rect = (x,y,width,height)
        if op == 7:
            self.serial += 1
        if op == 3:
            count = int.from_bytes(wire[8:12], "little")
            assert 1 <= count <= 4001 and wire[11+count] == 0
            self.state = wire[12:11+count]
            self.state.decode("utf-8")
            self.caret, self.anchor = struct.unpack("<II", wire[-8:])
            assert max(self.caret, self.anchor) <= len(self.state)
        return False

    def run(self, events):
        self.ops = []
        self.frame = None
        self.peer.sendall(events)
        self.sync()
        return self.frame

    def enable(self, expected):
        self.run(text(0, 8))
        assert self.ops[0] == 1 and 3 in self.ops and self.ops[-1] == 7, self.ops
        assert self.state == expected, self.state

    def ignored(self, events):
        assert self.run(events) is None and not self.ops, self.ops

    def finish(self, value):
        assert self.run(commit(value, self.serial))
        assert self.state == value, self.state
        self.window.close()


def focus(t):
    edited = t.run(mark(b"cancel me", t.serial))
    assert edited and edited != t.selected
    assert t.run(message(11, 2, 99, 8)) == t.selected
    assert t.ops == [2, 7], t.ops
    t.ignored(commit(b"ignore", t.serial))
    t.run(message(11, 1, 101, 8, 0))
    assert t.ops[0] == 1 and t.state == OLD
    t.ignored(commit(b"late", 1))
    assert t.run(mark(b"pending", t.serial))
    assert t.run(text(3, string(b"unfinished")) + text(1, 8)) == t.selected
    t.ignored(text(5, t.serial))
    t.enable(OLD)
    t.finish(b"focus")


def manager(t):
    t.peer.sendall(text(3, string(b"abandoned")) + message(2, 1, 71))
    expect(t.peer, text(0), message(15, 0))
    t.ignored(text(5, t.serial))
    t.ignored(message(2, 0, 72, MANAGER, 2))
    t.ignored(message(1, 1, 16))
    t.peer.sendall(message(1, 1, 15))
    expect(t.peer, message(2, 0, 72, MANAGER, 1, 15), message(15, 1, 16, 3))
    t.serial = 0
    t.enable(OLD)
    t.finish(b"manager")


def seat(t):
    t.peer.sendall(text(3, string(b"abandoned")) + message(2, 1, 33))
    expect(t.peer, message(11, 0), message(3, 3), text(0))
    t.ignored(text(5, t.serial))
    t.ignored(message(2, 0, 35, SEAT, 9))
    t.peer.sendall(message(1, 1, 11) + message(1, 1, 3))
    expect(t.peer, message(2, 0, 35, SEAT, 5, 3))
    t.peer.sendall(message(3, 0, 2))
    expect(t.peer, message(3, 1, 11))
    maps(t.peer, LAYOUT)
    t.peer.sendall(message(11, 1, 102, 8, 0) + message(1, 1, 16))
    expect(t.peer, message(15, 1, 16, 3))
    t.serial = 0
    t.enable(OLD)
    t.finish(b"seat")


def delayed(t):
    assert t.run(commit(b"a", 1))
    assert t.state == b"a" and t.serial == 2, (t.state, t.serial)
    assert t.run(commit(b"b", 1))
    assert t.ops == [] and t.state == b"a", t.ops
    t.run(text(5, 2))
    assert t.state == b"ab" and t.serial == 3, (t.state, t.serial, t.ops)
    t.run(text(4, 1, 0) + text(5, 2))
    assert t.ops == [], t.ops
    t.run(text(5, 3))
    assert t.state == b"ab", t.state
    t.window.close()


def key(code, mods=0):
    return (message(11, 4, 2, mods, 0, 0, 0) + message(11, 3, 4, 5, code, 1)
            + message(11, 3, 6, 7, code, 0))


def history(t):
    original = "hé🙂".encode()
    full = t.run(commit(original, t.serial))
    assert t.state == original and t.caret == 7
    t.run(key(14))
    assert t.state == "hé".encode()
    assert t.run(key(44, 4)) == full
    home = t.run(key(102))
    t.run(key(111))
    assert t.state == "é🙂".encode()
    assert t.run(key(44, 4)) == home
    t.run(key(106))
    t.run(key(106))
    selected = t.run(key(105, 1))
    assert (t.anchor,t.caret) == (3,1)
    t.ignored(text(2, string("に".encode()), 3, 3))
    first = t.run(text(5, t.serial))
    assert first and first != selected
    assert t.state == "h🙂".encode() and t.anchor == t.caret == 1
    second = t.run(mark("日本".encode(), t.serial))
    assert second and second != first
    final = t.run(commit("日本".encode(), t.serial))
    assert t.state == "h日本🙂".encode() and t.anchor == t.caret == 7
    assert t.run(key(44, 4)) == selected
    assert (t.anchor,t.caret) == (3,1)
    assert t.run(key(44, 5)) == final
    t.run(mark(b"x", t.serial))
    assert t.run(key(44, 4)) == final
    t.window.close()


def combined(t):
    joint = t.run(text(3, string(b"abc")) + text(2, string(b"typing"), 1, 4) + text(5, t.serial))
    assert t.state == b"abc" and joint
    assert t.run(text(5, t.serial)) != joint
    t.run(text(4, 1, 0) + commit(b"p\r\nq", t.serial))
    assert t.state == b"abp\nq", t.state
    t.run(key(44, 4))
    assert t.state == b"abc"
    t.run(key(44, 5))
    assert t.state == b"abp\nq"
    t.window.close()


def target(t):
    def projected(a, b):
        return t.run(text(2, string("日本語".encode()), a, b) + text(5, t.serial))
    visible = projected(0, 3)
    assert visible and visible == projected(1, 4) == projected(5, 1)
    assert projected(50, 99) == projected(9, 9) != visible
    assert projected(0xffffffff, 0xffffffff) != projected(9, 9)
    assert t.run(text(2, 0, 0, 0) + text(5, t.serial)) == t.selected
    t.window.close()


def invalid(t):
    for bad in (text(2, string(b"bad"), 0xffffffff, 1), text(3, string(b"x\x00x")),
                text(3, string(b"x"*4001)), text(3, string(b"\xff"))):
        t.ignored(text(3, string(b"partial")) + bad + text(5, t.serial))
    t.run(commit("hé".encode(), t.serial))
    t.run(text(4, 1, 0) + commit(b"bad", t.serial))
    assert t.state == "hé".encode()
    t.run(text(4, 2, 0) + commit(b"ello", t.serial))
    assert t.state == b"hello"
    t.window.close()


def bounded(t):
    t.run(commit(b"a"*3999, t.serial))
    t.run(commit("éxyz".encode(), t.serial))
    assert len(t.state) <= 4000 and t.state.endswith("éxyz".encode())
    assert t.caret == t.anchor == len(t.state)
    t.run(text(4, 4001, 0) + commit(b"rejected", t.serial))
    assert t.state.endswith("éxyz".encode())
    t.window.close()


def close_mark(t):
    assert t.run(mark(b"uncommitted", t.serial))
    t.ignored(text(3, string(b"pending")))
    t.window.close()


if __name__ == "__main__":
    cases = ((manager, b"manager"), (seat, b"seat"), (focus, b"focus"), (delayed, b"ab"),
             (history, "h日本🙂".encode()), (combined, b"abp\nq"), (target, OLD),
             (invalid, b"hello"), (bounded, b"a"*3999+"éxyz".encode()), (close_mark, OLD))
    program = Path(sys.argv[1]).resolve()
    for test, expected in cases:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            with window(program, root, root/"db") as w:
                test(Input(w))
            value = session(program, root/"db", b"list\n")
            assert value.endswith(b"\n" + expected), value[-128:]
            print("PASS native text input", test.__name__, "and exact draft recovery")
