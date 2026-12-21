"""Exercise the direct Metal window using a private Wayland socket."""

import hashlib
import os
from pathlib import Path
import socket
import subprocess
import sys
import tempfile

from wayland_test import configure, expect, keyboard, maps, message


def image(peer, width, height, slot=12, *, before_release=b"", slots=(12, 15, 18)):
    data, fds, flags, _ = socket.recv_fds(peer, 16, 1)
    assert len(fds) == 1 and not flags, (data, fds, flags)
    with os.fdopen(fds[0], "rb") as file:
        if slot is None:
            while len(data) < 12:
                part = peer.recv(12-len(data))
                assert part
                data += part
            slot = int.from_bytes(data[8:12], "little")
            assert slot in slots, (slot, slots)
        header = message(5, 0, slot, width*height*4)
        assert header.startswith(data)
        expect(peer, header[len(data):], message(slot, 0, slot+1, 0, width, height, width*4, 0),
               message(slot, 1), message(8, 1, slot+1, 0, 0), message(8, 2, 0, 0, width, height),
               message(8, 3, slot+2), message(8, 6))
        file.seek(0)
        pixels = file.read(width*height*4+1)
    assert len(pixels) == width*height*4 and pixels[3::4] == b"\xff"*(width*height)
    if callable(before_release):
        before_release()
    elif before_release:
        expect(peer, before_release)
    peer.sendall(message(1, 1, slot) + message(slot+1, 0))
    expect(peer, message(slot+1, 0))
    peer.sendall(message(1, 1, slot+1) + message(slot+2, 0, 10) + message(1, 1, slot+2))
    return pixels


def render(program, scene, width=1120, height=740):
    result = subprocess.run([program, scene, "--pixels", str(width), str(height)], env={},
                            timeout=12, capture_output=True, check=True)
    pixels = result.stdout
    assert not result.stderr and len(pixels) == width*height*4
    assert pixels[3::4] == b"\xff"*(width*height)
    return pixels


def window(program, root, scene, original):
    with socket.socket(socket.AF_UNIX) as listener:
        listener.settimeout(8)
        listener.bind(str(root/"display"))
        listener.listen()
        env = {"XDG_RUNTIME_DIR": str(root), "WAYLAND_DISPLAY": "display"}
        with subprocess.Popen([program], cwd=root, env=env, stdin=subprocess.DEVNULL,
                              stdout=subprocess.PIPE, stderr=subprocess.PIPE) as proc:
            try:
                with listener.accept()[0] as peer:
                    peer.settimeout(8)
                    expect(peer, message(1, 1, 2), message(1, 0, 3))
                    configure(peer, minimum=True)
                    peer.sendall(message(10, 0, 1120, 740, 0) + message(9, 0, 6))
                    expect(peer, message(9, 4, 6), message(1, 0, 11))
                    peer.sendall(message(11, 0, 0) + message(1, 1, 11))
                    assert image(peer, 1120, 740) == original
                    keyboard(peer)
                    maps(peer, subprocess.check_output(["xkbcli", "compile-keymap", "--layout", "us"],
                                                       timeout=8) + bytes(1))
                    peer.sendall(message(11, 1, 3, 8, 0))

                    def key(code, width=1120, height=740):
                        peer.sendall(message(11, 3, 4, 5, code, 1) + message(11, 3, 6, 7, code, 0))
                        return image(peer, width, height)

                    edited = key(30)
                    assert edited != original
                    assert all(edited[y*4480:y*4480+2800] == original[y*4480:y*4480+2800]
                               for y in range(740))
                    assert key(14) == original
                    peer.sendall(message(10, 0, 980, 650, 0) + message(9, 0, 7))
                    expect(peer, message(9, 4, 7))
                    assert image(peer, 980, 650) == render(program, scene, 980, 650)
                    peer.sendall(message(10, 0, 1580, 980, 0) + message(9, 0, 8))
                    expect(peer, message(9, 4, 8))
                    wide = image(peer, 1580, 980)
                    assert wide == render(program, scene, 1580, 980)
                    # The final word must fit the single-line message at this width.
                    assert any(max(wide[4*(1580*y+840):4*(1580*y+880):4]) > 150 for y in range(130, 150))
                    peer.sendall(message(3, 0, 3))
                    expect(peer, message(3, 0, 7))
                    peer.sendall(message(7, 0, 9, 8, 355*256, 888*256) + message(7, 3, 10, 11, 272, 1)
                                 + message(7, 3, 12, 13, 272, 0))
                    focused = image(peer, 1580, 980)
                    assert focused != wide
                    left = key(30, 1580, 980)
                    assert left != focused
                    assert all(left[4*(1580*y+940):4*1580*(y+1)] == focused[4*(1580*y+940):4*1580*(y+1)]
                               for y in range(980))
                    assert key(14, 1580, 980) == focused
                    peer.sendall(message(10, 1))
                    stdout, stderr = proc.communicate(timeout=8)
                    assert (proc.returncode, stdout, stderr) == (0, b"", b""), (proc.returncode, stderr)
            finally:
                if proc.poll() is None:
                    proc.kill()


def main(program, refs):
    scenes = sorted(p.name.removesuffix(".boxes.kn") for p in refs.glob("*.boxes.kn"))
    assert len(scenes) == 17
    for name in scenes:
        scene = refs/(name+".kn")
        pixels = render(program, scene)
        print(name, hashlib.sha256(pixels).hexdigest())
        if name == "split-black":
            with tempfile.TemporaryDirectory(dir="/tmp") as folder:
                window(program, Path(folder), scene, pixels)
    for w, h in ((319, 740), (1120, 239), (16384, 16384), (-1, 740), ("abc", 740)):
        bad = subprocess.run([program, scene, "--pixels", str(w), str(h)],
                             env={}, capture_output=True, timeout=8)
        assert bad.returncode == 64 and not bad.stdout, bad.returncode
    print("PASS 17 opaque scenes, direct window, edits in both panes, two resizes and 5 refusals")


if __name__ == "__main__":
    main(Path(sys.argv[1]).absolute(), Path(__file__).resolve().parent/"reference")
