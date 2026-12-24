"""Drive the durable protocol with fresh children and synthetic receipts."""
from contextlib import contextmanager
from itertools import product
import os
from pathlib import Path
import resource
import signal
import stat
from struct import unpack_from
import subprocess
import sys

from compare import Client, REF, frame

sys.path.insert(0, os.environ["KERN_TREE"])
from forms.storage import decode, encode
from forms.table import Table

ROOT = Path(sys.argv[1])
EXE = ROOT / "durable"
ARM = sys.argv[2:] == ["--arm"]
RUNNER = ["qemu-aarch64-static"] if ARM else []
A = "0123456789abcdef" * 2
B = "0123456789abcdef" + "0" * 16
ROUTE, TURN = (REF / "destination.out").read_bytes().split()
OTHER = ROUTE[:-1] + b"8"
FIRST = "夏🦀\rline\ne\u0301\tend".encode()
NEXT = "next אב".encode()
NEW = b"newer\n"
CHANGED = "changed\t🦀".encode()


def image(path, mode="desktop", slot=1, workspace=A):
    return path / f"send.{workspace}.{mode}.{slot}.ktb"


def args(path, mode="desktop", slot=1, workspace=A, tool=EXE):
    return [*RUNNER, tool, path, workspace, mode, str(slot)]


def run(path, *scope, data=b"", **options):
    return subprocess.run(args(path, *scope), input=data, capture_output=True, timeout=15, **options)


def refuse(path, *scope, reason=None):
    p = run(path, *scope)
    assert p.returncode == 2 and not p.stdout and p.stderr, (p.args, p.returncode, p.stdout, p.stderr)
    if reason:
        assert reason in p.stderr, (reason, p.stderr)


class Window(Client):
    def __init__(self, child):
        super().__init__(child)
        header = child.stdout.readline().split()
        assert len(header) == 6 and header[0] == b"ready", (child.args, header, child.poll())
        self.slot = int(header[1])
        self.panes = tuple(map(int, header[2:]))
        self.route = self.intern(ROUTE)
        self.turn = self.intern(TURN)
        self.other = self.intern(OTHER)
        if self.panes[0]:
            self.call("view", "view", thread=self.panes[0])

    def line(self, op, label, data=b"", key=0, thread=None):
        p = self.state.pane if self.state else 1
        t = self.state.thread if self.state else 41
        self.child.stdin.write(frame(op, self.now, p, t if thread is None else thread, key,
                                     route=0, data=data))
        self.child.stdin.flush()
        response = self.child.stdout.readline().split()
        assert len(response) == 2 and response[0] == label, (op, response)
        return response[1]

    def intern(self, value):
        return int(self.line("intern", b"handle", value))

    def digest(self, key):
        return self.line("digest", b"digest", key=key)

    def ticket(self):
        return self.line("ticket", b"ticket", key=self.state.token)

    def call(self, op, *args, **kwargs):
        kwargs.setdefault("route", self.route)
        state = super().call(op, *args, **kwargs)
        if self.child.args[-1] == "bound-panel" and (op in ("inspect", "bind", "view") or op.endswith("+")):
            size = int.from_bytes(self.child.stdout.read(4), "little")
            assert 16 <= size <= 5092
            payload = self.child.stdout.read(size)
            assert unpack_from("<qq", payload) == (state.thread, state.version)
            at = 16
            for _ in range(state.count):
                length, = unpack_from("<I", payload, at)
                assert length <= 560
                at += 4
                self.excerpts.append(payload[at:at+length].decode())
                at += length
            assert at == len(payload) == size
        return state

    def receipt(self, ticket, result, *, accepted=True, **options):
        options.setdefault("arg", self.turn if accepted else 0)
        return self.call("confirm" if accepted else "absent", result, ticket, **options)

    def compare(self, name):
        draft, job, *queue = self.bodies()
        state = self.state
        assert not job and not state.running and not state.token and state.left == -1, state
        actual = bytearray(f"{len(queue)} {len(draft)}\n".encode() + draft)
        for r, a, text in self.rows[2:]:
            actual.extend(self.digest(r) + b" " + self.digest(a) + f" {len(text)}\n".encode() + text)
        expected = (REF / f"restart-{name}.out").read_bytes()
        assert actual == expected, (name, actual, expected)


@contextmanager
def window(path, *scope, tool=EXE, bound=None):
    command = args(path, *scope, tool=tool)
    if bound:
        command.append(bound)
    with subprocess.Popen(command, stdin=subprocess.PIPE,
                          stdout=subprocess.PIPE, stderr=subprocess.PIPE) as p:
        try:
            signal.alarm(20)
            yield Window(p)
            if p.poll() is None:
                p.stdin.close()
                assert p.wait(timeout=5) == 0 and p.stdout.read() == b""
        finally:
            signal.alarm(0)
            if p.poll() is None:
                p.kill()
            p.wait(timeout=5)


def interrupt(w):
    w.child.kill()
    assert w.child.wait(timeout=5) == -signal.SIGKILL


def release(w):
    w.call("open", "opened")
    w.hold(FIRST)
    w.release()
    ticket = w.ticket()
    assert len(ticket) == 32 and bytes.fromhex(ticket.decode()).hex().encode() == ticket
    return ticket


def short(w, op, expected, thread=0):
    w.child.stdin.write(frame(op, now=w.now, route=0, thread=thread))
    w.child.stdin.flush()
    assert w.child.stdout.readline() == expected + b"\n"


def binding_layouts():
    # Every placement of a subset of four different threads, including
    # holes before an already bound thread. Reuse one window across cases.
    threads = (1, 41, 2**32, 2**63-1)
    cases = 0
    with window(ROOT / "slot-maps", bound="bound") as w:
        for slots in product((0, *threads), repeat=4):
            active = [t for t in slots if t]
            if len(set(active)) != len(active):
                continue
            cases += 1
            for i, thread in enumerate(slots, 1):
                if thread:
                    w.call("open", "opened", pane=i, thread=thread)
            short(w, "vacant", b"busy" if active else b"empty")
            for t in (*threads, 42):
                if t not in slots:
                    short(w, "inspect", b"empty", t)
                else:
                    for op in ("inspect", "bind"):
                        state = w.call(op, "view", thread=t, pane=1, key=0, route=0)
                        assert state.pane == slots.index(t)+1 and state.thread == t
            if 0 in slots:
                state = w.call("bind", "view", thread=42, pane=4, key=0, route=0)
                assert state.pane == slots.index(0)+1
                w.call("close", "closed")
            else:
                short(w, "bind", b"full", 42)
            for i, thread in enumerate(slots, 1):
                if thread:
                    w.call("close", "closed", pane=i, thread=thread)
    assert cases == 209
    print("ok   all 209 placements of four distinct thread ids and every empty slot pattern")


def draft_binding():
    path = ROOT / "draft-compare"
    for data in (b"abc\0", b"\xff", b"x"*262146):
        request = frame("attach+", 0, 1, 41, route=0, data=data)
        child = subprocess.run([*args(path), "bound-panel"], input=request,
                               capture_output=True, timeout=10)
        assert child.returncode == 2 and child.stdout == b"ready 1 0 0 0 0\n"
        assert not image(path).exists()
    with window(path, bound="bound-panel") as w:
        text = b"unsaved comparison"*500
        for thread in (41, 42, 43, 44):
            state = w.call("attach+", "ready", text, thread=thread, key=0, route=0)
            assert state.thread == thread and not w.rows[0][2]
        before = image(path).read_bytes()
        assert text not in before
        short(w, "attach+", b"full", 45)
        assert image(path).read_bytes() == before
    with window(path, bound="bound-panel") as w:
        for thread in (41, 42, 43, 44):
            w.call("inspect", "view", thread=thread, key=0, route=0)
            assert not w.rows[0][2]
    print("ok   draft comparison rejects malformed text, leaves new bindings empty and preserves full slots")


def bound_views():
    def refresh(w, op, expected, body=b"", **fields):
        fields.setdefault("route", 0)
        state = w.call(op + "+", expected, body, **fields)
        rows, excerpts = w.rows, w.excerpts
        assert w.call("view", "view") == state
        assert (rows, excerpts) == (w.rows, w.excerpts)

    for mode, protocol in (("desktop", "bound-ui"), ("desktop", "bound-panel"), ("terminal", "bound")):
        path = ROOT / ("binding-" + protocol)
        with window(path, mode, bound=protocol) as w:
            w.show_excerpts = protocol == "bound-ui"
            short(w, "vacant", b"empty")
            short(w, "inspect", b"empty", 44)
            for n in range(4):
                state = w.call("bind", "view", pane=1, thread=41+n, route=0, key=0)
                assert state.pane == n+1
            short(w, "vacant", b"busy")
            short(w, "bind", b"full", 45)
            short(w, "inspect", b"empty", 45)
            w.call("move", "moved", key=42, arg=2)
            assert w.call("bind", "view", pane=1, thread=44, key=0, route=0).pane == 2
            w.call("close", "closed")
            assert w.call("bind", "view", pane=1, thread=45, key=0, route=0).pane == 2
            refresh(w, "attach", "ready", FIRST, key=0)
            assert not w.rows[0][2]
            refresh(w, "edit", "edited", FIRST, key=w.state.draft)
            refresh(w, "edit", "stale", NEXT, key=0)
            assert w.rows[0][2] == FIRST
            previous = image(path, mode).read_bytes()
            for text, result in ((b"", "restore"), (FIRST, "ready"), (NEXT, "draft-conflict"),
                                 (FIRST[:-1]+b"X", "draft-conflict"), (b"x"*262144, "draft-conflict")):
                refresh(w, "attach", result, text, key=0)
                assert w.rows[0][2] == FIRST and image(path, mode).read_bytes() == previous
            for data, a, b in ((b"f"*64+b"g"*64, 64, 64), (ROUTE, 64, 64),
                               (ROUTE, 63, 1), (ROUTE+b"!", 64, 0)):
                refresh(w, "start", "target", data, route=a, after=b, arg=w.state.draft)
            assert w.digest(4) == b"-" and image(path, mode).read_bytes() == previous
            refresh(w, "start", "save", ROUTE + TURN, route=64, after=64, arg=w.state.draft)
            assert w.rows[1][:2] == (w.route, w.turn)
            refresh(w, "saved", "held", now=10)
            refresh(w, "tick", "held", now=3009)
            assert w.state.left == 1
            refresh(w, "tick", "ready", now=3010)
            refresh(w, "release", "released", ROUTE + TURN, route=64, after=64)
            ticket = w.ticket()
            assert len(ticket) == 32
            refresh(w, "attach", "reconcile", key=0)
            refresh(w, "edit", "edited", NEXT, key=w.state.draft)
            previous = image(path, mode).read_bytes()
            for text, result in ((b"", "restore-release"), (NEXT, "reconcile"), (FIRST, "draft-conflict")):
                refresh(w, "attach", result, text, key=0)
                assert w.ticket() == ticket and image(path, mode).read_bytes() == previous
            refresh(w, "start", "queued", ROUTE, route=64, arg=w.state.draft)
            assert w.rows[2] == (w.route, 0, NEXT)
            if mode == "desktop":
                assert w.excerpts == [NEXT.decode()]
        before = image(path, mode).read_bytes()
        # Never return an unrelated pane's draft on a stale binding.
        request = frame("edit+", pane=1, thread=45, route=0, data=b"wrong pane")
        child = subprocess.run([*args(path, mode), protocol], input=request,
                               capture_output=True, timeout=10)
        assert child.returncode == 2 and child.stdout.splitlines() == [b"ready 1 41 45 43 42"]
        assert b"invalid refresh scope" in child.stderr and image(path, mode).read_bytes() == before
        with window(path, mode, bound=protocol) as w:
            w.show_excerpts = protocol == "bound-ui"
            state = w.call("inspect", "view", pane=4, thread=45, key=0, route=0)
            assert state.pane == 2 and state.phase == 4 and w.rows[1][2] == FIRST
            assert w.rows[2][2] == NEXT
            refresh(w, "cancel", "uncertain")
    print("ok   native binding, moved slots, compound views, digest rollback, timer edge and release restart")


def histories():
    for name in ("first", "collision", "accepted", "follow", "amended"):
        path = ROOT / name
        with window(path) as w:
            if name in ("first", "collision"):
                w.call("open", "opened")
                token = w.hold(FIRST)
                if name == "collision":
                    w.call("edit", "edited", b"typing")
            else:
                ticket = release(w)
                w.queue(NEXT)
                w.queue(b"last")
                w.receipt(ticket, "active")
                w.call("edit", "edited", NEW)
                if name != "accepted":
                    w.call("done", "save")
                    w.call("saved", "held")
                token = w.state.token
                if name == "amended":
                    w.call("amend", "paused", CHANGED, arg=0)
            interrupt(w)
        before = image(path).read_bytes()
        assert encode(decode(before)) == before
        with window(path) as w:
            w.compare(name)
            w.call("tick", "stale", key=token, now=999999)
            w.call("release", "stale", key=token)
            if name == "collision":
                w.call("resume", "review")
                w.compare(name)
        with window(path) as w:
            w.compare(name)
    print("ok   five Rust session snapshots after process death and two native reopens")


def reconciliation():
    path = ROOT / "receipt"
    with window(path) as w:
        ticket = release(w)
        token = w.state.token
        w.queue(NEXT)
        w.call("edit", "edited", NEW)
        interrupt(w)
    before = image(path).read_bytes()
    with window(path) as w:
        assert w.state.phase == 4 and not w.state.running and w.state.token == token
        assert w.bodies() == [NEW, FIRST, NEXT]
        assert w.ticket() == ticket
        assert w.line("ticket", b"ticket", key=token, thread=42) == b"-"
        for op in ("release", "tick", "cancel", "retry", "start", "discard", "resume"):
            w.call(op, "uncertain")
        for op in ("ack", "reject"):
            w.call(op, "receipt")
        w.receipt(ticket, "scope", thread=42)
        w.receipt(ticket, "stale", key=token + 1)
        w.receipt(ticket, "stale", route=w.other)
        w.receipt(ticket, "stale", after=w.other)
        w.receipt(ticket, "invalid", arg=0)
        w.receipt(ticket[:-1], "stale", accepted=False)
        w.receipt(b"x" * 32, "stale")
        assert image(path).read_bytes() == before
        w.receipt(ticket, "reconciled")
        assert w.bodies() == [NEW, b"", NEXT]
        assert w.digest(w.rows[2][1]) == TURN
        w.receipt(ticket, "stale", key=token)
    with window(path) as w:
        assert w.state.token == 0 and not w.state.running
        w.receipt(ticket, "stale", key=token, accepted=False)
        w.call("resume", "save")
        w.call("saved", "held")
        w.call("tick", "ready", now=3000)
        w.call("release", "intervening", after=0)
        assert w.bodies() == [NEW, b"", NEXT]
        w.call("resume", "save")
        w.call("saved", "held")
        w.release(after=w.turn)
        second = w.ticket()
        assert second != ticket
        interrupt(w)
    with window(path) as w:
        w.receipt(ticket, "stale", after=w.turn, accepted=False)
        w.receipt(second, "recovered", after=w.turn, accepted=False)
        assert w.bodies() == [NEW, b"", NEXT] and not w.state.running
    with window(path) as w:
        assert w.bodies() == [NEW, b"", NEXT]
        assert w.digest(w.rows[-1][1]) == TURN
    print("ok   unknown, mismatched, accepted, absent, delayed and repeated receipts")


def competition():
    path = ROOT / "windows"
    with window(path) as owner:
        t = release(owner)
        refuse(path, reason=b"session in use")
        with window(path, "desktop", 0) as other:
            assert other.slot == 2
            other.call("open", "opened")
            other.hold(b"another window")
            other.call("now", "ready")
            other.call("release", "conflict")
            interrupt(owner)
            other.call("release", "conflict")
            assert other.bodies() == [b"", b"another window"]
            with window(path) as reopened:
                reopened.receipt(t, "reconciled")
            other.call("release", "intervening", after=other.turn)
            assert other.bodies() == [b"another window", b""]
            other.hold(b"another window", after=other.turn)
            other.release(after=other.turn)
            other.receipt(other.ticket(), "active", after=other.turn, arg=other.other)
            with window(path, "terminal") as terminal:
                terminal.call("open", "opened")
                terminal.hold(b"terminal")
                terminal.call("now", "ready")
                terminal.call("release", "conflict")
                other.call("done", "idle")
                terminal.call("release", "intervening", after=terminal.other)
            with window(path, "desktop", 1, B) as independent:
                independent.call("open", "opened")
                independent.hold(b"workspace B")
    with window(path, "desktop", 1, B) as w:
        assert w.bodies() == [b"workspace B", b""]
    print("ok   live and interrupted thread conflicts, window, client and workspace isolation")



def updates():
    path = ROOT / "updates"
    with window(path) as w:
        t = release(w)
        w.receipt(t, "active")
        for i in range(8):
            w.queue(f"message-{i}".encode(), after=w.turn)
        w.call("pause", "paused")
        w.call("done", "idle")
        w.hold(FIRST, after=w.turn)
        w.call("edit", "edited", NEW)
        interrupt(w)
    with window(path) as w:
        assert w.bodies() == [NEW, b"", FIRST] + [f"message-{i}".encode() for i in range(8)]
        assert w.rows[2][:2] == (0, 0)
        assert w.state.count == 9
        old = w.state.version
        w.call("resume", "review")
        w.call("discard", "stale", key=old, arg=0)
        w.call("discard", "discarded", key=w.state.version, arg=0)
        w.call("later", "moved", arg=0)
        w.call("amend", "paused", CHANGED, arg=0)
        w.call("open", "opened", pane=4, thread=777)
        w.hold(b"other pane")
        w.call("move", "moved", arg=1, key=41)
        interrupt(w)
    with window(path) as w:
        assert w.panes == (777, 0, 0, 41)
        assert w.bodies() == [b"other pane", b""]
        w.call("view", "view", pane=4, thread=41)
        assert w.bodies() == [NEW, b"", CHANGED, b"message-0"] + [
            f"message-{i}".encode() for i in range(2, 8)]
        assert all(w.digest(r) == ROUTE and w.digest(a) == TURN for r, a, _ in w.rows[2:])
        w.call("resume", "save")
        w.call("saved", "held")
        w.call("cancel", "cancelled")
    with window(path) as w:
        w.call("view", "view", pane=4, thread=41)
        assert w.bodies()[:3] == [NEW, b"", CHANGED]
        assert w.state.count == 8 and not w.state.running
        w.call("edit", "edited")
        w.call("withdraw", "withdrawn", arg=0)
        w.call("edit", "edited", b"replacement")
        w.call("start", "save", after=w.turn)
        w.call("saved", "held")
        w.call("stop", "cancelled")
    with window(path) as w:
        w.call("view", "view", pane=4, thread=41)
        assert w.bodies()[:3] == [b"replacement", b"", b"message-0"]
    print("ok   ninth recovery entry, replacements, cancellation, reordering, withdrawal and pane moves")


def terminal():
    path = ROOT / "tty"
    with window(path, "terminal") as w:
        w.call("open", "opened")
        w.hold(FIRST)
    with window(path, "terminal") as w:
        w.compare("first")
        w.call("start", "save")
        w.call("saved", "held")
        w.release()
        w.queue(NEXT)
        w.queue(b"last")
        w.receipt(w.ticket(), "active")
        w.call("edit", "edited", NEW)
        w.call("done", "held")
    with window(path, "terminal") as w:
        w.compare("follow")
        w.call("resume", "held")
        w.call("tick", "ready", now=3000)
        w.call("release", "released", after=w.turn)
        t = w.ticket()
    with window(path, "terminal") as w:
        assert w.bodies() == [NEW, NEXT, b"last"]
        w.receipt(t, "recovered", after=w.turn, accepted=False)
        w.compare("follow")
    print("ok   terminal direct and queued countdowns, paused restart and interrupted release")


def invalid():
    path = ROOT / "bad"
    with window(path) as w:
        ticket = release(w)
        w.queue(b"queued")
        assert w.intern(ROUTE) == w.route != w.other
        assert w.digest(w.other) == OTHER and w.digest(w.route) == ROUTE
        for value in (b"", ROUTE[:32], ROUTE + b"a", b"A" * 64, b"g" * 64):
            assert w.intern(value) == -1
        w.call("edit", "edited", b"draft")
        w.call("start", "target", route=999)
    file = image(path)
    before = file.read_bytes()
    table = decode(before)
    assert encode(table) == before
    assert [r[7] for r in table.rows] == [0, 1, 2, 3]
    assert table.rows[2][11].encode() == ticket and table.rows[3][13] == 1
    errors = [before[:-1], before[:-1] + bytes([before[-1] ^ 1]),
              encode(Table(table.columns[::-1], table.rows)),
              encode(Table(table.columns, table.rows + table.rows[1:])),
              encode(Table(table.columns, table.rows[:1] + table.rows[2:])),
              encode(Table(table.columns, table.rows[:2] + table.rows[3:]))]
    for r, c, val in ((0, 0, 2), (0, 4, 0), (0, 6, 41), (1, 5, 5), (1, 9, ROUTE.decode()),
                      (2, 11, "0" * 31), (2, 11, "Z" * 32), (2, 12, 2), (2, 8, 0),
                      (2, 9, ""), (2, 9, "a" * 63), (2, 10, "bad"), (3, 6, 42),
                      (3, 8, 2), (3, 9, None), (3, 14, " "), (3, 14, "/brain help"),
                      (3, 14, "x" * 131073), (3, 13, 2), (1, 14, "x" * 262146)):
        rows = list(table.rows)
        rows[r] = rows[r][:c] + (val,) + rows[r][c+1:]
        errors.append(encode(Table(table.columns, tuple(rows))))
    for data in errors:
        file.write_bytes(data)
        refuse(path)
        assert file.read_bytes() == data
    file.write_bytes(before)
    for scope in (("desktop", 1, B), ("desktop", 2, A), ("terminal", 1, A)):
        other = image(path, *scope)
        other.write_bytes(before)
        other.chmod(0o600)
        refuse(path, *scope)
        other.unlink()
    with window(path) as w:
        assert w.ticket() == ticket
    print(f"ok   {len(errors)} corrupt snapshots, three scope swaps and full digest comparisons")


def private_files():
    path = ROOT / "private"
    with window(path) as w:
        w.call("open", "opened")
        w.hold(FIRST)
    file = image(path)
    prior = file.read_bytes()
    lock = file.with_suffix(".lock")
    pending = file.with_suffix(".pending")
    assert stat.S_IMODE(path.stat().st_mode) == 0o700
    for item in (file, lock):
        assert stat.S_IMODE(item.stat().st_mode) == 0o600
        item.chmod(0o640)
        refuse(path)
        item.chmod(0o600)
        saved = item.with_suffix(".saved")
        item.rename(saved)
        item.symlink_to(saved)
        refuse(path)
        item.unlink()
        os.link(saved, item)
        refuse(path)
        item.unlink()
        saved.rename(item)
    path.chmod(0o750)
    refuse(path)
    path.chmod(0o700)
    pointer = ROOT / "alias"
    pointer.symlink_to(path)
    refuse(pointer)
    pending.symlink_to(file)
    with window(path) as w:
        data = frame("edit", key=w.state.draft, data=b"unsafe")
    result = run(path, data=data)
    assert result.returncode == 2 and b"regular session" in result.stderr
    assert file.read_bytes() == prior and pending.is_symlink()
    pending.unlink()

    def restrict():
        signal.signal(signal.SIGXFSZ, signal.SIG_IGN)
        resource.setrlimit(resource.RLIMIT_FSIZE, (45, 45))

    result = run(path, data=data, preexec_fn=restrict)
    assert result.returncode == 2 and b"cannot write save" in result.stderr
    assert file.read_bytes() == prior and pending.stat().st_size == 45
    assert stat.S_IMODE(pending.stat().st_mode) == 0o600
    with window(path) as w:
        w.compare("first")
        w.call("edit", "edited", b"safe")
        assert not pending.exists()
        changed = file.read_bytes()
        file.write_bytes(prior)
        w.child.stdin.write(frame("edit", key=w.state.draft, data=b"stale"))
        w.child.stdin.flush()
        assert w.child.wait(timeout=5) == 2 and not w.child.stdout.read()
        assert b"checkpoint changed" in w.child.stderr.read()
        assert file.read_bytes() == prior != changed
    print("ok   private modes, links, staging collisions, forced short write and external replacement")



def capacity():
    path = ROOT / "all-panes"
    text = ("🦀" * 32767).encode() + b"\r\n\t!"
    draft = text + b"\n" + text
    assert len(text) == 131072 and len(draft) == 262145
    tickets = {}
    with window(path) as w:
        for pane in range(1, 5):
            w.call("open", "opened", pane=pane, thread=100 + pane)
            w.hold(text)
            w.release()
            tickets[pane] = w.ticket()
            for i in range(8):
                w.queue(text[:-1] + bytes([65 + i]))
            w.call("edit", "edited", draft)
        assert len(set(tickets.values())) == 4
    file = image(path)
    before = file.read_bytes()
    table = decode(before)
    assert len(table.rows) == 41
    jobs = [i for i, row in enumerate(table.rows) if row[7] == 2]
    for column in (8, 11):
        rows = list(table.rows)
        row = rows[jobs[1]]
        rows[jobs[1]] = row[:column] + (rows[jobs[0]][column],) + row[column + 1:]
        file.write_bytes(encode(Table(table.columns, tuple(rows))))
        refuse(path, reason=b"duplicate release")
    file.write_bytes(before)
    with window(path) as w:
        for pane in range(4, 0, -1):
            w.call("view", "view", pane=pane, thread=100 + pane)
            assert w.ticket() == tickets[pane]
            assert w.bodies()[:2] == [draft, text]
            w.receipt(tickets[1 if pane != 1 else 2], "stale", accepted=False)
            w.receipt(tickets[pane], "recovered", accepted=False)
            assert w.state.count == 9
    with window(path) as w:
        for pane in range(1, 5):
            w.call("view", "view", pane=pane, thread=100 + pane)
            assert w.bodies() == [draft, b"", text] + [
                text[:-1] + bytes([65 + i]) for i in range(8)]
            assert not w.state.running and w.state.token == 0
    print("ok   four pending releases, duplicate tokens and tickets, 36 paused items and byte ceilings")


def interruptions():
    from build import build, source

    # A disposable build pauses before acknowledging each publication.
    program = source(arm=ARM)
    start = program.index("  proc publish(")
    end = program.index("  proc offset(", start)
    lines = program[start:end].splitlines(keepends=True)
    events = ("try write(fd,", "try sync(fd)", "try close(fd)", "try rename(", "try sync(directory_fd)")
    positions = [i for i, line in enumerate(lines) if line.strip().startswith(events)]
    for i, event in zip(positions, events, strict=True):
        assert lines[i].strip().startswith(event)
        lines[i] += '''    if is(header,verb,"release") || is(header,verb,"confirm") {
      byte(1,46);
      if read(0,incoming,0,1)!=1 { fail("missing test handshake"); }
    }
'''
    instrumented = ROOT / "pause"
    build(instrumented, program[:start] + "".join(lines) + program[end:], arm=ARM)
    for action in ("release", "confirm"):
        for index in range(len(events)):
            path = ROOT / f"{action}-{index}"
            if action == "confirm":
                with window(path) as w:
                    ticket = release(w)
                    w.queue(NEXT)
                    w.call("edit", "edited", NEW)
            with window(path, tool=instrumented) as w:
                if action == "release":
                    w.call("open", "opened")
                    w.hold(FIRST)
                    w.call("now", "ready")
                    command = frame(action, key=w.state.token, route=w.route)
                else:
                    command = frame(action, key=w.state.token, route=w.route, arg=w.turn, data=ticket)
                prior = image(path).read_bytes()
                w.child.stdin.write(command + b"+" * index)
                w.child.stdin.flush()
                assert w.child.stdout.read(index + 1) == b"." * (index + 1)
                interrupt(w)
            if index < 3:
                assert image(path).read_bytes() == prior
            with window(path) as w:
                pending = (action == "release") == (index >= 3)
                if pending:
                    assert w.state.phase == 4
                    w.call("release", "uncertain")
                    if action == "release":
                        w.receipt(w.ticket(), "recovered", accepted=False)
                    else:
                        w.receipt(ticket, "reconciled")
                if action == "release":
                    w.compare("first")
                else:
                    assert w.bodies() == [NEW, b"", NEXT] and w.digest(w.rows[-1][1]) == TURN
                    w.receipt(ticket, "stale")
                assert not w.state.token and not w.state.running
    print("ok   ten forced deaths during release and acknowledgement publication")


if __name__ == "__main__":
    if ARM:
        from build import build, source
        build(EXE, source(arm=True), arm=True)
    binding_layouts()
    draft_binding()
    bound_views()
    histories()
    reconciliation()
    competition()
    updates()
    terminal()
    invalid()
    private_files()
    capacity()
    interruptions()
