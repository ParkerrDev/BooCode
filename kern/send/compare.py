"""Exercise a live controller over its public pipe protocol."""
from contextlib import contextmanager
import json
from pathlib import Path
import signal
import subprocess
import sys
from typing import NamedTuple

EXE = Path(sys.argv[1])
REF = Path(__file__).parent / "reference"
MAX = 2**63 - 1
LIMIT = 131072
QUEUE = {"begin", "pause", "resume", "amend", "withdraw", "earlier", "later", "select"}


class State(NamedTuple):
    pane: int
    thread: int
    token: int
    phase: int
    left: int
    seconds: int
    version: int
    running: int
    count: int
    selected: int
    stopping: int
    retry: int
    draft: int
    gate: int
    following: int


def frame(op, now=0, pane=1, thread=41, key=0, arg=0, route=7, after=0, data=b""):
    return f"{op} {now} {pane} {thread} {key} {arg} {route} {after} {len(data)}\n".encode() + data


class Client:
    def __init__(self, child):
        self.child = child
        self.now = 0
        self.state = None
        self.rows = []
        self.show_excerpts = False

    def call(self, op, expect=None, text=b"", *, key=None, arg=None, now=None,
             pane=None, thread=None, route=7, after=0):
        s = self.state
        if now is None:
            now = self.now
        self.now = max(self.now, now)
        if key is None:
            if op == "edit":
                key = s.draft
            elif op in QUEUE:
                key = s.version
            elif op == "retry":
                key = s.retry
            else:
                key = s.token if s else 0
        if arg is None:
            arg = s.draft if op in ("start", "retry") else 0
        if pane is None:
            pane = s.pane if s else 1
        if thread is None:
            thread = s.thread if s else 41
        request = frame(op, now, pane, thread, key, arg, route, after, text)
        self.child.stdin.write(request)
        self.child.stdin.flush()
        words = self.child.stdout.readline().split()
        assert len(words) == 16, (request[:100], words, self.child.poll())
        result = words[0].decode()
        self.state = state = State(*map(int, words[1:]))
        assert expect is None or expect == result, (request[:100], expect, result, s, state)
        assert 0 <= state.count <= 9 and 0 <= state.selected < max(1, state.count)
        assert state.seconds == (state.left + 999) // 1000
        assert (state.token == 0) == (state.phase == 0)
        self.rows = []
        self.excerpts = []
        if result == "view" or op.endswith("+"):
            for row in range(2 + state.count):
                r, a, n, *extra = map(int, self.child.stdout.readline().split())
                assert len(extra) == int(row >= 2 and self.show_excerpts)
                assert 0 <= n <= 2 * LIMIT + 1
                body = self.child.stdout.read(n)
                assert len(body) == n
                self.rows.append((r, a, body))
                if extra:
                    assert 0 <= extra[0] <= 560
                    shown = self.child.stdout.read(extra[0])
                    assert len(shown) == extra[0]
                    self.excerpts.append(shown.decode())
        return state

    def bodies(self):
        self.call("view", "view")
        return [row[2] for row in self.rows]

    def hold(self, text, after=0):
        self.call("edit", "edited", text)
        self.call("start", "save", after=after)
        return self.call("saved", "held").token

    def release(self, after=0):
        self.call("now", "ready")
        self.call("release", "released", after=after)

    def queue(self, text, after=0):
        self.call("edit", "edited", text)
        self.call("start", "queued", after=after)


@contextmanager
def client(mode="desktop"):
    with subprocess.Popen([EXE, mode], stdin=subprocess.PIPE, stdout=subprocess.PIPE) as p:
        try:
            signal.alarm(15)
            c = Client(p)
            c.show_excerpts = mode == "desktop-ui"
            c.call("open", "opened")
            yield c
            p.stdin.close()
            assert p.wait(timeout=3) == 0 and p.stdout.read() == b""
        finally:
            signal.alarm(0)
            if p.poll() is None:
                p.kill()


def history(mode):
    observations = bytearray()
    with client(mode) as c, (REF / f"{mode}.in").open("rb") as events:
        steps = 0
        while line := events.readline():
            op, now, n = line.decode().split()
            text = events.read(int(n))
            arg = {"ack": 1, "earlier": 1}.get(op)
            c.call(op, text=text, now=int(now), arg=arg)
            bodies = c.bodies()
            s = c.state
            observations.extend(f"{s.running} {s.count} {s.seconds}\n".encode())
            for body in bodies:
                observations.extend(f"{len(body)}\n".encode() + body)
            steps += 1
        expected = (REF / f"{mode}.out").read_bytes()
        if observations != expected:
            pos = next((i for i, (a, b) in enumerate(zip(observations, expected)) if a != b),
                       min(len(observations), len(expected)))
            raise AssertionError((mode, pos, expected[max(0,pos-50):pos+80],
                                  observations[max(0,pos-50):pos+80]))
    print(f"ok   {steps} Rust {mode} snapshots, all draft, job and queue bytes")



def clock_and_scope():
    with client() as c:
        send = c.call
        text = "🦀\t雪 e\u0301\r\n".encode()
        draft = send("edit", "edited", text)
        first = send("start", "save")
        send("release", "stale")
        send("tick", "stale", now=8000)
        assert send("saved", "held", now=9000).left == 3000
        for ms in (0, 1, 999, 1000, 1001, 1999, 2000, 2999):
            s = send("tick", "held", now=9000 + ms)
            assert s.left == 3000 - ms and s.seconds == 3 - ms // 1000
        send("tick", "clock", now=9100)
        send("cancel", "cancelled")
        assert c.bodies() == [text, b""]
        send("edit", "stale", b"late", key=draft.draft)
        send("start", "stale", arg=draft.draft)
        second = send("retry", "save")
        assert second.token != first.token
        send("saved", "held")
        for op in ("tick", "now", "cancel", "failed", "stop", "reject", "ack", "done"):
            send(op, "stale", key=first.token)
        send("open", "scope", pane=2, thread=41)
        send("open", "opened", pane=2, thread=MAX)
        other = c.hold(b"pane two")
        send("move", "scope", key=77, arg=1)
        send("move", "moved", key=41, arg=1)
        send("tick", "scope", pane=1, thread=41, key=second.token)
        send("tick", "stale", pane=1, thread=MAX, key=second.token)
        assert c.bodies() == [b"", b"pane two"]
        send("gate", "ok", pane=2, thread=41, arg=1)
        send("tick", "blocked", now=14999)
        send("gate", "ok", arg=0)
        assert send("tick", "ready").left == 0
        send("tick", "stale")
        send("release", "released")
        send("release", "stale")
        send("cancel", "stale")
        send("done", "stale")
        send("ack", "active", arg=4)
        send("ack", "stale", arg=5)
        send("done", "idle")
        send("tick", "ready", pane=1, thread=MAX, key=other)
        send("failed", "cancelled")
        assert c.bodies() == [b"pane two", b""]
        send("close", "busy")
        send("edit", "edited")
        send("close", "closed")
        send("open", "scope", thread=41)
        send("close", "closed", pane=2, thread=41)
        send("open", "opened", thread=41)
        send("now", "stale", key=second.token)
    with client() as c:
        c.call("edit", "edited", b"last")
        c.call("start", "save", now=MAX - 3000)
        c.call("saved", "held")
        assert c.call("tick", "held", now=MAX - 1).left == 1
        c.call("tick", "ready", now=MAX)
    print("ok   checkpoint delay, countdown edges, maximum clock, stale events and swapped panes")


def validation():
    for mode in ("desktop", "terminal"):
        with client(mode) as c:
            send = c.call
            for text in (b"", b" ", "\u0085\u2007\u2029\u3000".encode(), b"x" * (LIMIT + 1),
                         b"x" * (2 * LIMIT + 1)):
                send("edit", "edited", text)
                send("start", "invalid")
                assert c.bodies()[0] == text
            for text in (b"invalid\0", b"\xc0\x80", b"\xf0\x9f\xa6", b"\xed\xa0\x80"):
                send("edit", "invalid", text)
            assert c.bodies()[0] == b"x" * (2 * LIMIT + 1)
            for text in (b"/brain", b"/github status", "\u2002/brain\u3000x".encode()):
                send("edit", "edited", text)
                assert send("start", "local", route=0).token == 0
                assert c.bodies()[0] == text
            data = b"/brainy " + "🦀".encode() * ((LIMIT - 8) // 4)
            c.hold(data)
            send("failed", "cancelled")
            assert c.bodies() == [data, b""]
            send("start", "target", route=0)
            c.hold(b"/Github")
            c.release()
            send("edit", "edited", b"/github")
            send("start", "command")
            c.queue(b"queued")
            stale = c.state.version
            for text in (b"/brain ", b"$organize-threads\nplan", b"/github"):
                send("amend", "command", text)
            send("amend", "invalid", b" ")
            send("amend", "invalid", b"y" * (LIMIT + 1))
            send("amend", "paused", b"edited")
            send("amend", "stale", b"stale", key=stale)
            send("withdraw", "stale", key=stale)
            send("later", "index", arg=MAX)
            assert c.bodies() == [b"", b"/Github", b"edited"]
    print("ok   UTF-8, Unicode spacing, local commands, stale edits and byte limits in both clients")


def lineage():
    original = "a🇯🇵\n\t\r\n\u3000".encode()
    for mode in ("desktop", "terminal"):
        with client(mode) as c:
            send = c.call
            c.hold(original, after=11)
            send("now", "ready")
            send("release", "route", route=6, after=11)
            assert c.bodies() == [original, b""]
            c.hold(original, after=11)
            send("now", "ready")
            send("release", "intervening", after=12)
            assert c.bodies() == [original, b""]
            c.hold(original, after=11)
            c.release(after=11)
            c.queue(b"first", after=11)
            c.queue(b"second", after=11)
            send("ack", "invalid", arg=11)
            send("ack", "active", arg=12)
            send("view", "view")
            assert c.rows[2:] == [(7, 12, b"first"), (7, 12, b"second")]
            c.queue(b"unrelated", after=99)
            send("done", "save" if mode == "desktop" else "held")
            if mode == "desktop":
                send("saved", "held")
            send("tick", "ready", now=3000)
            send("release", "released", after=12)
            if mode == "desktop":
                send("edit", "edited", b"too early")
                send("start", "busy")
                send("edit", "edited")
            send("ack", "active", arg=13)
            send("view", "view")
            assert c.rows[2:] == [(7, 13, b"second"), (7, 99, b"unrelated")]
            send("done", "save" if mode == "desktop" else "held")
            if mode == "desktop":
                send("saved", "held")
            send("tick", "ready", now=6000)
            send("release", "intervening", after=98)
            assert c.bodies() == [b"", b"", b"second", b"unrelated"]
            assert c.state.running == c.state.token == 0
    print("ok   route and predecessor conflicts, early queue entries and sibling acknowledgements")


def recovery():
    with client() as c:
        send = c.call
        original = "👩‍💻\r\nאב".encode()
        c.hold(original)
        send("edit", "edited", b"unfinished")
        send("start", "busy")
        send("cancel", "cancelled")
        assert c.bodies() == [b"unfinished", b"", original]
        send("resume", "review")
        assert c.rows == []
        send("withdraw", "occupied")
        send("edit", "edited")
        send("withdraw", "withdrawn")
        c.hold(original)
        c.release()
        queue = [f"message {i}".encode() for i in range(8)]
        for text in queue:
            c.queue(text)
        send("edit", "edited", b"keep")
        send("start", "full")
        send("reject", "recovered")
        assert c.bodies() == [b"keep", b"", original, *queue]
        send("start", "full")
        send("resume", "review")
        send("edit", "edited")
        send("withdraw", "withdrawn")
        send("start", "save")
        send("saved", "held")
        send("edit", "edited", b"new")
        send("cancel", "cancelled")
        assert c.bodies() == [b"new", b"", original, *queue]
    for mode in ("desktop", "terminal"):
        with client(mode) as c:
            send = c.call
            c.hold(b"first")
            c.release()
            c.queue(b"follow")
            send("edit", "edited", b"typed")
            stopped = send("stop", "stopping")
            assert stopped.stopping and not stopped.running
            send("stop", "stale")
            send("ack", "active", arg=1)
            send("done", "idle")
            assert c.bodies() == [b"typed", b"", b"follow"]
            assert not c.state.running
            send("resume", "save" if mode == "desktop" else "held")
            if mode == "desktop":
                send("saved", "held")
            send("tick", "ready", now=3000)
            send("release", "released", after=1)
            send("reject", "recovered")
            assert c.bodies() == [b"typed", b"", b"follow"]
            assert not c.state.running
    with client() as c:
        token = c.hold(b"retry me")
        c.release()
        c.call("ack", "active", arg=3)
        assert c.call("error", "idle").retry == token
        assert c.bodies() == [b"retry me", b""]
        c.call("retry", "save", after=3)
        c.call("failed", "cancelled")
        c.call("edit", "edited", b"changed")
        c.call("retry", "stale", key=token)
    print("ok   reserved ninth recovery slot, retry, stop before ack and in-flight typing")


def malformed():
    bad = [b"edit", b"v\n", b"x" * 256 + b"\n", frame("open", pane=5),
           frame("open", pane=0), frame("open", now=-1), frame("open", now=MAX + 1),
           frame("open")[:-1] + b" 1\n", frame("edit", data=b"abc")[:-1],
           b"edit 1 1 1 1 0 0 0 262146\n"]
    for data in bad:
        result = subprocess.run([EXE, "desktop"], input=data, capture_output=True, timeout=5)
        assert result.returncode == 2 and result.stderr.startswith(b"send:") and not result.stdout
    print(f"ok   {len(bad)} malformed and truncated frames")



def queue_excerpts():
    cases = json.loads((REF / "excerpts.json").read_text())
    assert len(cases) == 8
    with client("desktop-ui") as c:
        c.hold(b"initial")
        c.release()
        for raw, _ in cases:
            c.queue(raw.encode())
        assert c.bodies()[2:] == [raw.encode() for raw, _ in cases]
        assert c.excerpts == [shown for _, shown in cases]
        assert c.call("earlier", "moved", arg=1).selected == 0
        c.call("view", "view")
        assert c.excerpts[:2] == [cases[1][1], cases[0][1]]
        assert c.call("later", "moved", arg=0).selected == 1
        assert c.call("withdraw", "withdrawn", arg=4).selected == 4
        c.call("edit", "edited", b"")
        assert c.call("withdraw", "withdrawn", arg=6).selected == 5
    print("ok   eight Rust queue excerpts, exact bodies and reordered views")


def all_scalars():
    # Exclude NUL, which the event reader rejects, and surrogate code points.
    # Sentinels keep every tested scalar inside the untrimmed region.
    tested = 0
    with client("desktop-ui") as c:
        c.hold(b"initial")
        c.release()
        c.queue(b"placeholder")
        for first, end in ((1, 0xd800), (0xe000, 0x110000)):
            for start in range(first, end, 138):
                points = range(start, min(start + 138, end))
                raw = "x" + "".join(map(chr, points)) + "z"
                clean = "".join(" " if n < 32 or 127 <= n <= 159 else chr(n) for n in points)
                c.call("amend", "paused", raw.encode(), arg=0)
                assert c.bodies()[2:] == [raw.encode()]
                assert c.excerpts == ["x" + clean + "z"], hex(start)
                tested += len(points)
    assert tested == 1112063
    print(f"ok   {tested} nonzero Unicode scalars through the desktop queue")


def queued_editor():
    for mode in ("desktop", "terminal"):
        with client(mode) as c:
            send = c.call
            c.hold(b"initial")
            c.release()
            send("ack", "active", arg=2)
            c.queue(b"first", after=2)
            c.queue(b"second", after=2)
            send("done", "save" if mode == "desktop" else "held")
            if mode == "desktop":
                send("saved", "held")
            hold = c.state
            assert hold.following == 1
            editing = send("begin", "editing", arg=0 if mode == "desktop" else 1)
            assert editing.selected == 1 and not editing.running and not editing.token
            send("tick", "stale", key=hold.token, now=3001)
            send("amend", "command", b"/brain", arg=1)
            assert c.bodies() == [b"", b"", b"first", b"second"]
            send("begin", "editing", arg=1)
            send("amend", "stale", b"old", key=editing.version, arg=1)
            send("amend", "paused", b"changed", arg=1)
            assert c.bodies() == [b"", b"", b"first", b"changed"]
            assert c.rows[-1][:2] == (7, 2)
            send("resume", "save" if mode == "desktop" else "held")
            if mode == "desktop":
                send("saved", "held")
            send("gate", "ok", arg=1)
            send("ack", "stale", now=6001, arg=3)
            send("tick", "paused" if mode == "terminal" else "blocked")
            if mode == "desktop":
                send("stop", "cancelled")
            assert not c.state.token and not c.state.running
    print("ok   editing a timed queue revokes the old timer and invalidates reopened editors")


def pending_changes():
    with client() as c:
        send = c.call
        send("edit", "edited", b"original")
        preparing = send("start", "save")
        send("edit", "edited", b"typed while saving")
        send("failed", "cancelled")
        send("saved", "stale", key=preparing.token)
        assert c.bodies() == [b"typed while saving", b"", b"original"]
        send("start", "save", route=MAX)
        send("saved", "held")
        send("begin", "busy")
        send("tick", "ready", now=MAX)
        send("gate", "ok", arg=1)
        send("release", "blocked", route=MAX)
        send("failed", "cancelled")
        assert c.bodies() == [b"typed while saving", b"", b"original"]
    with client("terminal") as c:
        send = c.call
        send("edit", "edited", b"draft")
        send("start", "save")
        send("start", "busy")
        send("saved", "held")
        send("start", "ready")
        send("start", "busy")
        send("edit", "edited", b"changed")
        send("release", "stale")
        assert c.bodies() == [b"changed", b""]
    print("ok   typing during save, failed checkpoints, terminal second Enter and blocked release")


if __name__ == "__main__":
    history("desktop")
    history("terminal")
    clock_and_scope()
    validation()
    lineage()
    recovery()
    queued_editor()
    queue_excerpts()
    all_scalars()
    pending_changes()
    malformed()
