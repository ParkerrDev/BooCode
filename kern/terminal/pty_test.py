"""Use only private pseudo-terminal slaves and synthetic local fixtures."""
from contextlib import contextmanager
import os
from pathlib import Path
import pty
import select
import shutil
import signal
import subprocess
import sys
import termios
from time import monotonic

from compare import B, CLEAR, DOWN, HERE, HOME, PAGE_DOWN, PAGE_UP, QUIT, TAB, frame, synthetic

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
def window(root, *args):
    master, slave = pty.openpty()
    try:
        termios.tcsetwinsize(slave, (22, 120))
        old = termios.tcgetattr(slave)
        cmd = [sys.executable, "-I", "-B", root / "terminal.py", *args]
        with subprocess.Popen(cmd, stdin=slave, stdout=slave, stderr=subprocess.PIPE,
                              start_new_session=True, cwd=root) as child:
            try:
                yield Window(master, slave, child)
            finally:
                if child.poll() is None:
                    child.terminate()
                    child.wait(timeout=6)
                assert termios.tcgetattr(slave) == old
    finally:
        os.close(slave)
        os.close(master)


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
    shutil.copyfile(HERE / "terminal.py", root / "terminal.py")
    store = synthetic(root, "pty")
    before = {p.name: p.read_bytes() for p in store.iterdir() if p.name != "lock"}
    interaction(root, store)
    restore(root, store)
    assert {p.name: p.read_bytes() for p in store.iterdir() if p.name != "lock"} == before
