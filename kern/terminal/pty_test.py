"""Use only private pseudo-terminal slaves and synthetic local fixtures."""
from contextlib import contextmanager
import os
from pathlib import Path
import pty
import select
import signal
import subprocess
import sys
import test_host
import termios
import tty
from time import monotonic

from compare import B, CLEAR, DOWN, HOME, PAGE_DOWN, PAGE_UP, QUIT, TAB, client, frame, synthetic

ENTER = b"\x1b[?1049h\x1b[?25l\x1b[?2004h"
LEAVE = b"\x1b[0m\x1b[?25h\x1b[?2004l\x1b[?1049l"


def read_until(fd, target):
    output = bytearray()
    end = monotonic() + 6
    while len(output) < 4194304:
        left = end - monotonic()
        if left <= 0 or not select.select([fd], [], [], left)[0]:
            break
        output.extend(os.read(fd, 65536))
        if target in output and not select.select([fd], [], [], .04)[0]:
            return bytes(output)
    raise AssertionError((target, bytes(output[-160:])))


class Window:
    def __init__(self, master, slave, child):
        self.master, self.slave, self.child = master, slave, child

    def screen(self, keys=b"", *, resize=None, marker=b"^Q quit"):
        if resize:
            termios.tcsetwinsize(self.slave, resize)
        if keys:
            assert os.write(self.master, keys) == len(keys)
        data = read_until(self.master, marker)
        if not keys and not resize:
            assert data.startswith(ENTER)
        assert CLEAR in data and LEAVE not in data
        assert not termios.tcgetattr(self.slave)[3] & (termios.ECHO | termios.ICANON | termios.ISIG)
        return frame(data[data.rindex(CLEAR):])

    def finish(self, code, keys=b"", sig=None):
        if sig:
            self.child.send_signal(sig)
        if keys:
            os.write(self.master, keys)
        data = read_until(self.master, LEAVE)
        assert data.endswith(LEAVE) and data.count(LEAVE) == 1
        assert self.child.wait(timeout=4) == code
        error = self.child.stderr.read()
        assert bool(error) == (code == 2) and b"\x1b" not in error, error


@contextmanager
def window(root, *args, native=False):
    master, slave = pty.openpty()
    try:
        termios.tcsetwinsize(slave, (22, 120))
        old = termios.tcgetattr(slave)
        cmd = [sys.executable, "-I", "-B", root / "terminal.py", *args]
        if native:
            cmd = [root / ".build/viewer", *args]
            expected = termios.tcgetattr(slave)
            tty.cfmakeraw(expected)
        with subprocess.Popen(cmd, stdin=slave, stdout=slave, stderr=subprocess.PIPE,
                              env={"PATH": ""} if native else None,
                              start_new_session=True, cwd=root) as child:
            try:
                view = Window(master, slave, child)
                if native:
                    view.expected_raw = expected
                yield view
            finally:
                if child.poll() is None:
                    child.terminate()
                    child.wait(timeout=6)
                assert termios.tcgetattr(slave) == old
    finally:
        os.close(slave)
        os.close(master)


def direct(root, store):
    binary = root / ".build/terminal"
    master, slave = pty.openpty()
    try:
        termios.tcsetwinsize(slave, (22, 120))
        tty.setraw(slave)
        for ack, disconnect in ((b"", False), (b"?", False), (b"\x01", True), (b"\x01", False)):
            output = os.dup(slave)
            with subprocess.Popen([binary, store, "--open-view", "--tty", str(slave), str(output)],
                                  pass_fds=(slave, output), stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                                  stderr=subprocess.PIPE, start_new_session=True) as task:
                os.close(output)
                try:
                    assert select.select([task.stdout], [], [], 5)[0]
                    assert task.stdout.read(5) == b"view\n"
                    assert not select.select([master], [], [], .18)[0]
                    task.stdin.write(ack)
                    task.stdin.flush()
                    if not ack:
                        task.stdin.close()
                    if ack != b"\x01":
                        assert task.wait(timeout=5) == 2
                        assert b"startup cancelled" in task.stderr.read()
                        assert not select.select([master], [], [], 0)[0]
                        continue
                    if disconnect:
                        read_until(master, b"^Q quit")
                        task.stdin.close()
                        assert task.wait(timeout=5) == 2
                        assert b"launcher stopped" in task.stderr.read()
                        continue
                    with client(binary, store) as expected:
                        def compare(keys=b"", marker=b"^Q quit", w=120, h=22):
                            if keys:
                                assert os.write(master, keys) == len(keys)
                            assert frame(read_until(master, marker)) == expected(keys, w, h)
                        compare()
                        compare(HOME)
                        compare(PAGE_DOWN[:2])
                        # A CSI prefix survives more than one escape timeout.
                        assert not select.select([master], [], [], .18)[0]
                        compare(PAGE_DOWN[2:])
                        compare(b"\x0f", b"Conversations")
                        os.write(master, b"\x1b")
                        expected(b"\x1b")
                        data = read_until(master, b"^Q quit")
                        assert frame(data[data.rindex(CLEAR):]) == expected(None)
                        termios.tcsetwinsize(slave, (260, 520))
                        compare(w=520, h=260)
                        assert not select.select([master], [], [], .34)[0]
                    os.write(master, QUIT)
                    assert task.wait(timeout=5) == 0 and not task.stderr.read()
                    assert task.stdout.read() == bytes(8)
                finally:
                    if task.poll() is None:
                        task.kill()
    finally:
        os.close(slave)
        os.close(master)
    print("direct viewer PTY: startup gate, launcher loss, framed parity, split CSI, Escape, resize and idle silence")


def supervisor(root, store):
    # No adapter script, inherited environment or Python search path.
    tools = root / "isolated"
    tools.mkdir()
    (tools / ".build").symlink_to(root / ".build")
    with window(tools, store, native=True) as w:
        w.screen()
        assert termios.tcgetattr(w.slave) == w.expected_raw
        w.screen(resize=(17, 80))
        w.screen(b"\x02s", marker=b"Overview")
        w.screen(b"\x1b", marker=b"^Q quit")
        w.finish(0, QUIT)
    with window(tools, store, "2", native=True) as w:
        w.screen()
        tasks = Path(f"/proc/{w.child.pid}/task")
        children = [int(pid) for path in tasks.glob("*/children") for pid in path.read_text().split()]
        assert len(children) == 1
        os.kill(children[0], signal.SIGKILL)
        w.finish(2)
    with window(tools, store, native=True) as w:
        w.screen()
        w.finish(128 + signal.SIGTERM, sig=signal.SIGTERM)
    destination = root / "created"
    folder = root / "source"
    folder.mkdir()
    with window(tools, "--new-workspace", destination, native=True) as w:
        w.screen(marker=b"Enter review")
        w.screen(os.fsencode(folder) + b"\r", marker=b"Enter create")
        assert not destination.exists()
        w.screen(b"\r", marker=b"^Q quit")
        w.finish(0, QUIT)
    assert (destination / "threads.ktb").exists() and not (destination / "sync-id").exists()
    first, left = pty.openpty()
    second, right = pty.openpty()
    try:
        original = termios.tcgetattr(left)
        bad = subprocess.run([tools / ".build/viewer", store], env={"PATH": ""},
                             stdin=left, stdout=right, stderr=subprocess.PIPE, timeout=5)
        assert bad.returncode == 64 and b"one terminal" in bad.stderr
        assert not select.select([first, second], [], [], .05)[0]
        assert termios.tcgetattr(left) == original
    finally:
        for fd in (first, left, second, right):
            os.close(fd)
    print("Slop viewer: empty PATH, creation, resize, Usage, child crash, signal and mismatched PTYs")


def interaction(root, store):
    with window(root, store) as w:
        assert w.screen()[60, 0][1].startswith(" OpenCode  /  11")
        assert w.screen(TAB)[0, 0][0] == b"0;1;38;5;211"
        head = w.screen(HOME)
        assert "emoji 😀" in head[0, 1][1]
        lower = w.screen(PAGE_DOWN)
        assert lower[0, 1] != head[0, 1]
        assert w.screen(PAGE_UP) == head
        assert w.screen(B+b"2"+b"\x1a")[0, 0][1].startswith(" OpenCode")
        assert w.screen(B+b"z", marker=b"^Q quit")[60, 0][1].startswith(" OpenCode")
        assert w.screen(resize=(3, 7), marker=b"Resize")[0, 0][1] == "Resize "
        assert w.screen(resize=(17, 80))[0, 8][1].startswith(" OpenCode")
        assert w.screen(b"\x0f", marker=b"Conversations")[2, 0][1] == "Conversations"
        result = w.screen(b"QUOTE"+DOWN, marker=b"QUOTE")
        assert result[2, 4][1].startswith("› OpenCode  /  51")
        assert "51" in w.screen(b"\r")[0, 10][1]
        assert w.screen(b"\x1b[200~"+QUIT+TAB+b"\x1b[201~")[0, 10][0] == b"0;1;38;5;211"
        w.finish(0, QUIT)
    print("terminal PTY: real key bytes, resized grid, search, open, paste isolation and quit")


def restore(root, store):
    for sig in (signal.SIGTERM, signal.SIGHUP, signal.SIGINT, signal.SIGQUIT, signal.SIGTSTP):
        with window(root, store, "2") as w:
            w.screen()
            w.finish(128 + sig, sig=sig)
    for key in (b"\x03", b"\x17"):
        with window(root, store, "2") as w:
            w.screen()
            w.finish(0, key)
    with window(root, store, "2", "2") as w:
        w.finish(2)
    broken = synthetic(root, "broken")
    with window(root, broken) as w:
        w.screen()
        (broken / "messages.ktb").write_bytes(b"truncated")
        w.finish(2, b"\x12")
    result = subprocess.run([sys.executable, "-I", root / "terminal.py", store],
                            input=QUIT, capture_output=True, timeout=5)
    assert result.returncode == 64 and not result.stdout and b"\x1b" not in result.stderr
    print("terminal PTY: exact mode, cursor, paste and screen restore on signals, close and failed loads")


if __name__ == "__main__":
    root = Path(sys.argv[1])
    test_host.fixture(root, delivery=False)
    store = synthetic(root, "pty")
    before = {p.name: p.read_bytes() for p in store.iterdir() if p.name != "lock"}
    supervisor(root, store)
    direct(root, store)
    interaction(root, store)
    restore(root, store)
    assert {p.name: p.read_bytes() for p in store.iterdir() if p.name != "lock"} == before
