"""Test Wayland presentation and pointer routing with no desktop connection."""
from contextlib import contextmanager
import os
from pathlib import Path
import select
import socket
from struct import pack, unpack
import subprocess
import sys
import tempfile
import time

TITLE = b"P3 Code (offline)"
APP = b"app.p3.KernDesktop"


def reference(root, client):
    xml = Path('/usr/share/wayland-protocols/stable/xdg-shell/xdg-shell.xml')
    source = Path(os.environ["KERN_TREE"])/"rune/wayland/server.c"
    for mode, filename in (("server-header", "xdg-server.h"), ("private-code", "xdg.c")):
        subprocess.run(["wayland-scanner", mode, xml, root/filename], check=True, timeout=10)
    server = root/"server"
    subprocess.run(["cc", "-Wall", "-Werror", "-I", root, source, root/"xdg.c",
                    "-lwayland-server", "-o", server], check=True, timeout=20)
    serve(root, client, server)
    import cairo
    from host import HERE, connect
    from paint import Painter
    scenes = sorted(p.name.removesuffix(".boxes.kn") for p in (HERE/"reference").glob("*.boxes.kn"))
    assert len(scenes) == 17
    for scene in scenes:
        with connect(scene) as window:
            window.send(16, 0, 1120, 740)
            surface = cairo.ImageSurface(cairo.FORMAT_ARGB32, 1120, 740)
            Painter(scene).draw(cairo.Context(surface), window)
            surface.flush()
            serve(root, client, server, bytes(surface.get_data()))
    continuous(root, client, server, scenes)
    for invalid in (pack("<II", 1121, 740), pack("<II", 1120, 740) + b"partial"):
        serve(root, client, server, invalid=invalid)


def notice(proc, kind):
    assert select.select([proc.stdout], [], [], 5)[0], kind
    data = proc.stdout.read(20)
    assert len(data) == 20, (kind, data, proc.poll())
    w, h, serial, formats, got = unpack("<5I", data)
    assert got == kind and formats in (1, 3), (kind, got)
    return w, h, serial


def continuous(root, client, server, scenes):
    import cairo
    from host import connect
    from paint import Painter
    expected = root/"sequence"
    sizes = ((1120, 740), (812, 540), (959, 701), (640, 480))
    count = 0
    with expected.open("wb") as file:
        for index, scene in enumerate(scenes):
            with connect(scene) as window:
                painter = Painter(scene)
                for w, h in (sizes[index % 4], sizes[index % 4], sizes[(index+1) % 4]):
                    window.send(16, 0, w, h)
                    surface = cairo.ImageSurface(cairo.FORMAT_ARGB32, w, h)
                    painter.draw(cairo.Context(surface), window)
                    surface.flush()
                    file.write(pack("<II", w, h))
                    file.write(surface.get_data())
                    count += 1
    args = [server, "sequence-socket", TITLE, APP, expected, str(count)]
    with subprocess.Popen(args, env={"XDG_RUNTIME_DIR": str(root)}, stdout=subprocess.PIPE) as peer:
        assert select.select([peer.stdout], [], [], 4)[0] and peer.stdout.readline() == b"ready\n"
        with subprocess.Popen([client, root/"sequence-socket", "--stream"], env={}, stdin=subprocess.PIPE,
                              stdout=subprocess.PIPE, bufsize=0) as proc, expected.open("rb") as file:
            previous = None
            serial = 0xf1234566
            for _ in range(count):
                dims = unpack("<II", file.read(8))
                if previous != dims:
                    serial += 1
                    assert notice(proc, 1) == (*dims, serial)
                pixels = file.read(dims[0]*dims[1]*4)
                for part in (pack("<III", *dims, serial), pixels):
                    view = memoryview(part)
                    while view:
                        n = proc.stdin.write(view)
                        assert n > 0
                        view = view[n:]
                assert notice(proc, 2) == (*dims, serial)
                previous = dims
            assert notice(proc, 4) == (*dims, serial)
            assert proc.wait(timeout=4) == 0
        assert peer.wait(timeout=4) == 0
    print(f"PASS {count} redraws, {serial-0xf1234567} resizes, delayed buffer release, compositor close")


def serve(root, client, server, pixels=None, invalid=None):
    args = [server, "fixture", TITLE, APP]
    command = [client, root/"fixture"]
    data = invalid
    if pixels:
        expected = root/"expected"
        expected.write_bytes(pixels)
        args.append(expected)
        data = pack("<II", 1120, 740) + pixels
    if data is not None:
        command.append("--frame")
    with subprocess.Popen(args, env={"XDG_RUNTIME_DIR": str(root)},
                          stdout=subprocess.PIPE) as peer:
        assert select.select([peer.stdout], [], [], 4)[0] and peer.stdout.readline() == b"ready\n"
        result = subprocess.run(command, env={}, input=data, timeout=6, capture_output=True)
        assert peer.wait(timeout=4) == 0
    if invalid:
        assert (result.returncode, result.stdout, result.stderr) == REFUSED
        return
    assert result.returncode == 0, result.returncode
    assert not result.stderr and unpack("<4I", result.stdout) == (1120, 740, 0xf1234567, 3)


def string(data):
    return pack("<I", len(data)+1) + data + bytes(4-len(data)%4)


def message(obj, opcode, *args):
    body = b"".join(pack("<I", val) if isinstance(val, int) else val for val in args)
    return pack("<IHH", obj, opcode, 8+len(body)) + body


def expect(peer, *packets):
    data = b"".join(packets)
    while data:
        part = peer.recv(len(data))
        assert part and data.startswith(part), (data, part)
        data = data[len(part):]


@contextmanager
def connection(client, path, expected):
    with socket.socket(socket.AF_UNIX) as listener:
        listener.settimeout(4)
        listener.bind(str(path))
        listener.listen()
        with subprocess.Popen([client, path], env={}, stdout=subprocess.PIPE, stderr=subprocess.PIPE) as child:
            with listener.accept()[0] as peer:
                peer.settimeout(5)
                expect(peer, message(1, 1, 2), message(1, 0, 3))
                yield peer
            out, err = child.communicate(timeout=5)
            assert (child.returncode, out, err) == expected, (path.name, child.returncode, out, err)


GLOBALS = ((42, b"wl_compositor", 4), (2, b"wl_shm", 5), (75, b"xdg_wm_base", 6))
ADS = [message(2, 0, key, string(name), 4) for key, name, _ in GLOBALS]
DONE = message(3, 0, 93) + message(1, 1, 3)
REFUSED = (76, b"", b"")


def configure(peer, *, minimum=False, title=TITLE):
    raw = message(2, 0, 8, string(b"unused_v1"), 1) + b"".join(reversed(ADS)) + DONE
    for end in (1, 2, 7, 3, 12):
        peer.sendall(raw[:end])
        raw = raw[end:]
        time.sleep(.002)
    peer.sendall(raw)
    expect(peer, *(message(2, 0, key, string(name), 1, obj) for key, name, obj in GLOBALS),
           message(1, 0, 7))
    peer.sendall(message(5, 0, 0) + message(5, 0, 0) + message(5, 0, 0x30334241)
                 + message(7, 0, 0) + message(1, 1, 7))
    expect(peer, message(4, 0, 8), message(6, 2, 9, 8), message(9, 1, 10),
           message(10, 2, string(title)), message(10, 3, string(APP)), message(10, 8, 320, 240) if minimum else b"", message(8, 6))


@contextmanager
def stream_peer(root, client, name, code=0, size=(4, 3)):
    path = root/name
    with socket.socket(socket.AF_UNIX) as listener:
        listener.settimeout(4)
        listener.bind(str(path))
        listener.listen()
        with subprocess.Popen([client, path, "--stream"], env={}, stdin=subprocess.PIPE,
                              stdout=subprocess.PIPE, stderr=subprocess.PIPE, bufsize=0) as child:
            try:
                with listener.accept()[0] as peer:
                    peer.settimeout(4)
                    expect(peer, message(1, 1, 2), message(1, 0, 3))
                    configure(peer)
                    peer.sendall(message(10, 0, *size, 0) + message(9, 0, 28))
                    expect(peer, message(9, 4, 28), message(1, 0, 11))
                    peer.sendall(message(11, 0, 17) + message(1, 1, 11))
                    assert notice(child, 1) == (*size, 28)
                    yield child, peer
                    assert child.wait(timeout=5) == code, (name, child.returncode, child.stderr.read())
                    assert not child.stderr.read() and not child.stdout.read()
            finally:
                if child.poll() is None:
                    child.kill()


def check_upload(peer, slot, image):
    data, fds, flags, _ = socket.recv_fds(peer, 16, 1)
    assert len(fds) == 1 and not flags
    with os.fdopen(fds[0], "rb") as file:
        header = message(5, 0, slot, len(image))
        assert header.startswith(data)
        expect(peer, header[len(data):], message(slot, 0, slot+1, 0, 4, 3, 16, 0),
               message(slot, 1), message(8, 1, slot+1, 0, 0), message(8, 2, 0, 0, 4, 3),
               message(8, 3, slot+2), message(8, 6))
        file.seek(0)
        assert file.read() == image


def stream_faults(root, client):
    header = pack("<III", 4, 3, 28)
    with stream_peer(root, client, "partial") as (child, peer):
        child.stdin.write(header + b"abc")
        peer.sendall(message(10, 0, 5, 6, 0) + message(6, 0, 81))
        expect(peer, message(6, 3, 81))
        assert not select.select([child.stdout], [], [], .03)[0]
        peer.sendall(message(9, 0, 29))
        expect(peer, message(9, 4, 29))
        assert notice(child, 1) == (5, 6, 29)
        child.stdin.write(bytes(45))
        assert notice(child, 3) == (5, 6, 29)
        child.stdin.write(pack("<III", 5, 6, 28) + bytes(120))
        assert notice(child, 3) == (5, 6, 29)
        peer.sendall(message(6, 0, 82))
        expect(peer, message(6, 3, 82))
        child.stdin.close()
    with stream_peer(root, client, "lifetime") as (child, peer):
        # Callback done does not free the buffer. Release alone does not
        # authorize reuse of the object number before delete_id.
        for slot in (12, 15, 18):
            image = bytes([slot])*48
            child.stdin.write(header + image)
            check_upload(peer, slot, image)
            peer.sendall(message(1, 1, slot) + message(slot+2, 0, 99) + message(1, 1, slot+2))
            assert notice(child, 2) == (4, 3, 28)
        child.stdin.write(header + bytes(48))
        peer.sendall(message(13, 0))
        expect(peer, message(13, 0))
        assert not select.select([peer], [], [], .03)[0]
        peer.sendall(message(13, 0) + message(6, 0, 97))
        expect(peer, message(6, 3, 97))
        peer.sendall(message(1, 1, 13))
        check_upload(peer, 12, bytes(48))
        peer.sendall(message(1, 1, 12) + message(14, 0, 100) + message(1, 1, 14))
        assert notice(child, 2) == (4, 3, 28)
        child.stdin.write(header + b"unfinished")
        peer.sendall(message(10, 1))
        assert notice(child, 4) == (4, 3, 28)
    for name, event in (("premature", message(1, 1, 13)), ("invalid-id", message(1, 1, 0xffffffff)),
                        ("no-release", message(13, 0)), ("early-done", message(14, 0, 0))):
        with stream_peer(root, client, name, 76) as (_, peer):
            peer.sendall(event)
    for name, body in (("short-header", b"x"), ("short-body", header+b"x"),
                       ("huge", pack("<III", 0xffffffff, 0xffffffff, 28))):
        with stream_peer(root, client, name, 76) as (child, peer):
            child.stdin.write(body)
            child.stdin.close()
    print("PASS mid-upload resize, stale serial, ID reuse, partial close and 7 refusals")


def seat(peer, key):
    peer.sendall(message(2, 0, key, string(b"wl_seat"), 9))
    expect(peer, message(2, 0, key, string(b"wl_seat"), 5, 3))
    peer.sendall(message(3, 1, string(b"fixture")) + message(3, 0, 1))
    expect(peer, message(3, 0, 7))


def pointer_notice(proc, kind):
    assert select.select([proc.stdout], [], [], 4)[0]
    x, y, stamp, value, event = unpack("<iiIiI", proc.stdout.read(20))
    assert event == kind, (kind, event)
    return x/256, y/256, stamp, value


def pointers(root, client):
    from host import connect
    from paint import Painter
    import cairo

    with stream_peer(root, client, "mouse", size=(1120, 740)) as (child, peer):
        seat(peer, 33)
        peer.sendall(message(7, 0, 10, 8, 13, 65))
        assert pointer_notice(child, 5) == (13/256, 65/256, 0, 0)
        with connect("split-black") as window:
            painter = Painter("split-black")
            window.send(16, 0, 1120, 740)
            surface = cairo.ImageSurface(cairo.FORMAT_ARGB32, 1120, 740)
            painter.draw(cairo.Context(surface), window)
            node = next(n for n in window.tree if n.role == 5 and n.key != f"pane-{window.active}/prompt")
            left, top = node.rect[:2]
            x, y = round(left*256)+129, round(top*256)+66
            peer.sendall(message(7, 2, 0xffffffff, x, y) + message(7, 5))
            assert pointer_notice(child, 6) == (x/256, y/256, 0xffffffff, 0)
            peer.sendall(message(7, 3, 11, 0, 272, 1) + message(7, 3, 12, 1, 272, 0))
            raw = child.stdout.read(20)
            assert raw == pack("<5I", x, y, 0, 272, 8)
            a, b = x/256, y/256
            assert relay(window, raw)
            assert node.key == f"pane-{window.active}/prompt"
            assert pointer_notice(child, 9) == (a, b, 1, 272)
        peer.sendall(message(7, 6, 0) + message(7, 8, 0, 0xffffffff)
                     + message(7, 4, 3, 0, 0xfffffe80) + message(7, 4, 4, 1, 512)
                     + message(7, 7, 5, 0) + message(7, 5))
        assert pointer_notice(child, 10) == (a, b, 3, -384)
        assert pointer_notice(child, 11) == (a, b, 4, 512)
        peer.sendall(message(3, 0, 0))
        expect(peer, message(7, 1))
        assert pointer_notice(child, 7) == (a, b, 0, 0)
        peer.sendall(message(3, 0, 1) + message(1, 1, 7))
        expect(peer, message(3, 0, 7))
        peer.sendall(message(7, 0, 13, 8, 0xffffff80, 0) + message(7, 1, 14, 8))
        assert pointer_notice(child, 5) == (-.5, 0, 0, 0)
        assert pointer_notice(child, 7) == (-.5, 0, 0, 0)
        peer.sendall(message(2, 1, 33))
        expect(peer, message(7, 1), message(3, 3))
        peer.sendall(message(1, 1, 7) + message(1, 1, 3))
        seat(peer, 34)
        child.stdin.close()
    for name, invalid in (("foreign", message(7, 0, 1, 9, 0, 0)),
                          ("button", message(7, 3, 1, 1, 272, 1)),
                          ("short-motion", message(7, 2, 1))):
        with stream_peer(root, client, name, 76) as (child, peer):
            seat(peer, 33)
            peer.sendall(invalid)
    print("PASS pointer motion, pane focus, buttons, axes, leave, reconnect and 3 refusals")


def keyboard(peer):
    peer.sendall(message(2, 0, 33, string(b"wl_seat"), 9))
    expect(peer, message(2, 0, 33, string(b"wl_seat"), 5, 3))
    peer.sendall(message(3, 0, 2))
    expect(peer, message(3, 1, 11))


def maps(peer, *raw):
    fds = []
    try:
        packet = b""
        for data in raw:
            fds.append(os.memfd_create("test-layout"))
            os.write(fds[-1], data)
            packet += message(11, 0, 1, len(data))
        assert socket.send_fds(peer, [packet[:1]], fds) == 1
        peer.sendall(packet[1:])
    finally:
        for fd in fds:
            os.close(fd)


def keyboards(root, client):
    from host import connect

    def layout(names):
        return subprocess.check_output(["xkbcli", "compile-keymap", "--layout", names],
                                       timeout=5) + bytes(1)

    def event(expected):
        assert select.select([child.stdout], [], [], 4)[0]
        data = child.stdout.read(20)
        assert len(data) == 20 and unpack("<5I", data) == expected, (data, expected)
        return data

    enter = message(11, 1, 1, 8, 4, 30)
    leave = message(11, 2, 2, 8)
    with stream_peer(root, client, "keyboard") as (child, peer), \
            connect("split-black") as old, connect("split-black") as new:
        keyboard(peer)
        maps(peer, layout("fr"), layout("us,de"))
        peer.sendall(message(11, 5, 30, 500) + message(11, 3, 3, 4, 30, 1) + enter)
        assert not relay(new, event((0, 0, 0, 1, 15)))

        def key(code, sym, scalar, mods, action, value="", group=0):
            peer.sendall(message(11, 4, 2, mods & ~2, 0, mods & 2, group)
                         + message(11, 3, 3, 4, code, 1) + message(11, 3, 4, 5, code, 0))
            data = event((sym, scalar, mods, code, 13))
            if action:
                old.send(*action, value=value)
            assert relay(new, data) == bool(action)
            assert not relay(new, event((sym, scalar, mods, code, 14)))
            assert old.record() == new.record()
            for field in ("active", "anchor", "focus", "layout", "tree", "commands"):
                assert getattr(old, field) == getattr(new, field), (code, field)

        key(30, 97, 97, 0, (12,), "a")
        key(2, 33, 33, 1, (12,), "!")
        key(30, 65, 65, 2, (12,), "A")
        key(30, 97, 97, 3, (12,), "a")
        key(21, 122, 122, 0, (12,), "z", 1)
        key(16, 64, 64, 128, (12,), "@", 1)
        key(39, 246, 246, 0, (12,), "ö", 1)
        key(105, 65361, 0, 1, (0, 1))
        key(14, 65288, 8, 0, (6,))
        key(28, 65293, 13, 1, (15, 1))
        key(105, 65361, 0, 4, (0, 10))
        key(30, 97, 97, 4, (11, 2), "a")
        key(44, 122, 122, 4, (11, 2), "z")
        key(44, 90, 90, 5, (11, 3), "z")
        key(30, 97, 97, 8, None)
        peer.sendall(leave + message(11, 3, 5, 5, 30, 1) + enter)
        event((0, 0, 0, 0, 15))
        event((0, 0, 0, 1, 15))
        maps(peer, layout("fr"))
        key(3, 233, 233, 0, (12,), "é")
        maps(peer, b"xkb_keycodes { <A> = 38; }; xkb_symbols { key <A> { [ U1F642 ] }; };\0")
        key(30, 0x101f642, 0x1f642, 0, (12,), "🙂")
        maps(peer, b"xkb_keycodes { <K1> = 9; }; xkb_symbols { key <K1> { [ 0x72, 0x101f642 ] }; };\0")
        key(1, 114, 114, 0, (12,), "r")
        key(1, 0x101f642, 0x1f642, 1, (12,), "🙂")
        peer.sendall(message(11, 5, 5, 50) + message(11, 4, 1, 0, 0, 0, 0)
                     + message(11, 3, 4, 1, 1, 1))
        event((114, 114, 0, 1, 13))
        event((114, 114, 0, 1, 13))
        peer.sendall(message(11, 4, 2, 1, 0, 0, 0))
        event((0x101f642, 0x1f642, 1, 1, 13))
        peer.sendall(message(11, 3, 5, 2, 1, 0))
        event((0x101f642, 0x1f642, 1, 1, 14))
        assert not select.select([child.stdout], [], [], .25)[0]
        peer.sendall(message(11, 3, 6, 3, 1, 1) + leave)
        event((0x101f642, 0x1f642, 1, 1, 13))
        event((0, 0, 0, 0, 15))
        assert not select.select([child.stdout], [], [], .25)[0]
        peer.sendall(enter + message(11, 5, 0, 0) + message(11, 3, 7, 4, 1, 1))
        event((0, 0, 0, 1, 15))
        event((114, 114, 0, 1, 13))
        assert not select.select([child.stdout], [], [], .1)[0]
        peer.sendall(message(3, 0, 0))
        expect(peer, message(11, 0))
        peer.sendall(message(3, 0, 2) + message(1, 1, 11))
        expect(peer, message(3, 1, 11))
        peer.sendall(enter)
        event((0, 0, 0, 1, 15))
        key(30, 0, 0, 0, None)
        child.stdin.close()
    for name, packet in (("missing-keymap", message(11, 0, 1, 100)), ("foreign-key", message(11, 1, 1, 9, 0)),
                         ("state", message(11, 3, 1, 2, 30, 2)), ("short-key", message(11, 3, 1))):
        with stream_peer(root, client, name, 76) as (_, peer):
            keyboard(peer)
            peer.sendall(packet)
    for name, data in (("bad-map", b"invalid\0"), ("no-nul", b"xkb_keymap {}")):
        with stream_peer(root, client, name, 76) as (_, peer):
            keyboard(peer)
            maps(peer, data)
    print("PASS 20 keyboard comparisons, focus, repeat, remapping, seat replacement and 6 refusals")


def relay(window, data):
    window.task.stdin.write(pack("<5I", 152, 0, 0, 0, len(data)) + data)
    window.task.stdin.flush()
    repaint = window.task.stdout.read(4)
    assert repaint in (bytes(4), pack("<I", 1)), repaint
    if repaint[0]:
        window.receive()
    return bool(repaint[0])


def routing():
    import cairo
    from host import HERE, connect
    from paint import Painter

    with connect("split-black") as old, connect("split-black") as new:
        def match():
            for field in ("active", "anchor", "focus", "layout", "tree", "commands", "scroll"):
                assert getattr(old, field) == getattr(new, field), field

        def send(kind, x, y, value=0):
            return relay(new, pack("<iiIiI", round(256*x), round(256*y), 100, value, kind))

        old.send(16, 0, 1120, 740)
        assert relay(new, pack("<5I", 1120, 740, 11, 3, 1))
        match()
        for w in (old, new):
            w.send(14, value="word\n" * 40)
        painter = Painter("split-black")
        for w in (new, old):
            painter.draw(cairo.Context(cairo.ImageSurface(cairo.FORMAT_ARGB32, 1120, 740)), w)
        _, (left, top, _, _), _, _ = painter.prompts[-1]
        assert painter.wheel(old, left+1, top+1, -1)
        assert send(10, left+1, top+1, -256)
        assert old.viewport(2) == new.viewport(2)
        for node, (x, y, _, _), _, _ in reversed(painter.prompts):
            a, b = x+1/128, y+3/128
            event, _ = painter.press(old, a, b)
            old.send(*event)
            assert send(8, a, b, 272)
            match()
        assert not send(8, 5, 6, 273)
        assert not send(6, 5, 6)
        divider = next(n for n in old.tree if n.role == 4 and n.key != "rail")
        x, y, width, height = divider.rect
        x, y = int(x+width/2), int(y+height/2)
        for kind, command, dx, value in ((8, 21, 0, 272), (6, 22, 14, 0), (9, 23, 18, 272)):
            old.send(command, int(kind == 8), x+dx, y)
            assert send(kind, x+dx, y, value)
            match()
        assert not send(11, 0, 0, 256)
        match()
    for size, kind, reserved in ((19, 8, 0), (20, 12, 0), (20, 8, 1)):
        payload = pack("<5I", 152, reserved, 0, 0, size) + pack("<5I", 0, 0, 0, 272, kind)[:size]
        result = subprocess.run([HERE/"build/desktop", HERE/"reference/split-black.kn", "--live"],
                                input=payload, capture_output=True, timeout=10)
        assert result.returncode == 2 and b"invalid display" in result.stderr
    print("PASS native display routing matches resize, scroll, prompt clicks and divider drag, 3 refusals")


def wire(root, client):
    bad = {
        "eof": b"",
        "truncated": ADS[0][:-1],
        "short": pack("<IHH", 2, 0, 4),
        "unaligned": pack("<IHH", 2, 0, 15),
        "unknown": message(17, 0, 23),
        "error": message(1, 0, 1, 0, string(b"private")),
        "duplicate": ADS[0]*2,
        "removed": ADS[0]+message(2, 1, 42),
        "missing": ADS[1]+ADS[2]+DONE,
        "version": message(2, 0, 3, string(b"wl_shm"), 0),
        "utf8": message(2, 0, 3, string(b"\xff"), 1),
        "embedded": message(2, 0, 3, string(b"bad\0name"), 1),
        "unterminated": message(2, 0, 3, 4, b"xxxx", 1),
        "oversize": message(2, 0, 3, 0xffffffff, b"xxxx", 1),
    }
    for key, packet in bad.items():
        with connection(client, root/key, REFUSED) as peer:
            peer.sendall(packet)
            peer.shutdown(socket.SHUT_WR)
    invalid = {"negative": message(10, 0, 0xffffffff, 8, 0),
               "states": message(10, 0, 4, 8, 4), "closed": message(10, 1),
               "removed-shell": message(2, 1, 75)}
    for key, packet in invalid.items():
        with connection(client, root/key, REFUSED) as peer:
            configure(peer)
            peer.sendall(packet)
            assert not peer.recv(1)
    with connection(client, root/"valid", (0, pack("<4I", 1420, 625, 0, 1), b"")) as peer:
        configure(peer)
        peer.sendall(message(6, 0, 0xffffffff) + message(10, 0, 0, 625, 0) + message(9, 0, 0))
        expect(peer, message(6, 3, 0xffffffff), message(9, 4, 0), message(1, 0, 11))
        peer.sendall(message(11, 0, 123))
    with connection(client, root/"stall", REFUSED) as peer:
        start = time.monotonic()
        assert not peer.recv(1)
        assert 2.5 < time.monotonic() - start < 5
    print(f"PASS libwayland-server, 17 complete frames, 2 invalid frames, fragmented configure, deadline, {len(bad)+len(invalid)} refusals")


if __name__ == "__main__":
    with tempfile.TemporaryDirectory(dir="/tmp") as tmp:
        path = Path(tmp)
        exe = Path(sys.argv[1]).absolute()
        reference(path, exe)
        wire(path, exe)
        stream_faults(path, exe)
        pointers(path, exe)
        keyboards(path, exe)
        routing()
