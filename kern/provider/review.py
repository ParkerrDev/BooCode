"""Drive the desktop pipe, including partial frames, stale replies and cleanup."""
import fcntl
import os
from pathlib import Path
import re
import selectors
from struct import pack
import subprocess
import sys
import time

HERE = Path(__file__).resolve().parent
RUN = Path(sys.argv[1]).resolve()
RECEIPT = Path(sys.argv[2]).resolve() if len(sys.argv) == 3 else None
BASE = RUN.parent / "reviews"
TURN = b"ab" * 16
OTHER = b"cd" * 16
TICKETS = set()
REFERENCE = HERE / "reference" / "review"
CHILD = HERE / "review_fixture.py"
CASES = ("allow", "deny", "repeat", "title", "string", "limit", "oversize", "ambiguous",
         "missing", "placeholder", "late", "invalid", "allowonly", "cancelled", "foreign", "stop")
EXPIRED = b"expired Permission request has expired\n"


def packet(path, wait=3000, turn=TURN):
    root = bytes(path)
    return (pack("<IIqIIIIII", 1, 0, 1, 1, 0, 0, 0, 0, 6) + b"review" +
            pack("<I", len(root)) + root + pack("<I", wait) + turn)


def decision(ticket, allow=True, turn=TURN, thread=1):
    return (b"Y" if allow else b"N") + pack("<q32s32s", thread, turn, ticket)


def payload(data):
    return data.replace(b"\\", b"\\\\").replace(b"\n", b"\\n") + b"|"


def release(path):
    end = time.monotonic() + 1
    with (path / "live-group").open("rb") as lock:
        while time.monotonic() < end:
            try:
                fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
                assert not (path / "unexpected-reply").exists()
                return
            except BlockingIOError:
                time.sleep(.01)
    raise AssertionError("review left child running")


class Driver:
    def __init__(self, proc):
        self.proc = proc
        self.buf = b""
        self.trace = bytearray()
        self.raw = bytearray()
        self.tickets = []
        self.deadline = time.monotonic() + 9

    def read(self):
        with selectors.DefaultSelector() as poll:
            poll.register(self.proc.stdout, selectors.EVENT_READ)
            if not poll.select(max(0, self.deadline - time.monotonic())):
                raise AssertionError(f"review stalled {self.buf[:120]!r}")
        more = os.read(self.proc.stdout.fileno(), 65536)
        self.raw += more
        self.buf += more
        return bool(more)

    def event(self):
        while b"\n" not in self.buf:
            if not self.read():
                assert not self.buf
                return None
        match = re.match(rb"(permission ([a-f0-9]{32})|progress|preview|confirmed) (\d+):", self.buf)
        if not match:
            line, _, self.buf = self.buf.partition(b"\n")
            if line.startswith(b"permission-clear "):
                assert self.tickets and line == b"permission-clear " + self.tickets[-1]
                line = b"permission-clear TICKET"
            self.trace += line + b"\n"
            return line
        n = int(match[3])
        end = match.end() + n
        while len(self.buf) <= end:
            assert self.read()
        assert self.buf[end] == 10
        data = self.buf[match.end():end]
        self.buf = self.buf[end+1:]
        tag = match[1]
        if match[2]:
            assert match[2] not in TICKETS and 0 < n <= 8192
            TICKETS.add(match[2])
            self.tickets.append(match[2])
            tag = b"permission TICKET"
        body = payload(data) if tag in (b"permission TICKET", b"progress") else data
        self.trace += tag + b" " + match[3] + b":" + body + b"\n"
        return tag

    def respond(self, case, path):
        ticket = self.tickets[-1]
        sink = self.proc.stdin
        if case == "repeat" and len(self.tickets) == 2:
            sink.write(decision(self.tickets[0]))
            assert self.event() == EXPIRED.rstrip()
        if case == "deny":
            for stale in (decision(ticket, thread=2), decision(ticket, turn=OTHER), decision(OTHER)):
                sink.write(stale)
                assert self.event() == EXPIRED.rstrip()
        if case in ("expire", "disconnect", "timeout"):
            return
        if case == "eof":
            sink.close()
        elif case == "stop":
            sink.write(b"!")
        elif case == "malformed":
            sink.write(b"?")
        elif case == "truncated":
            sink.write(decision(ticket)[:-1])
            sink.close()
        elif case == "lostoutput":
            self.proc.stdout.close()
        else:
            if case == "broken":
                while not (path / "closed").exists() and time.monotonic() < self.deadline:
                    time.sleep(.005)
            allow = case in ("allow", "allowonly", "string", "limit", "foreign", "broken")
            frame = decision(ticket, allow or (case == "repeat" and len(self.tickets) == 1))
            if case == "allow":
                for part in (frame[:2], frame[2:40], frame[40:]):
                    sink.write(part)
                    time.sleep(.01)
            else:
                sink.write(frame)


def exercise(case):
    cwd = BASE / case
    cwd.mkdir()
    ms = "650" if case == "timeout" else "5000"
    args = [RUN, "grok", CHILD, ms, "--review"]
    with subprocess.Popen(args, env={}, cwd=BASE, stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                          stderr=subprocess.PIPE, bufsize=0) as proc:
        driver = Driver(proc)
        try:
            proc.stdin.write(packet(cwd, 120 if case == "expire" else 3000))
            while not proc.stdout.closed:
                event = driver.event()
                if event is None:
                    break
                if event == b"progress":
                    driver.respond(case, cwd)
            status = proc.wait(timeout=3)
        except BaseException:
            proc.kill()
            proc.wait()
            raise
        release(cwd)
        trace = bytes(driver.trace)
        if case == "lostoutput":
            err = proc.stderr.read()
            assert status == 1 and driver.tickets and not err, (status, err)
            return
        assert not proc.stderr.read()
        if RECEIPT:
            receipt = subprocess.run([RECEIPT, "grok", "default", str(status)],
                                     input=driver.raw, env={}, capture_output=True, timeout=3)
            assert receipt.returncode == 0 and not receipt.stderr, (case, receipt)
            assert all(ticket not in receipt.stdout for ticket in driver.tickets)
            assert b"Permission requested" not in receipt.stdout
        if case in CASES:
            expected = (REFERENCE / f"{case}.out").read_bytes()
            if case == "ambiguous":
                # Rust sends the shared ID. Kern must cancel instead.
                assert b"confirmed 7:allowed" in expected and b"permission " not in expected
                expected = expected.replace(b"7:allowed", b"9:cancelled")
            if case == "stop":
                expected = expected.replace(b"stopped", b"permission-clear TICKET\nstopped")
            expired = {"deny": 3, "repeat": 1}.get(case, 0)
            assert trace.count(EXPIRED) == expired
            assert trace.replace(EXPIRED, b"") == expected, (case, trace[:500], expected[:500])
            assert status == (130 if case == "stop" else 0)
        elif case in ("eof", "expire"):
            assert status == 0 and trace == (REFERENCE / "deny.out").read_bytes()
        else:
            error = {"disconnect": b"failed Grok disconnected before finishing the turn",
                     "timeout": b"timeout", "broken": b"failed Provider pipe unavailable",
                     "malformed": b"failed Invalid permission decision",
                     "truncated": b"failed Invalid permission decision"}[case]
            assert status == (124 if case == "timeout" else 1)
            assert b"confirmed " not in trace and trace.endswith(b"permission-clear TICKET\n" + error + b"\n"), trace


def invalid():
    data = packet(BASE)
    for raw in (data[:-1], packet(BASE, 0), packet(BASE, 120001), packet(BASE, turn=b"x" * 32)):
        result = subprocess.run([RUN, "grok", CHILD, "500", "--review"], input=raw, env={},
                                capture_output=True, timeout=2)
        assert (result.returncode, result.stdout, result.stderr) == (64, b"", b"")
    for provider, flag in [("codex", "--review"), ("claude", "--review"), ("grok", "--approve")]:
        result = subprocess.run([RUN, provider, CHILD, "500", flag], input=data, env={},
                                capture_output=True, timeout=2)
        assert (result.returncode, result.stdout, result.stderr) == (64, b"", b"")


BASE.mkdir()
assert {p.stem for p in REFERENCE.glob("*.out")} == set(CASES)
invalid()
for case in (*CASES, "expire", "eof", "malformed", "truncated", "timeout", "disconnect", "broken", "lostoutput"):
    exercise(case)
print(f"ok   review ({len(CASES)} Rust cases, 8 failure and expiry checks, 7 invalid launches)")
