"""Reference adapter for framed tests and simulated host failures."""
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
from time import monotonic_ns
import tty

BASE = Path(__file__).resolve().parent
TASK = (BASE.parent if __package__ else BASE) / ".build/terminal"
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
    """Request private file operations and bounded metadata under the session slot lock."""

    def __init__(self, private, store, workspace):
        self.private, self.store, self.workspace = private, store, workspace

    def path(self, slot, thread):
        return self.private / f"{self.workspace}.terminal.{slot}.files.{thread}.ktb"

    def queued(self, slot, thread, selection):
        if not re.fullmatch(rb"[0-9a-f]{64}", selection):
            raise ValueError("Invalid queue selection")
        return self.private / f"{self.workspace}.terminal.{slot}.queued.{thread}.{selection.decode()}.ktb"

    def listing(self, path, slot, thread, project, verb, claim_fd=None):
        cmd = [TASK.with_name("store"), self.store, verb, str(thread), str(project),
               str(slot), self.workspace]
        passed = ()
        if claim_fd is not None:
            cmd.append(str(claim_fd))
            passed = (claim_fd,)
        with self.opened(path, True) as (source, _):
            out = subprocess.run(cmd, stdin=source, pass_fds=passed, capture_output=True,
                                 check=True, timeout=15).stdout
        if not 76 <= len(out) <= 32768:
            raise ValueError("Invalid file list")
        count, length, stale = unpack("<III", out[:12])
        if count > 100 or (count == 0 and length != 272) or length != len(out) or stale > 1:
            raise ValueError("Invalid file list")
        return out

    def review(self, slot, thread, project, entry):
        path = self.queued(slot, thread, entry.selection)
        if not 1 <= entry.files <= 100:
            raise ValueError("Invalid queue count")
        # Keep the claim out of argv and leave the private table on stdin.
        reader, writer = os.pipe()
        with os.fdopen(reader, "rb") as claim:
            with os.fdopen(writer, "wb") as sink:
                sink.write(entry.selection + bytes([entry.files]))
            return self.listing(path, slot, thread, project, "pick-review", claim.fileno())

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

    def cleanup(self, slot, thread, project, action, data, deadline):
        cmd = [TASK.with_name("store"), self.store, "pick-queue", str(thread), str(project),
               str(slot), self.workspace, self.private.absolute(), action]
        left = deadline - monotonic_ns()
        if left <= 0:
            return b""
        return subprocess.run(cmd, input=data, capture_output=True, check=True, timeout=left/1e9).stdout

    def retire_copy(self, slot, thread, project, token, deadline):
        self.cleanup(slot, thread, project, "retire", token, deadline)

    def change(self, slot, thread, project, drop, claim, raw):
        path = self.path(slot, thread)
        if not raw and not drop:
            try:
                path.lstat()
            except FileNotFoundError:
                return pack("<III", 0, 76, 0) + bytes(64)
            return self.listing(path, slot, thread, project, "pick-list")
        if len(claim) != 64 or len(raw) > 4095:
            raise ValueError("Invalid file request")
        cmd = [TASK.with_name("store"), self.store, "pick-local", str(thread), str(project),
               str(slot), self.workspace, self.private.absolute()]
        return subprocess.run(cmd, input=pack("<I", drop) + claim + raw,
                              capture_output=True, check=True, timeout=15).stdout


def exchange(task, size, data=b"", expired=False):
    task.stdin.write(pack("<III", *size, 4097 if expired else len(data)) + data)
    task.stdin.flush()
    length, pending = reply(task)
    frame = task.stdout.read(length)
    if len(frame) != length:
        raise OSError("short frame")
    write(frame)
    return length, pending


def reply(task):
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
        if length != 0xffffffff or not transport:
            break
        transport.relay(task, pending)
    if length > 4194304 or pending > (5 if transport else 2):
        raise OSError("invalid frame")
    return length, pending


def interact(task):
    task.stdin.write(b"\x01")
    task.stdin.flush()
    length, pending = reply(task)
    if length:
        raise OSError("unexpected screen on the control pipe")
    return pending


def renderer(command, interactive=False):
    with ExitStack() as stack:
        passed = []
        if interactive:
            command.append("--tty")
            for stream in (0, 1):
                fd = os.dup(stream)
                stack.callback(os.close, fd)
                command.append(str(fd))
                passed.append(fd)
        return subprocess.Popen(command, stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                                stderr=subprocess.PIPE, pass_fds=passed, restore_signals=False)


def first_workspace(store):
    with renderer([TASK, store, "--new-workspace"], interactive=True) as task:
        try:
            result = interact(task)
            if task.wait(timeout=2):
                raise WorkspaceError("Check the workspace before opening it again.")
            return result == 2
        finally:
            if task.poll() is None:
                task.kill()
                task.wait()


def options(args):
    private, slot = None, "0"
    if len(args) >= 3 and args[0] == "--edit":
        # An unset recovery path must never select the working directory.
        if not args[1]:
            raise ValueError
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
        if not private.parent.is_dir():
            raise ValueError from None
        return
    if entry.st_uid != os.getuid() or entry.st_mode != (stat.S_IFDIR | 0o700):
        raise ValueError


def delivery_api():
    # Viewer and editor-only sessions do not import the delivery stack.
    if __package__:
        from . import transport
        return transport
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
    """Wait for the locked workspace identity before entering terminal mode."""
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


def editor_args(private, slot, store, delivery):
    check_private(private, store)
    mode = "--edit"
    if delivery:
        mode = "--deliver-review" if len(delivery) > 3 and delivery[3] else "--deliver"
    extra = [mode, "--local", slot, TASK.with_name("session").absolute()]
    if delivery:
        extra.append(delivery[0])
    extra.extend(["--rewind", TASK.with_name("rewind").absolute(), private.absolute()])
    return extra


@contextmanager
def launch(private, slot, args, delivery=None, *, interactive=False, in_session=False):
    with ExitStack() as stack:
        extra = ["--open-view"]
        if private is not None:
            extra = editor_args(private, slot, args[0], delivery)
        elif delivery:
            raise ValueError
        task = stack.enter_context(renderer([TASK, args[0], *extra, *args[1:]], interactive))
        try:
            workspace = startup_reply(task, private is not None)
            if interactive and not in_session:
                stack.enter_context(session())
            task.transport = None
            task.picks = None
            if private is not None:
                task.picks = Picks(private, args[0], workspace)
                if delivery:
                    adapter = delivery_api().Transport(args[0], private, workspace, *delivery)
                    stack.callback(adapter.close)
                    adapter.picks = task.picks
                    task.transport = adapter
            yield task
        finally:
            if task.poll() is None:
                # Closing the control pipe lets an interrupted editor reap
                # its slot worker. A blocked renderer still has a deadline.
                try:
                    task.stdin.close()
                    task.wait(timeout=.5)
                except (OSError, subprocess.TimeoutExpired):
                    task.kill()
                    task.wait()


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
        # Minimal older installs may only have the framed renderer.
        viewer = TASK.with_name("viewer")
        if delivery is None and viewer.is_file():
            edit = ["--edit", private] if private is not None else []
            if slot != "0":
                edit.extend(["--slot", slot])
            os.execv(viewer, [viewer, *edit, *(["--new-workspace"] if creating else []), *args])
        with session() if creating else nullcontext():
            if creating and not first_workspace(args[0]):
                return 0
            with launch(private, slot, args, delivery, interactive=True, in_session=creating) as task:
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
