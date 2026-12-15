#!/usr/bin/env python3
"""POSIX adapter for the offline terminal task. No store or keyboard policy."""
from contextlib import ExitStack, contextmanager, nullcontext
import os
from pathlib import Path
import re
import select
import signal
import stat
from struct import pack, unpack
import subprocess
import sys
import termios
from time import monotonic_ns, time_ns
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


class Picks:
    """Open user-selected files and publish opaque native tables under the session slot lock."""

    def __init__(self, private, store, workspace):
        self.private, self.store, self.workspace = private, store, workspace

    def path(self, slot, thread):
        return self.private / f"{self.workspace}.terminal.{slot}.files.{thread}.ktb"

    def queued(self, slot, thread, selection):
        if not re.fullmatch(rb"[0-9a-f]{64}", selection):
            raise ValueError("Invalid queue selection")
        return self.private / f"{self.workspace}.terminal.{slot}.queued.{thread}.{selection.decode()}.ktb"

    def verify(self, slot, thread, project, selection, count, image, *, accepted=False):
        # Verify the actual stored bytes with the native reader. The name
        # alone is never evidence of the contents or of a matching scope.
        cmd = [TASK.with_name("store"), self.store, "pick-files", str(thread), str(project),
               str(slot), self.workspace]
        query = pack("<III", len(image), 0, 0) + bytes(64) + image
        out = subprocess.run(cmd, input=query, capture_output=True, check=True, timeout=15).stdout
        return self.verified(out, selection, count, accepted)

    def listing(self, path, slot, thread, project, verb):
        cmd = [TASK.with_name("store"), self.store, verb, str(thread), str(project),
               str(slot), self.workspace]
        with self.opened(path, True) as (source, _):
            out = subprocess.run(cmd, stdin=source, capture_output=True, check=True, timeout=15).stdout
        if not 76 <= len(out) <= 32768:
            raise ValueError("Invalid file list")
        count, length, stale = unpack("<III", out[:12])
        if count > 100 or (count == 0 and length != 272) or length != len(out) or stale > 1:
            raise ValueError("Invalid file list")
        return out

    def review(self, slot, thread, project, entry):
        path = self.queued(slot, thread, entry.selection)
        out = self.listing(path, slot, thread, project, "pick-review")
        return self.verified(out, entry.selection, entry.files, False)

    @staticmethod
    def verified(out, selection, count, accepted):
        if (not 76 <= len(out) <= 32768 or out[12:76] != selection
                or unpack("<III", out[:12]) != (count, len(out), int(accepted))):
            raise ValueError("Queued file selection changed")
        return out

    @staticmethod
    def read(path, private=False):
        with Picks.opened(path, private) as (source, size):
            data = source.read(size + 1)
            if len(data) != size:
                raise ValueError("File changed")
            return data

    @staticmethod
    @contextmanager
    def opened(path, private):
        before = path.lstat()
        if not stat.S_ISREG(before.st_mode) or before.st_size > 16777216:
            raise ValueError("Expected a regular file within the turn limit")
        if private and (before.st_uid != os.getuid() or before.st_nlink != 1
                        or stat.S_IMODE(before.st_mode) != 0o600 or not before.st_size):
            raise ValueError("Invalid private file")
        with os.fdopen(os.open(path, os.O_RDONLY | os.O_NOFOLLOW | os.O_NONBLOCK), "rb") as source:
            opened = os.fstat(source.fileno())
            if not stat.S_ISREG(opened.st_mode) or not os.path.samestat(before, opened):
                raise ValueError("File changed")
            yield source, before.st_size
            after = os.fstat(source.fileno())
            if (source.tell() != before.st_size or after.st_mtime_ns != before.st_mtime_ns
                    or after.st_ctime_ns != before.st_ctime_ns or after.st_size != before.st_size):
                raise ValueError("File changed")
            if not os.path.samestat(after, path.lstat()):
                raise ValueError("File replaced")

    def publish(self, path, old, new):
        if len(new) > 16777216:
            raise ValueError("Oversized private table")
        if old:
            if old != self.read(path, True):
                raise ValueError("Selection changed")
        elif os.path.lexists(path):
            raise ValueError("Selection appeared")
        if new:
            import tempfile
            with tempfile.NamedTemporaryFile(dir=self.private, prefix=".picked-", delete=False) as tmp:
                try:
                    tmp.write(new)
                    tmp.flush()
                    os.fsync(tmp.fileno())
                    os.replace(tmp.name, path)
                finally:
                    Path(tmp.name).unlink(missing_ok=True)
        else:
            path.unlink()
        folder = os.open(self.private, os.O_RDONLY | os.O_DIRECTORY | os.O_NOFOLLOW)
        try:
            os.fsync(folder)
        finally:
            os.close(folder)

    def retire_copy(self, slot, thread, project, token, deadline):
        path = self.queued(slot, thread, token)
        image = self.read(path, True)
        cmd = [TASK.with_name("store"), self.store, "pick-saved", str(thread), str(project),
               str(slot), self.workspace]
        left = deadline - monotonic_ns()
        if left <= 0:
            return
        proof = subprocess.run(cmd, input=image, capture_output=True, check=True, timeout=left/1e9)
        if not proof.stderr and proof.stdout == token:
            self.publish(path, image, b"")

    def change(self, slot, thread, project, drop, claim, raw):
        path = self.path(slot, thread)
        if not raw and not drop:
            try:
                path.lstat()
            except FileNotFoundError:
                return pack("<III", 0, 76, 0) + bytes(64)
            return self.listing(path, slot, thread, project, "pick-list")
        try:
            old = self.read(path, True)
        except FileNotFoundError:
            old = b""
        scope = [str(thread), str(project), str(slot), self.workspace]

        def call(verb, data):
            return subprocess.run([TASK.with_name("store"), self.store, verb, *scope], input=data,
                                  capture_output=True, check=True, timeout=15).stdout

        name, content = b"", b""
        if 101 <= drop <= 202:
            if len(raw) != 96:
                raise ValueError("Missing retry receipt")
            content = raw
        elif raw:
            user = raw.decode()
            if any(ord(c) < 32 or 127 <= ord(c) <= 159 for c in user) or user.endswith("/"):
                raise ValueError("Invalid path")
            source = Path(user)
            if not source.is_absolute():
                source = Path(call("pick-root", b"").decode()) / source
            name, content = source.name.encode(), self.read(source)
        request = pack("<III", len(old), len(name), drop) + claim + old + name + content
        out = call("pick-files", request)
        count, n, _ = unpack("<III", out[:12]) if len(out) >= 76 else (101, 0, 0)
        if not 76 <= n <= min(len(out), 32768) or count > 100:
            raise ValueError("Invalid file list")
        # An exclusion without additions has a receipt and 100 choices.
        if not count and n not in (76, 272):
            raise ValueError("Invalid saved selection")
        if (count > 0 or n == 272) != bool(out[n:]):
            raise ValueError("Missing replacement")
        self.publish(path, old, out[n:])
        return out[:n]

    def relay(self, task, length):
        if length > 4095:
            raise ValueError("Oversized file path")
        header = task.stdout.read(88 + length)
        if len(header) != 88 + length:
            raise OSError("Short file request")
        slot, drop, thread, project = unpack("<IIQQ", header[:24])
        if not 1 <= slot <= 16 or not thread or not project or drop > 203 or (drop == 203 and length):
            raise ValueError("Invalid file request")
        try:
            data = self.change(slot, thread, project, drop, header[24:88], header[88:])
        except (OSError, ValueError, subprocess.SubprocessError):
            data = b""
        task.stdin.write(pack("<I", len(data)) + data)
        task.stdin.flush()


def exchange(task, size, data=b"", expired=False):
    task.stdin.write(pack("<III", *size, 4097 if expired else len(data)) + data)
    task.stdin.flush()
    transport = getattr(task, "transport", None)
    while True:
        header = task.stdout.read(8)
        if len(header) != 8:
            if task.stderr and task.wait(timeout=2) == 2:
                reason = diagnostic(task.stderr.read(241))
                if reason and "workspace" in reason.lower():
                    raise WorkspaceError(reason)
            raise OSError("terminal task stopped")
        length, pending = unpack("<II", header)
        if length == 0xfffffffd and pending == 0:
            task.stdin.write(pack("<Q", time_ns() // 1_000_000_000))
            task.stdin.flush()
            continue
        if length == 0xfffffffe and getattr(task, "picks", None):
            task.picks.relay(task, pending)
            continue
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
    return pending


def first_workspace(store):
    with subprocess.Popen([TASK, store, "--new-workspace"], stdin=subprocess.PIPE,
                          stdout=subprocess.PIPE, stderr=subprocess.PIPE, restore_signals=False) as task:
        try:
            result = interact(task)
            if result is None:
                return False
            if task.wait(timeout=2):
                raise WorkspaceError("Check the workspace before opening it again.")
            return result == 2
        finally:
            if task.poll() is None:
                task.kill()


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


def check_private(private, store):
    if private.resolve().is_relative_to(Path(store).resolve()):
        raise ValueError
    try:
        entry = private.lstat()
    except FileNotFoundError:
        return
    if entry.st_uid != os.getuid() or entry.st_mode != (stat.S_IFDIR | 0o700):
        raise ValueError


@contextmanager
def slot_worker(private, workspace, slot, source, sink):
    with subprocess.Popen([TASK.with_name("session"), private, workspace, "terminal", slot, "panes"],
                          stdin=source, stdout=sink, stderr=subprocess.DEVNULL) as worker:
        try:
            yield worker
        finally:
            if worker.stdin is not None:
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


class WorkspaceError(Exception):
    pass


def diagnostic(raw):
    reason = raw.removesuffix(b"\n").decode("ascii", errors="replace")
    if 1 <= len(reason) <= 240 and reason.isascii() and reason.isprintable():
        return reason
    return None


def startup_reply(task, editing):
    """Wait for the locked workspace result before starting any session."""
    size = 33 if editing else 5
    reply = bytearray()
    end = monotonic_ns() + 15_000_000_000
    while len(reply) < size:
        left = end - monotonic_ns()
        if left <= 0 or not select.select([task.stdout], [], [], left/1e9)[0]:
            raise WorkspaceError("Cannot verify the workspace. Check the workspace lock.")
        part = os.read(task.stdout.fileno(), size-len(reply))
        if not part:
            reason = diagnostic(task.stderr.read(241)) if task.wait(timeout=2) == 2 else None
            raise WorkspaceError(reason or "Cannot verify the workspace. Check the terminal build and store.")
        reply.extend(part)
    if editing and re.fullmatch(rb"[0-9a-f]{32}\n", reply):
        return reply[:-1].decode("ascii")
    if not editing and reply == b"view\n":
        return None
    raise WorkspaceError("Unexpected workspace reply. Check the terminal build.")


def pipe(stack):
    reader, writer = os.pipe()
    return (stack.enter_context(os.fdopen(reader, "rb", buffering=0)),
            stack.enter_context(os.fdopen(writer, "wb", buffering=0)))


def private_channels(stack, private, store, delivery):
    check_private(private, store)
    source, tx = pipe(stack)
    rx, sink = pipe(stack)
    mode = "--edit"
    if delivery:
        mode = "--deliver-review" if len(delivery) > 3 and delivery[3] else "--deliver"
    extra = [mode, str(tx.fileno()), str(rx.fileno()), "--open"]
    if delivery:
        extra.append(delivery[0])
    extra.extend(["--rewind", TASK.with_name("rewind").absolute(), private.absolute()])
    return extra, (tx, rx), (source, sink)


@contextmanager
def launch(private, slot, args, delivery=None, *, interactive=False):
    with ExitStack() as stack:
        extra, channels, session_ends = ["--open-view"], (), ()
        if private is not None:
            extra, channels, session_ends = private_channels(stack, private, args[0], delivery)
        elif delivery:
            raise ValueError
        task = stack.enter_context(subprocess.Popen(
            [TASK, args[0], *extra, *args[1:]], stdin=subprocess.PIPE, stdout=subprocess.PIPE,
            stderr=subprocess.PIPE, pass_fds=tuple(p.fileno() for p in channels), restore_signals=False))
        try:
            for descriptor in channels:
                descriptor.close()
            workspace = startup_reply(task, private is not None)
            if interactive:
                stack.enter_context(session())
            task.transport = None
            task.picks = None
            if private is not None:
                stack.enter_context(slot_worker(private, workspace, slot, *session_ends))
                for descriptor in session_ends:
                    descriptor.close()
                task.picks = Picks(private, args[0], workspace)
                if delivery:
                    adapter = delivery_api().Transport(args[0], private, workspace, *delivery)
                    stack.callback(adapter.close)
                    adapter.picks = task.picks
                    task.transport = adapter
            yield task
        finally:
            if task.poll() is None:
                task.kill()


def main(args):
    try:
        delivery = None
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
        creating = "--new-workspace" in args
        if creating:
            if delivery or args.index("--new-workspace") != len(args)-2 or not Path(args[-1]).is_absolute():
                raise ValueError
            args = [*args[:-2], args[-1]]
        private, slot, args = options(args)
        if creating and len(args) != 1:
            raise ValueError
        if creating and private:
            check_private(private, args[0])
    except (ValueError, OSError):
        print("usage: terminal.py [--edit PRIVATE [--slot N] [--send PROFILE /path/to/executable [--preview] [--review-grok]]] STORE [THREAD ...]\n"
              "       terminal.py [--edit PRIVATE [--slot N]] --new-workspace /absolute/store", file=sys.stderr)
        return 64
    if not os.isatty(0) or not os.isatty(1) or os.fstat(0).st_rdev != os.fstat(1).st_rdev:
        print("Use one terminal for input and output.", file=sys.stderr)
        return 64
    try:
        with session() if creating else nullcontext():
            if creating and not first_workspace(args[0]):
                return 0
            with launch(private, slot, args, delivery, interactive=not creating) as task:
                interact(task)
                return task.wait(timeout=2)
    except WorkspaceError as error:
        print(f"P3 Code: {error}", file=sys.stderr)
        return 2
    except Interrupted as error:
        return 128 + error.args[0]
    except (OSError, ValueError, termios.error, subprocess.SubprocessError):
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
