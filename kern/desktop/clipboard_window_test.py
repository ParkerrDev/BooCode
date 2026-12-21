"""Exercise native clipboard transfers through an isolated Wayland connection."""
import os
from pathlib import Path
import select
import socket
import sys
import tempfile

from private_window_test import window, session
from wayland_test import message, string, expect

UTF8 = b"text/plain;charset=utf-8"
TEXT = b"text/plain"
OFFER = 0xff000001


def bind(w):
    w.slots = (12, 17, 20)
    w.peer.sendall(message(2, 0, 61, string(b"wl_data_device_manager"), 3))
    expect(w.peer, message(2, 0, 61, string(b"wl_data_device_manager"), 3, 15),
           message(15, 1, 16, 3))


def offer(w, number=OFFER, types=(TEXT, UTF8, b"image/png"), old=0, device=16):
    w.peer.sendall(message(device, 0, number)
                   + b"".join(message(number, 0, string(t)) for t in types)
                   + message(device, 5, number))
    if old:
        expect(w.peer, message(old, 2))


def trigger(w):
    w.peer.sendall(message(11, 4, 2, 4, 0, 0, 0)
                   + message(11, 3, 4, 5, 47, 1) + message(11, 3, 6, 7, 47, 0))


def receive(w, number=OFFER, mime=UTF8):
    trigger(w)
    request = message(number, 1, string(mime))
    data, fds, flags, _ = socket.recv_fds(w.peer, len(request), 1)
    assert not flags and len(fds) == 1, (data, fds, flags)
    try:
        assert data == request[:len(data)]
        if len(data) < len(request):
            expect(w.peer, request[len(data):])
    except BaseException:
        os.close(fds[0])
        raise
    return fds[0]


def transfer(w, data, *args):
    with os.fdopen(receive(w, *args), 'wb') as stream:
        stream.write(data)


def check(program, root):
    private = root/"paste"
    with window(program, root, private) as w:
        bind(w)
        offer(w)
        w.key(30, 4)
        transfer(w, "one\r\nπ 😀".encode())
        pasted = w.frame()
        w.key(44, 4)
        assert w.key(44, 5) == pasted
        w.close()
    saved = session(program, private, b"list\n")
    assert saved.endswith("one\nπ 😀".encode()), saved
    print("PASS UTF-8 selection replacement, CRLF cleanup, undo, redo and recovery")


def closed(fd):
    poller = select.poll()
    poller.register(fd, select.POLLERR)
    assert poller.poll(4000) == [(fd, select.POLLERR)]


def startup(program, root):
    private = root/"early"
    with window(program, root, private, clipboard=True) as w:
        offer(w, device=13)
        w.key(30, 4)
        with os.fdopen(receive(w), "wb", buffering=0) as stream:
            stream.write(b"split \xcf")
            w.ping()
            stream.write(b"\x80")
        w.frame()
        w.close()
    assert session(program, private, b"list\n").endswith("split π".encode())
    print("PASS compositor startup order, contiguous IDs and fragmented Unicode")


def refusals(program, root):
    private = root/"refused"
    with window(program, root, private) as w:
        bind(w)
        offer(w, types=(b"image/png",))
        trigger(w)
        w.ping()
        offer(w, OFFER+1, (TEXT,), OFFER)
        w.key(30, 4)
        w.key(30)
        for data in (b"", b"a\0b", b"\xff", b"b"*131073):
            with os.fdopen(receive(w, OFFER+1, TEXT), "wb") as stream:
                stream.write(data)
                stream.flush()
                if len(data) > 131072:
                    closed(stream.fileno())
        with os.fdopen(receive(w, OFFER+1, TEXT), "wb") as stream:
            stream.write(b"delayed")
            stream.flush()
            w.ping()
            w.key(48)
            closed(stream.fileno())
        with os.fdopen(receive(w, OFFER+1, TEXT), "wb") as stream:
            w.peer.sendall(message(11, 2, 10, 8))
            closed(stream.fileno())
            w.peer.sendall(message(11, 1, 11, 8, 0))
        with os.fdopen(receive(w, OFFER+1, TEXT), "wb") as stream:
            w.peer.sendall(message(16, 5, 0))
            expect(w.peer, message(OFFER+1, 2))
            closed(stream.fileno())
        trigger(w)
        w.ping()
        offer(w)
        with os.fdopen(receive(w), "wb") as stream:
            closed(stream.fileno())
        w.key(46)
        w.close()
    saved = session(program, private, b"list\n")
    assert saved.endswith(b"abc"), saved[-64:]
    print("PASS unsupported MIME, malformed and excess input, typing, focus loss, revocation and timeout")


def workspace(program, root):
    from send_window_test import fixture
    db, args = fixture(program, root, "switch")
    with window(program, root, None, args=args) as w:
        bind(w)
        offer(w)
        with os.fdopen(receive(w), "wb") as stream:
            stream.write(b"stale")
            stream.flush()
            w.key(3, 4)
            closed(stream.fileno())
        transfer(w, b"second")
        second = w.frame()
        w.key(2, 4)
        assert w.key(3, 4) == second
        w.close()
    with window(program, root, None, args=args) as w:
        assert w.key(3, 4) == second
        w.close()
    print("PASS pending paste cancelled on pane switch, next paste persists on its own thread")


def capacity(program, root):
    private = root/"capacity"
    with window(program, root, private) as w:
        bind(w)
        offer(w)
        w.key(30, 4)
        transfer(w, b"\r\n"*65536)
        w.frame()
        w.close()
    assert session(program, private, b"list\n").endswith(b"\n"*65536)
    print("PASS maximum 128 KiB transfer, 65536 normalized lines saved")


def drag(program, root):
    private = root/"drag"
    with window(program, root, private, clipboard=True) as w:
        offer(w, types=(b"UTF8_STRING",), device=13)
        drag_id = OFFER+1
        w.peer.sendall(message(13, 0, drag_id) + message(drag_id, 0, string(UTF8))
                       + message(drag_id, 1, 1) + message(13, 1, 14, 8, 0, 0, drag_id)
                       + message(13, 3, 15, 0, 0) + message(13, 2))
        expect(w.peer, message(drag_id, 2))
        w.key(30, 4)
        transfer(w, b"selection", OFFER, b"UTF8_STRING")
        w.frame()
        w.close()
    assert session(program, private, b"list\n").endswith(b"selection")
    print("PASS declined drag leaves the original text selection available")


def held(program, root):
    from send_window_test import fixture, send_key, next_frame, completed, messages
    db, args = fixture(program, root, "held")
    with window(program, root, None, args=args) as w:
        bind(w)
        offer(w)
        w.key(30)
        send_key(w, 28)
        next_frame(w)
        transfer(w, b"b")
        next_frame(w)
        completed(w)
        rows = messages(program, db)
        assert len(rows) == 2 and b'"user" "a"' in rows[0], rows
        assert b'"assistant" "Local echo: a"' in rows[1], rows
        w.close()
    identity = (db/"sync-id").read_bytes().hex()
    assert session(program, args[3], b"list\n", identity).endswith(b"3 61 0 1 1 1 1\nb")
    print("PASS paste during the hold keeps a separate draft and sends the original once")


def chord(w, code=46, serial=92):
    w.peer.sendall(message(11, 4, 2, 4, 0, 0, 0)
                   + message(11, 3, serial, 5, code, 1)
                   + message(11, 3, serial+1, 7, code, 0))


def publish(w, source=17, old=0, code=46, serial=92):
    chord(w, code, serial)
    expect(w.peer, message(15, 0, source),
           *(message(source, 0, string(t)) for t in
             (UTF8, b"text/plain;charset=UTF-8", b"UTF8_STRING", TEXT)),
           message(16, 1, source, serial))
    if old:
        expect(w.peer, message(old, 1))


def request(w, source=17, mime=UTF8):
    reader, writer = os.pipe()
    try:
        socket.send_fds(w.peer, [message(source, 1, string(mime))], [writer])
    finally:
        os.close(writer)
    return reader


def read_copy(fd):
    data = bytearray()
    with os.fdopen(fd, "rb", buffering=0) as pipe:
        while True:
            assert select.select([pipe], [], [], 4)[0], "clipboard pipe stalled"
            chunk = pipe.read(4096)
            if not chunk:
                return bytes(data)
            data.extend(chunk)
            assert len(data) <= 131072


def outgoing(program, root):
    private = root/"copy"
    text = "hello π 😀".encode()
    with window(program, root, private) as w:
        bind(w)
        offer(w)
        w.key(30, 4)
        transfer(w, text)
        w.frame()
        chord(w, 45)
        w.ping()
        w.key(30, 4)
        publish(w)
        w.peer.sendall(message(17, 0, 0) + message(11, 2, 10, 8))
        assert read_copy(request(w)) == text
        assert read_copy(request(w, mime=b"image/png")) == b""
        w.peer.sendall(message(11, 1, 11, 8, 0))
        w.key(30)
        w.key(105, 1)
        publish(w, 18, 17, 45, 107)
        w.frame()
        assert read_copy(request(w, 17, TEXT)) == text
        assert read_copy(request(w, 18)) == b"a"
        w.peer.sendall(message(17, 2) + message(1, 1, 17))
        w.key(44, 4)
        w.key(30, 4)
        publish(w, 17, 18)
        assert read_copy(request(w)) == b"a"
        w.peer.sendall(message(17, 2))
        expect(w.peer, message(17, 1))
        w.close()
    assert session(program, private, b"list\n").endswith(b"\na")
    print("PASS copy after focus loss, reversed cut, undo, source retirement and reuse")


def blocked(program, root):
    private = root/"blocked"
    data = b"01234567"*16384
    with window(program, root, private) as w:
        w.key(30, 4)
        chord(w, 45)
        w.ping()
        bind(w)
        offer(w)
        transfer(w, data)
        w.frame()
        w.key(30, 4)
        publish(w)
        os.close(request(w))
        w.ping()
        slow = request(w)
        assert read_copy(request(w)) == data
        w.ping()
        w.peer.sendall(message(17, 2) + message(1, 1, 17))
        expect(w.peer, message(17, 1))
        publish(w, 18)
        assert read_copy(request(w, 18)) == data
        poller = select.poll()
        poller.register(slow, select.POLLHUP)
        assert poller.poll(4000)
        assert 0 < len(read_copy(slow)) < len(data)
        w.ping()
        w.close()
    assert session(program, private, b"list\n").endswith(data)
    print("PASS 128 KiB concurrent copy, broken reader, slow reader timeout and recovery")


if __name__ == "__main__":
    with tempfile.TemporaryDirectory() as directory:
        for run in (outgoing, blocked, startup, check, refusals, workspace, capacity, drag, held):
            run(Path(sys.argv[1]).resolve(), Path(directory))
