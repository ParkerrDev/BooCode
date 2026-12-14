#!/usr/bin/env python3
"""POSIX adapter for the offline terminal task. No store or keyboard policy."""
from contextlib import contextmanager
import os
from pathlib import Path
import select
import signal
from struct import pack, unpack
import subprocess
import sys
import termios
import tty

TASK = Path(__file__).resolve().parent / ".build/terminal"
ENTER = b"\x1b[?1049h\x1b[?25l\x1b[?2004h"
LEAVE = b"\x1b[0m\x1b[?25h\x1b[?2004l\x1b[?1049l"
EXITS = (signal.SIGHUP, signal.SIGTERM, signal.SIGINT, signal.SIGQUIT, signal.SIGTSTP)


class Interrupted(Exception):
    pass


def interrupt(number, _frame):
    raise Interrupted(number)


def write(data):
    rest = memoryview(data)
    while rest:
        n = os.write(1, rest)
        if not n:
            raise OSError("terminal output stopped")
        rest = rest[n:]


@contextmanager
def session():
    original = termios.tcgetattr(0)
    previous = {s: signal.signal(s, interrupt) for s in EXITS}
    try:
        tty.setraw(0, termios.TCSANOW)
        write(ENTER)
        yield
    finally:
        for s in EXITS:
            signal.signal(s, signal.SIG_IGN)
        try:
            try:
                termios.tcsetattr(0, termios.TCSANOW, original)
            finally:
                write(LEAVE)
        finally:
            for s, handler in previous.items():
                signal.signal(s, handler)


def exchange(task, size, data=b"", expired=False):
    task.stdin.write(pack("<III", *size, 4097 if expired else len(data)) + data)
    task.stdin.flush()
    header = task.stdout.read(8)
    if len(header) != 8:
        raise OSError("terminal task stopped")
    length, pending = unpack("<II", header)
    if length > 4194304 or pending > 2:
        raise OSError("invalid frame")
    frame = task.stdout.read(length)
    if len(frame) != length:
        raise OSError("short frame")
    write(frame)
    return length, pending


def interact(task):
    size = os.get_terminal_size(0)
    length, pending = exchange(task, size)
    while length:
        # Reading the PTY size also works on a slave without a controlling
        # process group, which receives no SIGWINCH.
        ready, _, _ = select.select([0, task.stdout], [], [], .05 if pending else .15)
        current = os.get_terminal_size(0)
        if task.stdout in ready:
            raise OSError("terminal task stopped")
        if 0 in ready:
            data = os.read(0, 4096)
            if not data:
                return
            length, pending = exchange(task, current, data)
        elif current != size or pending:
            length, pending = exchange(task, current, expired=bool(pending))
        size = current


def main(args):
    if not 1 <= len(args) <= 5:
        print("usage: terminal.py STORE [THREAD ...]", file=sys.stderr)
        return 64
    if not os.isatty(0) or not os.isatty(1) or os.fstat(0).st_rdev != os.fstat(1).st_rdev:
        print("Use one terminal for input and output.", file=sys.stderr)
        return 64
    try:
        with subprocess.Popen([TASK, *args], stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                              stderr=subprocess.DEVNULL) as task:
            try:
                with session():
                    interact(task)
                return task.wait(timeout=2)
            finally:
                if task.poll() is None:
                    task.kill()
    except Interrupted as error:
        return 128 + error.args[0]
    except (OSError, termios.error, subprocess.SubprocessError):
        print("Cannot display the workspace. Check the terminal build, store and thread IDs.", file=sys.stderr)
        return 2


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
