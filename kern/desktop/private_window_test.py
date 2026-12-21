"""Run the native window and Metal session on a private Wayland socket."""

from contextlib import contextmanager
import os
from pathlib import Path
import socket
import subprocess
import sys
import tempfile
import time

from pixel_test import image, render
from wayland_test import configure, expect, keyboard, maps, message, string

SAMPLE_ID = "d9399ccca25e7c6887a87f41e38d48b1"
REF = Path(__file__).resolve().parent/"reference/split-black.kn"
LAYOUT = subprocess.check_output(["xkbcli", "compile-keymap", "--layout", "us,de"], timeout=5) + bytes(1)


class Window:
    def __init__(self, child, peer, clipboard=False, size=(1120, 740)):
        self.size = size
        self.child = child
        self.peer = peer
        self.slot = 14 if clipboard else 12
        self.slots = (14, 17, 20) if clipboard else (12, 15, 18)
        if clipboard:
            expect(peer, message(2, 0, 33, string(b"wl_seat"), 5, 3),
                   message(2, 0, 61, string(b"wl_data_device_manager"), 3, 12),
                   message(12, 1, 13, 3))
        self.initial = self.frame()
        if clipboard:
            peer.sendall(message(3, 0, 2))
            expect(peer, message(3, 1, 11))
        else:
            keyboard(peer)
        maps(peer, LAYOUT)
        peer.sendall(message(11, 1, 3, 8, 0))

    def frame(self):
        return image(self.peer, *self.size, self.slot)

    def key(self, code, mods=0, group=0):
        self.peer.sendall(message(11, 4, 2, mods, 0, 0, group)
                          + message(11, 3, 4, 5, code, 1) + message(11, 3, 6, 7, code, 0))
        return self.frame()

    def ping(self):
        self.peer.sendall(message(6, 0, 123))
        expect(self.peer, message(6, 3, 123))

    def close(self, expected=0):
        self.peer.sendall(message(10, 1))
        out, err = self.child.communicate(timeout=12)
        assert self.child.returncode == expected and not out, (self.child.returncode, err)
        if not expected:
            assert not err, err
        return err


@contextmanager
def window(program, root, private, *, args=None, refused=False, slot=1, clipboard=False, size=(1120, 740), bus=None):
    with tempfile.TemporaryDirectory(dir=root) as folder, socket.socket(socket.AF_UNIX) as listener:
        listener.settimeout(10)
        listener.bind(folder+"/display")
        listener.listen()
        env = {"XDG_RUNTIME_DIR": folder, "WAYLAND_DISPLAY": "display"}
        if bus is not None:
            env["DBUS_SESSION_BUS_ADDRESS"] = bus
        command = [program, *(args or ["--private", private])]
        with subprocess.Popen(command, cwd=root, env=env, stdin=subprocess.DEVNULL,
                              stdout=subprocess.PIPE, stderr=subprocess.PIPE) as child:
            try:
                with listener.accept()[0] as peer:
                    peer.settimeout(10)
                    if refused:
                        assert not peer.recv(1)
                        out, err = child.communicate(timeout=5)
                        assert child.returncode == 75 and not out, (child.returncode, err)
                        yield err
                        return
                    expect(peer, message(1, 1, 2), message(1, 0, 3))
                    if command[1] == "--new-workspace":
                        configure(peer, minimum=True, title=b"P3 Code (new workspace)")
                    elif command[1] == "--workspace":
                        title = f"P3 Code (local workspace, private session {slot})".encode()
                        configure(peer, minimum=True, title=title)
                    elif command[1] == "--store":
                        configure(peer, minimum=True, title=b"P3 Code (read-only snapshot)")
                    else:
                        configure(peer, minimum=True)
                    if clipboard:
                        peer.sendall(message(2, 0, 33, string(b"wl_seat"), 9)
                                     + message(2, 0, 61, string(b"wl_data_device_manager"), 3))
                    peer.sendall(message(10, 0, *size, 0) + message(9, 0, 6))
                    expect(peer, message(9, 4, 6), message(1, 0, 11))
                    peer.sendall(message(11, 0, 0) + message(1, 1, 11))
                    yield Window(child, peer, clipboard, size)
                    assert child.poll() is not None
            finally:
                if child.poll() is None:
                    child.kill()


def close_prompt(w):
    w.peer.sendall(message(10, 1))
    return w.frame()


def confirm_discard(w):
    width, height = w.size
    x = (width+min(400, width-16))//2-82
    y = (height-208)//2+168
    w.peer.sendall(message(7, 0, 19, 8, x*256, y*256) + message(7, 3, 20, 21, 272, 1)
                   + message(7, 3, 22, 23, 272, 0))
    out, err = w.child.communicate(timeout=10)
    assert w.child.returncode == 75 and not out, (w.child.returncode, err)
    return err


def session(program, private, data, identity=SAMPLE_ID, slot=1):
    return subprocess.run([program.with_name("session"), private, identity, "desktop", str(slot)],
                          env={}, input=data, capture_output=True, check=True, timeout=10).stdout


def wait_file(path, previous=None):
    until = time.monotonic()+8
    while time.monotonic() < until:
        if path.is_file() and path.read_bytes() != previous:
            return path.read_bytes()
        time.sleep(.02)
    raise TimeoutError("no private checkpoint")


def roundtrip(program, root):
    private = root/"drafts"
    snapshot = private/f"{SAMPLE_ID}.desktop.1.ktb"
    original = render(program, REF)
    with window(program, root, private) as w:
        assert w.initial == original
        with window(program, root, private, refused=True) as err:
            assert b"session in use" in err, err
        w.ping()
        assert not snapshot.exists()
        w.key(30, 4)
        w.key(39, group=1)
        w.key(28, 1)
        w.key(30)
        selected = w.key(105, 1)
        w.close()
    assert snapshot.stat().st_mode & 0o777 == 0o600
    assert private.stat().st_mode & 0o777 == 0o700
    rows = session(program, private, b"list\n")
    assert rows.endswith(b"1 7 0 2 4 3 4\n"+ "ö\na".encode()), rows
    with window(program, root, private) as w:
        assert w.initial == selected
        w.close()
    assert session(program, private, b"list\n") == rows
    with window(program, root, private) as w:
        w.key(30, 4)
        empty = w.key(14)
        w.close()
    with window(program, root, private) as w:
        assert w.initial == empty
        w.close()
    print("PASS first launch, slot exclusion, directed UTF-8 selection, newline, close flush and durable clear")


def autosave(program, root):
    private = root/"autosave"
    snapshot = private/f"{SAMPLE_ID}.desktop.1.ktb"
    with window(program, root, private) as w:
        w.key(30, 4)
        # Selection alone can publish a checkpoint on a slower renderer.
        # Wait for both writes before simulating the compositor crash.
        selected = wait_file(snapshot)
        edited = w.key(48)
        saved = wait_file(snapshot, selected)
        w.ping()
        w.child.kill()
        w.child.wait(timeout=5)
    # The file worker releases the lock when the compositor client disappears.
    import fcntl
    lock = snapshot.with_suffix(".lock")
    with lock.open() as handle:
        until = time.monotonic()+5
        while True:
            try:
                fcntl.flock(handle, fcntl.LOCK_EX | fcntl.LOCK_NB)
                break
            except BlockingIOError:
                if time.monotonic() > until:
                    raise
                time.sleep(.01)
    assert snapshot.read_bytes() == saved
    with window(program, root, private) as w:
        assert w.initial == edited
        w.close()
    snapshot.write_bytes(saved[:12])
    with window(program, root, private, refused=True) as err:
        assert err
    assert snapshot.read_bytes() == saved[:12]
    print("PASS autosave, killed window, worker lock release, recovery and damaged file refusal")


def stalled(program, root):
    import signal
    private = root/"delayed"
    with window(program, root, private) as w:
        owners = Path(f"/proc/{w.child.pid}/task/{w.child.pid}/children").read_text().split()
        assert len(owners) == 1
        pid = int(owners[0])
        os.kill(pid, signal.SIGSTOP)
        try:
            w.key(30)
            time.sleep(.55)
            w.ping()
            final = w.key(48)
            w.ping()
        finally:
            os.kill(pid, signal.SIGCONT)
        w.close()
    rows = session(program, private, b"list\n")
    assert rows.startswith(b"ready 1 2 2\n") and rows.endswith(b"Keep this draft.ab"), rows
    with window(program, root, private) as w:
        assert w.initial == final
        w.close()
    print("PASS responsive window during paused save, newer generation persisted on close")


def stopped_shutdown(program, root):
    import signal
    private = root/"stopped"
    with window(program, root, private) as w:
        owner, = Path(f"/proc/{w.child.pid}/task/{w.child.pid}/children").read_text().split()
        pid = int(owner)
        os.kill(pid, signal.SIGSTOP)
        try:
            for _ in range(100):
                if "T (stopped)" in Path(f"/proc/{pid}/status").read_text():
                    break
                time.sleep(.01)
            else:
                raise AssertionError("worker did not stop")
            start = time.monotonic()
            w.close(75)
            assert time.monotonic() - start < 4
        finally:
            if w.child.poll() is None:
                os.kill(pid, signal.SIGCONT)
    with window(program, root, private) as w:
        w.close()
    print("PASS bounded shutdown of a stopped worker and immediate slot reuse")


def conflict(program, root):
    private = root/"conflict"
    other = root/"replacement"
    rows = session(program, other, b"put 0 1 7 0 2 0 4 4\nsafe")
    assert rows.endswith(b"ok 1 1\n")
    name = f"{SAMPLE_ID}.desktop.1.ktb"
    with window(program, root, private) as w:
        os.replace(other/name, private/name)
        edited = w.key(30)
        warning = w.frame()
        assert warning != edited and warning[26*4480:] == edited[26*4480:]
        w.ping()
        w.peer.sendall(message(10, 1))
        assert w.frame() != warning
        w.ping()
        assert b"save unconfirmed" in w.close(75)
    assert session(program, private, b"list\n").endswith(b"1 7 0 2 0 4 4\nsafe")
    print("PASS stale save preserves replacement, visible warning and confirmed discard")


def explicit(program, root):
    private = root/"scoped"
    custom = root/"snapshot.kn"
    custom.write_text(REF.read_text().replace('"Keep this draft."', '""'))
    workspace = "0123456789abcdef"*2
    rows = session(program, private, b"put 0 1 7 0 1 2 1 3\nabcput 1 1 6 0 2 1 1 1\np", workspace, 3)
    assert rows.endswith(b"ok 2 2\n")
    args = [custom, "--private", private, workspace, "3"]
    with window(program, root, private, args=args) as w:
        assert w.initial != render(program, custom)
        edited = w.key(44)
        w.close()
    rows = session(program, private, b"list\n", workspace, 3)
    assert b"1 7 0 2 2 2 3\nazc" in rows and b"1 6 0 2 1 1 1\np" in rows, rows
    with window(program, root, private, args=args) as w:
        assert w.initial == edited
        w.close()
    assert not list(private.glob(f"{SAMPLE_ID}.*"))
    private.chmod(0o755)
    with window(program, root, private, args=args, refused=True) as err:
        assert b"private directory" in err
    print("PASS explicit identity and slot, pane rematch, parked thread, directory mode refusal")


def main(program):
    with tempfile.TemporaryDirectory(dir="/tmp") as folder:
        root = Path(folder)
        roundtrip(program, root)
        autosave(program, root)
        stalled(program, root)
        stopped_shutdown(program, root)
        conflict(program, root)
        explicit(program, root)


if __name__ == "__main__":
    main(Path(sys.argv[1]).absolute())
