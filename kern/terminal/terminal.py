#!/usr/bin/env python3
"""POSIX adapter for the offline terminal task. No store or keyboard policy."""
from contextlib import contextmanager
import os
from pathlib import Path
import re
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
    transport = getattr(task, "transport", None)
    while True:
        header = task.stdout.read(8)
        if len(header) != 8:
            raise OSError("terminal task stopped")
        length, pending = unpack("<II", header)
        if length != 0xffffffff or not transport:
            break
        transport.relay(task, pending)
    if length > 4194304 or pending > (5 if transport else 2):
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
        ready, _, _ = select.select([0, task.stdout], [], [], .05 if pending & 1 else .15)
        current = os.get_terminal_size(0)
        if task.stdout in ready:
            raise OSError("terminal task stopped")
        if 0 in ready:
            data = os.read(0, 4096)
            if not data:
                return
            length, pending = exchange(task, current, data)
        elif current != size or pending:
            length, pending = exchange(task, current, expired=bool(pending & 1))
        size = current


def options(args):
    private, slot = None, "0"
    if len(args) >= 3 and args[0] == "--edit":
        private, args = Path(args[1]).absolute(), args[2:]
        if len(args) >= 3 and args[0] == "--slot":
            slot, args = args[1], args[2:]
            if not re.fullmatch(r"[1-9]|1[0-6]", slot):
                raise ValueError
    if not 1 <= len(args) <= 5 or any(a.startswith("--") for a in args):
        raise ValueError
    return private, slot, args


@contextmanager
def connection(private, slot, store):
    if private is None:
        yield [], ()
        return
    if (private.resolve().is_relative_to(Path(store).resolve()) or private.is_symlink()
            or (private.exists() and private.stat().st_uid != os.getuid())):
        raise ValueError
    identity = subprocess.run([TASK.with_name("store"), store, "workspace-id"],
                              stdin=subprocess.DEVNULL, capture_output=True, timeout=15, check=True)
    if not re.fullmatch(rb"[0-9a-f]{32}\n", identity.stdout):
        raise ValueError
    workspace = identity.stdout[:-1].decode("ascii")
    with subprocess.Popen([TASK.with_name("session"), private, workspace, "terminal", slot],
                          stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL) as worker:
        try:
            pipes = worker.stdin.fileno(), worker.stdout.fileno()
            yield ["--edit", *map(str, pipes), workspace], pipes
        finally:
            worker.stdin.close()
            worker.stdout.close()
            try:
                worker.wait(timeout=2)
            except subprocess.TimeoutExpired:
                worker.kill()


def delivery_api():
    # Viewer and editor-only sessions do not import the delivery stack.
    sys.path.insert(0, str(TASK.parent.parent))
    try:
        import transport
        return transport
    finally:
        sys.path.pop(0)


@contextmanager
def launch(private, slot, args, delivery=None, rewind=False):
    with connection(private, slot, args[0]) as (extra, pipes):
        adapter = None
        if rewind:
            if delivery or private is None:
                raise ValueError
            sys.path.insert(0, str(TASK.parent.parent))
            try:
                from rewind_wire import Rewind
            finally:
                sys.path.pop(0)
            adapter = Rewind(TASK.with_name("rewind"), args[0], private, extra[-1])
            extra[0] = "--rewind"
        if delivery:
            adapter = delivery_api().Transport(args[0], private, extra[-1], *delivery)
            mode = "--deliver-review" if adapter.review_grok else "--deliver"
            extra = [mode, *extra[1:], delivery[0]]
        command = [TASK, args[0], *extra, *args[1:]]
        with subprocess.Popen(command, stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                              stderr=subprocess.DEVNULL, pass_fds=pipes, restore_signals=False) as task:
            try:
                task.transport = adapter
                yield task
            finally:
                if task.poll() is None:
                    task.kill()
                if adapter:
                    adapter.close()


def main(args):
    try:
        delivery = None
        rewind = "--rewind" in args
        if rewind:
            index = args.index("--rewind")
            if ("--send" in args or index not in (2, 4) or args[0] != "--edit"
                    or (index == 4 and args[2] != "--slot")):
                raise ValueError
            args = args[:index] + args[index+1:]
        if "--send" in args:
            index = args.index("--send")
            if (index not in (2, 4) or args[0] != "--edit" or len(args) < index+4
                    or (index == 4 and args[2] != "--slot")):
                raise ValueError
            profile, program = args[index+1:index+3]
            path = Path(program)
            if (not path.is_absolute() or profile not in delivery_api().PRESETS
                    or not path.is_file() or not os.access(path, os.X_OK)):
                raise ValueError
            preview = args[index+3] == "--preview"
            end = index + 3 + int(preview)
            review = args[end:end+1] == ["--review-grok"]
            if review and profile != "Grok":
                raise ValueError
            delivery = profile, path, preview, review
            args = args[:index] + args[end+int(review):]
        private, slot, args = options(args)
    except ValueError:
        print("usage: terminal.py [--edit PRIVATE [--slot N] [--rewind | --send PROFILE /path/to/executable [--preview] [--review-grok]]] STORE [THREAD ...]", file=sys.stderr)
        return 64
    if not os.isatty(0) or not os.isatty(1) or os.fstat(0).st_rdev != os.fstat(1).st_rdev:
        print("Use one terminal for input and output.", file=sys.stderr)
        return 64
    try:
        with session(), launch(private, slot, args, delivery, rewind) as task:
            interact(task)
            return task.wait(timeout=2)
    except Interrupted as error:
        return 128 + error.args[0]
    except (OSError, ValueError, termios.error, subprocess.SubprocessError):
        if rewind:
            print("Rewind interrupted. Reopen the saved layout before trying again.", file=sys.stderr)
            return 2
        if delivery:
            print("Delivery interrupted. Reopen the same slot to check before sending.", file=sys.stderr)
            return 2
        if private is not None:
            print("Cannot edit. Check the workspace, thread IDs, private directory and session slot.", file=sys.stderr)
            return 2
        print("Cannot display the workspace. Check the terminal build, store and thread IDs.", file=sys.stderr)
        return 2


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
