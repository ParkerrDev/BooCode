"""Desktop bound-panel files, process death and the raw durable protocol.

Run with a directory containing durable. Add --arm for an Arm build of durable.
All store identities, attachments and receipts here are synthetic.
"""
from contextlib import contextmanager
import os
from pathlib import Path
import signal
from struct import unpack_from
import subprocess
import sys
from tempfile import TemporaryDirectory

from build import build, source
from compare import frame, State
from digest_source import digest_source

sys.path.insert(0, os.environ["KERN_TREE"])
from forms.storage import decode, encode
from forms.table import Table

ARM = sys.argv[2:] == ["--arm"]
RUN = ["qemu-aarch64-static"] if ARM else []
DURABLE = Path(sys.argv[1]).resolve() / "durable"
WORKSPACE = "12" * 16
ROUTE = b"1" * 64
PREV = b"2" * 64
FILES = b"a" * 64 + bytes([100])
OTHER = b"b" * 64 + bytes([1])
BLANK = "\u2003\n\t".encode()
DEFAULT = b"Review the attached files."
MAX = "夏".encode() * 43690 + b"ab"


def checksum_tool(root):
    # Use the same release hash primitive as the real store, without creating a store.
    program = """task {
  buf arena[160];
  var arena_used;
""" + digest_source() + """
  proc main() {
    while arena_used<96 {
      let n=read(0,arena,arena_used,96-arena_used);
      if n==0 { return 1; }
      arena_used=arena_used+n;
    }
    let result=send_digest(0,96);
    write(1,arena,result,64);
    return 0;
  }
}
"""
    task = root / "hash.kn"
    task.write_text(program)
    binary = root / "hash"
    subprocess.run([os.environ["KERN"], "build", task, "--io", "-o", binary], check=True)
    return binary


def command(path, tool=DURABLE, protocol="bound-panel"):
    return [*RUN, tool, path, WORKSPACE, "desktop", "1", protocol]


def snapshot(path):
    return path / f"send.{WORKSPACE}.desktop.1.ktb"


class Panel:
    def __init__(self, child, checksum):
        self.child, self.checksum = child, checksum
        header = child.stdout.readline().split()
        assert header[:2] == [b"ready", b"1"] and len(header) == 6, header
        self.state = None
        self.pane, self.thread = 1, 41

    def send(self, op, data=b"", *, key=None, arg=0, route=0, after=0):
        if key is None:
            key = self.state.token if self.state else 0
        self.child.stdin.write(frame(op, pane=self.pane, thread=self.thread, key=key,
                                     arg=arg, route=route, after=after, data=data))
        self.child.stdin.flush()

    def call(self, op, expect, data=b"", **fields):
        self.send(op, data, **fields)
        pipe = self.child.stdout
        words = pipe.readline().split()
        assert len(words) == 16 and words[0].decode() == expect, (op, expect, words)
        self.state = s = State(*map(int, words[1:]))
        self.pane, self.thread = s.pane, s.thread
        if op in ("bind", "inspect", "view") or op.endswith("+"):
            self.rows = []
            for _ in range(2 + s.count):
                row = pipe.readline().split()
                assert len(row) in (3, 5), row
                n = int(row[2])
                meta = row[4] + bytes([int(row[3])]) if len(row) == 5 else None
                self.rows.append((pipe.read(n), meta))
            size = int.from_bytes(pipe.read(4), "little")
            assert 16 <= size <= 5092
            panel = pipe.read(size)
            assert unpack_from("<QQ", panel) == (s.thread, s.version)
            self.excerpts = []
            pos = 16
            for _ in range(s.count):
                n, = unpack_from("<I", panel, pos)
                assert 0 < n <= 560
                self.excerpts.append(panel[pos+4:pos+4+n])
                pos += 4 + n
            assert pos == len(panel) == size
        return s

    def queue(self, text, meta=FILES, expected="queued", **fields):
        self.call("queue-files+", expected, meta + text + ROUTE + PREV, route=64, after=64, **fields)

    def packet(self, op):
        self.send(op)
        name, n = self.child.stdout.readline().split()
        assert name == b"packet"
        return self.child.stdout.read(int(n))

    def release(self, pred=PREV):
        self.call("saved+", "held")
        self.call("now+", "ready")
        self.call("release+", "released", ROUTE + pred, route=64, after=len(pred))
        return self.packet("probe")

    def proof(self, query, turn=b"c" * 32):
        data = query[4:68] + turn
        assert len(data) == 96
        return data + subprocess.check_output([self.checksum], input=data, timeout=3)

    def active(self):
        self.call("bind", "view", key=0)
        self.call("edit+", "edited", b"first", key=self.state.draft)
        self.call("start+", "save", ROUTE, route=64, arg=self.state.draft)
        probe = self.release(b"")
        self.call("settle+", "active", self.proof(probe))

    def crash(self):
        self.child.kill()
        assert self.child.wait(timeout=3) == -signal.SIGKILL


@contextmanager
def panel(path, checksum, tool=DURABLE):
    with subprocess.Popen(command(path, tool), stdin=subprocess.PIPE, stdout=subprocess.PIPE) as child:
        signal.alarm(15)
        try:
            yield Panel(child, checksum)
            if child.poll() is None:
                child.stdin.close()
                assert child.wait(timeout=3) == 0 and not child.stdout.read()
        finally:
            signal.alarm(0)
            if child.poll() is None:
                child.kill()


def admission(path, checksum):
    with panel(path, checksum) as p:
        p.active()
        old = snapshot(path).read_bytes()
        for text in (b"/brain", BLANK+b"/github now", b"$organize-threads", b"x\0", b"\xff", MAX+b"!"):
            p.queue(text, expected="invalid")
        for meta in (b"", FILES[:64], FILES[:64]+b"\0", FILES[:64]+bytes([101]), FILES.upper()):
            p.queue(b"", meta, "invalid")
        p.queue(b"test", expected="invalid", key=0)
        p.queue(b"test", expected="invalid", arg=1)
        p.call("queue-files+", "invalid", FILES+ROUTE, route=64)
        p.call("queue-files+", "target", FILES+ROUTE+PREV.upper(), route=63, after=64)
        p.call("queue-text+", "invalid", BLANK+ROUTE+PREV, route=64, after=64)
        p.call("gate+", "ok", arg=1)
        p.queue(b"test", expected="invalid")
        p.call("gate+", "ok")
        assert snapshot(path).read_bytes() == old
        p.queue(MAX)
        p.queue(DEFAULT, expected="duplicate")
        p.call("queue-text+", "queued", b"text"+ROUTE+PREV, route=64, after=64)
        p.queue(BLANK, OTHER)
        assert p.rows[2:] == [(MAX, FILES), (b"text", None), (BLANK, OTHER)]
        assert p.excerpts == ["夏".encode()*140, b"text", DEFAULT]
        p.call("earlier+", "moved", key=p.state.version, arg=2)
        for blank in (b"", BLANK):
            p.call("amend+", "invalid", blank, key=p.state.version)
        p.call("amend+", "paused", b"edited", key=p.state.version)
        p.call("amend+", "invalid", b"", key=p.state.version, arg=2)
        p.call("amend+", "command", b"/brain", key=p.state.version)
        assert p.rows[2:] == [(b"edited", FILES), (BLANK, OTHER), (b"text", None)]
        p.crash()
    for _ in range(2):
        with panel(path, checksum) as p:
            p.call("inspect", "view")
            assert p.state.phase == p.state.running == 0
            assert p.rows[2:] == [(b"edited", FILES), (BLANK, OTHER), (b"text", None)]
            assert p.excerpts == [b"edited", DEFAULT, b"text"]
            before = snapshot(path).read_bytes()
            v = p.state.version
            for op in ("withdraw+", "discard+"):
                p.call(op, "invalid", key=v)
            for meta, index, version in ((OTHER, 0, v), (FILES, 1, v), (FILES, 0, v-1),
                                         (FILES[:64]+b"\1", 0, v), (FILES, 2, v)):
                p.call("withdraw-files+", "stale", meta, key=version, arg=index)
            assert snapshot(path).read_bytes() == before
    with panel(path, checksum) as p:
        p.call("inspect", "view")
        p.call("withdraw-files+", "discarded", FILES, key=p.state.version)
        assert p.rows[2:] == [(BLANK, OTHER), (b"text", None)]
        p.call("withdraw-files+", "discarded", OTHER, key=p.state.version)
        assert p.rows[2:] == [(b"text", None)]
    print("PASS admission, maximum prompt, mixed reorder, raw edits and guarded withdrawal")


def release_recovery(path, checksum):
    with panel(path, checksum) as p:
        p.active()
        p.queue(BLANK)
        p.queue(DEFAULT, OTHER)
        p.call("withdraw-files+", "invalid", FILES, key=p.state.version)
        p.call("done+", "save")
        assert p.rows[1:] == [(BLANK, FILES), (DEFAULT, OTHER)]
        p.crash()
    with panel(path, checksum) as p:
        p.call("inspect", "view")
        assert p.rows[2:] == [(BLANK, FILES), (DEFAULT, OTHER)] and not p.state.running
        p.call("resume+", "save", key=p.state.version)
        p.call("park-hold+", "paused")
        p.call("resume+", "save", key=p.state.version)
        query = p.release()
        assert query[284:] == DEFAULT and p.packet("dispatch")[284:] == DEFAULT
        p.crash()
    with panel(path, checksum) as p:
        p.call("inspect", "view")
        assert p.rows[1:] == [(BLANK, FILES), (DEFAULT, OTHER)]
        assert not p.packet("dispatch") and p.packet("probe") == query
        p.call("settle-lost+", "recovered", p.proof(query, bytes(32)))
        assert p.rows[2:] == [(BLANK, FILES), (DEFAULT, OTHER)] and not p.state.running
        p.call("resume+", "save", key=p.state.version)
        query = p.release()
        p.crash()
    with panel(path, checksum) as p:
        p.call("inspect", "view")
        assert not p.packet("dispatch") and p.packet("probe") == query
        p.call("settle-lost+", "reconciled", p.proof(query))
        assert p.rows[1:] == [(b"", None), (DEFAULT, OTHER)]
        p.call("resume+", "save", key=p.state.version)
        p.call("saved+", "held")
        p.call("now+", "ready")
        p.call("release+", "intervening", ROUTE + PREV, route=64, after=64)
        assert p.rows[2:] == [(DEFAULT, OTHER)]
    print("PASS held head, raw blank, exact query, absence and accepted restart")


def capacity(path, checksum):
    with panel(path, checksum) as p:
        p.active()
        p.queue(b"")
        p.call("done+", "save")
        query = p.release()
        p.call("settle+", "active", p.proof(query))
        p.queue(b"duplicate job", expected="duplicate")
        for i in range(8):
            p.queue(MAX, bytes([48+i])*64 + bytes([i+1]))
        p.queue(b"ninth", OTHER, "full")
        assert p.state.count == 8 and p.rows[1] == (b"", FILES)
        p.call("error+", "idle")
        assert not p.state.retry and p.rows[:2] == [(b"", None)]*2
        p.thread = 42
        p.active()
        p.queue(b"duplicate sibling", b"0"*64+b"\1", "duplicate")
        p.queue(b"second", OTHER)
        p.crash()
    with panel(path, checksum) as p:
        p.call("inspect", "view")
        assert p.rows[2:] == [(MAX, bytes([48+i])*64+bytes([i+1])) for i in range(8)]
        p.thread = 42
        p.call("inspect", "view")
        assert p.rows[2:] == [(b"second", OTHER)]
    print("PASS eight maximum prompts, rejected ninth, duplicate job and cross-pane owners")


def corrupt(path, checksum):
    with panel(path, checksum) as p:
        p.active()
        p.queue(b"first")
        p.queue(b"second", OTHER)
        p.call("done+", "save")
        query = p.release()
        p.crash()
    image = snapshot(path)
    data = image.read_bytes()
    table = decode(data)
    route = table.rows[2][9]
    assert len(route) == 131
    for r, c, val in ((1, 9, route), (2, 12, 0), (2, 10, ""), (3, 9, route),
                      (3, 9, route[:-1]), (3, 9, route[:128]+"000"), (3, 9, route[:128]+"101"),
                      (3, 9, route[:128]+"0a1"), (3, 9, route[:64]+"Z"*64+"001"),
                      (3, 14, "$organize-threads"), (3, 13, 1), (2, 14, "x"*131073)):
        rows = list(table.rows)
        rows[r] = rows[r][:c] + (val,) + rows[r][c+1:]
        bad = encode(Table(table.columns, tuple(rows)))
        image.write_bytes(bad)
        proc = subprocess.run(command(path), input=b"", capture_output=True, timeout=5)
        assert proc.returncode == 2 and not proc.stdout and image.read_bytes() == bad, (r, c, proc)
    image.write_bytes(data)
    for protocol in ("bound", "bound-ui"):
        proc = subprocess.run(command(path, protocol=protocol), input=b"", capture_output=True, timeout=5)
        assert proc.returncode == 2 and not proc.stdout and image.read_bytes() == data
    with panel(path, checksum) as p:
        p.call("inspect", "view")
        assert p.packet("probe") == query
    print("PASS twelve invalid snapshots and two incompatible desktop readers")


def interrupted(root, checksum):
    program = source(arm=ARM)
    before = '    try rename(temporary,staging_n,path,file_n)'
    after = '    try sync(directory_fd) else { fail("recovery: directory sync failed"); }'
    # Stop on either side of the atomic rename, before any worker acknowledgement.
    pause = '''    if is(header,verb,"queue-files") || is(header,verb,"withdraw-files") {
      byte(1,46);
      if read(0,incoming,0,1)!=1 { fail("missing handshake"); }
    }
'''
    assert program.count(before) == program.count(after) == 1
    tool = root / "paused"
    build(tool, program.replace(before, pause+before).replace(after, after+"\n"+pause), arm=ARM)
    for op in ("queue-files+", "withdraw-files+"):
        for published in (False, True):
            path = root / f"interrupt-{op}-{published}"
            if op == "withdraw-files+":
                with panel(path, checksum) as p:
                    p.active()
                    p.queue(BLANK)
            with panel(path, checksum, tool) as p:
                if op == "queue-files+":
                    p.active()
                    p.send(op, FILES+BLANK+ROUTE+PREV, route=64, after=64)
                else:
                    p.call("inspect", "view")
                    p.send(op, FILES, key=p.state.version)
                assert p.child.stdout.read(1) == b"."
                if published:
                    p.child.stdin.write(b"+")
                    p.child.stdin.flush()
                    assert p.child.stdout.read(1) == b"."
                p.crash()
            for _ in range(2):
                with panel(path, checksum) as p:
                    p.call("inspect", "view")
                    owned = published == (op == "queue-files+")
                    assert p.rows[2:] == ([(BLANK, FILES)] if owned else [])
                    assert not p.state.phase and not p.state.running
    print("PASS four interrupted transfers and two successive restarts per checkpoint")


def main():
    with TemporaryDirectory() as directory:
        root = Path(directory)
        checksum = checksum_tool(root)
        admission(root/"admission", checksum)
        release_recovery(root/"release", checksum)
        capacity(root/"capacity", checksum)
        corrupt(root/"corrupt", checksum)
        interrupted(root, checksum)


if __name__ == "__main__":
    main()
