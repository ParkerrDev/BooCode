"""Offline caller evidence lives outside both synthetic workspaces."""
from concurrent.futures import ThreadPoolExecutor
import os
from pathlib import Path
import resource
import select
import subprocess
import tempfile

from build import once, source
from cases import SYNC, WORK, Table, decode, encode, log
from pair_test import Pair, BOTH, SCOPE, TEXT, image, local, save, versions
from run_test import drive, report

FIELDS = "left right epoch generation sent received scope checkpoint".split()


class Host:
    def __init__(self, p, name="caller"):
        self.p = p
        self.root = p.a.parent / name
        self.root.mkdir(mode=0o700)
        self.record = self.root / "draft-pin.ktb"
        self.pending = self.root / "draft-pin.pending"

    def pin_args(self):
        p = self.p
        return ["pin", p.a, p.b, p.left, p.right, *p.pos[:2], "confirm"]

    def args(self, *budget):
        return ["exchange", self.p.a, self.p.b, *budget]

    def command(self, args):
        return [SYNC, self.root, *map(str, args)]

    def invoke(self, args, data=b"", error=None):
        prior = self.p.snapshot()
        raw = self.record.read_bytes() if self.record.is_file() else None
        result = subprocess.run(self.command(args), input=data, env={}, cwd=self.root.parent,
                                capture_output=True, timeout=10)
        if error is not None:
            assert result.returncode == 2 and not result.stdout and error.encode() in result.stderr, result
            assert self.p.snapshot() == prior
            assert raw == (self.record.read_bytes() if self.record.is_file() else None)
            return
        assert result.returncode == 0 and not result.stderr, result
        return result.stdout

    def read(self):
        raw = self.invoke(["pinned"])
        assert raw == self.record.read_bytes() and not self.pending.exists()
        assert self.record.stat().st_mode & 0o777 == 0o600
        t = decode(raw)
        assert t.columns == tuple(FIELDS)
        row, = t.rows
        p = self.p
        assert row[:7] == (p.left, p.right, *p.pos, p.scope), row
        assert len(row[7]) == 64 and bytes.fromhex(row[7])
        return raw

    def pin(self):
        before = self.p.snapshot()
        assert self.invoke(self.pin_args(), self.p.scope) == self.read()
        assert before == self.p.snapshot()

    def exchange(self, *budget):
        result = report(self.p, self.invoke(self.args(*budget)))
        self.read()
        return result


def consent(p):
    h = Host(p)
    p.pos = ("0"*32, 0, 0, 0)
    h.invoke(h.pin_args(), SCOPE, "Missing")
    p.run("approve")
    args = h.pin_args()
    for bad, error in ((args[:-1], "confirmation"), (args[:-1]+["yes"], "confirmation"),
                       (args[:3]+[p.right, p.left]+args[5:], "identity"),
                       (args[:5]+["a"*32, 0, "confirm"], "Stale"),
                       (args[:6]+[1, "confirm"], "Stale")):
        h.invoke(bad, SCOPE, error)
    h.invoke(args, BOTH, "mismatch")
    h.invoke(args, SCOPE+b"x", "nonempty")
    h.invoke(["pinned"], error="Missing")
    h.invoke(h.args(), error="Missing")
    # Empty proofs alone cannot rule out an impossible generation in two
    # matching, rechecksummed headers. Refuse to create an unreadable pin.
    files = image(p.a, p.b)
    for path, raw in files.items():
        if not path.name.endswith("-proof.ktb"):
            t = decode(raw)
            row, = t.rows
            path.write_bytes(encode(Table(t.columns, (row[:3]+(2,)+row[4:],))))
    h.invoke(args[:6]+[2, "confirm"], SCOPE, "generation")
    for path, raw in files.items():
        path.write_bytes(raw)
    assert not list(h.root.iterdir())
    h.pin()
    h.invoke(args, SCOPE, "Existing")
    h.invoke(["pinned"], SCOPE, "Unexpected")
    h.invoke(h.args(), SCOPE, "Unexpected")
    h.invoke(h.args(129), error="rounds")
    h.invoke(["exchange", p.b, p.a], error="identity")
    h.invoke(["exchange", p.a, p.a], error="busy")
    mtime = h.record.stat().st_mtime_ns
    assert h.exchange() == (0, 0, 0, 0, 0, "complete")
    assert h.record.stat().st_mtime_ns == mtime
    save(p.b, 1, b"omitted")
    save(p.b, 2, TEXT)
    assert h.exchange(1) == (1, 0, 1, 0, 1, "resume")
    assert TEXT not in h.read() and b"omitted" not in h.read()
    local(p.a, "compact")
    local(p.b, "compact")
    assert h.exchange() == (1, 1, 0, 1, 0, "complete")
    assert versions(p.a) == versions(p.b) and len(versions(p.a, BOTH)) == 1
    assert h.exchange()[0] == 0
    p.run("rescan")
    h.invoke(h.args(), error="mismatch")
    print("host: explicit pin, empty environment, exact read, rejected scope, reverse, resume and compaction")


def paths(p):
    p.run("approve")
    h = Host(p)
    args = h.pin_args()
    h.root.chmod(0o755)
    h.invoke(args, SCOPE, "private")
    h.root.chmod(0o700)
    child = p.a / "nested"
    child.mkdir(mode=0o700)
    alias = p.a.parent / "alias"
    alias.symlink_to(p.a.parent)
    for bad in (p.a, p.b, child, p.a.parent, alias / h.root.name, "relative", str(h.root)+"/.."):
        result = subprocess.run([SYNC, bad, *map(str, args)], input=SCOPE, env={}, capture_output=True, timeout=5)
        assert result.returncode == 2 and not result.stdout and result.stderr, result
    assert not list(p.a.parent.rglob("draft-pin*"))
    h.pin()
    h.invoke(["exchange", alias / "left", p.b], error="links")
    h.record.chmod(0o644)
    h.invoke(h.args(), error="private")
    h.record.chmod(0o600)
    other = h.root / "other"
    os.link(h.record, other)
    h.invoke(["pinned"], error="private")
    h.record.unlink()
    h.record.symlink_to(other)
    h.invoke(h.args(), error="private")
    h.record.unlink()
    h.invoke(h.args(), error="Missing")
    assert not h.record.exists()
    print("host: disjoint private directories, path components, symlinks, hard links, missing record")


def damage(p):
    p.run("approve")
    h = Host(p)
    h.pin()
    good = h.read()
    t = decode(good)
    row, = t.rows
    for bad in (good[:-1], b"", good+b"!", good[:-1]+bytes([good[-1]^1])):
        h.record.write_bytes(bad)
        h.invoke(["pinned"], error="")
        h.invoke(h.args(), error="")
    for index, value in ((0, p.right), (1, "X"*32), (2, None), (3, -1), (4, 5),
                         (6, SCOPE+b"!"), (6, SCOPE[:-1]+b"Z"), (7, "bad")):
        h.record.write_bytes(encode(Table(t.columns, (row[:index]+(value,)+row[index+1:],))))
        h.invoke(["pinned"], error="")
        h.invoke(h.args(), error="")
    h.record.write_bytes(good)
    prior, a, b = p.snapshot()
    save(p.a, 1, b"original")
    h.exchange()
    current = h.read()
    h.record.write_bytes(good)
    h.invoke(h.args(), error="Stale")
    h.record.write_bytes(current)
    # Restore both stores completely while retaining the independent pin.
    for path, raw in prior.items():
        path.write_bytes(raw)
    (p.a / "log.ktl").write_bytes(a)
    (p.b / "log.ktl").write_bytes(b)
    h.invoke(h.args(), error="Stale")
    # Branch from the restored pair with the same cursors and generation.
    # The different proof digests must still invalidate the pin.
    last = p.pos
    p.run("status")
    save(p.a, 1, b"different")
    drive(p)
    assert p.pos == last
    h.invoke(h.args(), error="mismatch")
    assert h.read() == current
    print("host: malformed evidence, old pin, coordinated rollback and divergent same-generation proof")


def failed(p):
    h = Host(p)
    p.run("approve")
    h.pin()
    save(p.a, 1, b"unpublished")
    before = p.snapshot()
    prior = h.read()

    def limit():
        resource.setrlimit(resource.RLIMIT_FSIZE, (32, 32))

    result = subprocess.run(h.command(h.args()), env={}, input=b"", capture_output=True,
                            preexec_fn=limit, timeout=8)
    assert result.returncode and not result.stdout and h.record.read_bytes() == prior
    assert p.snapshot() == before and h.pending.stat().st_size == 32
    h.invoke(h.args(), error="Pending")
    h.invoke(["pinned"], error="Pending")
    h.invoke(h.pin_args(), SCOPE, "Pending")
    # Explicitly establish trust in a new directory. No stale file is adopted.
    replacement = Host(p, "reviewed")
    replacement.pin()
    assert replacement.exchange()[-1] == "complete"
    assert h.pending.stat().st_size == 32 and versions(p.a) == versions(p.b)
    print("host: short write before any append, retained barrier and explicit fresh pin")


def compete(p):
    h = Host(p)
    p.run("approve")
    args = h.command(h.pin_args())

    def pin(_):
        return subprocess.run(args, env={}, input=SCOPE, capture_output=True, timeout=8)

    with ThreadPoolExecutor(2) as pool:
        attempts = list(pool.map(pin, range(2)))
    assert sorted(item.returncode for item in attempts) == [0, 2]
    assert next(item.stdout for item in attempts if not item.returncode) == h.read()
    assert not next(item.stdout for item in attempts if item.returncode)
    print("host: simultaneous consent calls publish a single pin")


def pause_build():
    # Only the disposable binary signals at these two boundaries. fd 2
    # carries test releases. Neither endpoint needs a runtime test hook.
    gate = """
      write(1,head,0,put(head,0,"!"));
      if read(2,head,0,1)!=1 { fail("Missing release"); }
    """
    src = source()
    marker = "    if host_mode==3 { host_stage(start,size); }"
    src = once(src, marker, marker+gate)
    marker = "    if host_mode==3 { host_publish(); }"
    src = once(src, marker, gate+marker)
    task = WORK / "host_pause.kn"
    task.write_text(src)
    subprocess.run([os.environ["KERN"], "build", task, "--files", "--io",
                    "--include", os.environ["KERN_TREE"], "-o", WORK / "host_pause"], check=True)


def interrupted(p):
    p.run("approve")
    h = Host(p)
    h.pin()
    before = h.read()
    save(p.a, 1, TEXT)
    old = p.snapshot()
    cmd = h.command(h.args())
    cmd[0] = WORK / "host_pause"
    rd, wr = os.pipe()
    with os.fdopen(rd, "rb") as read_end, os.fdopen(wr, "wb", buffering=0) as release, \
            subprocess.Popen(cmd, env={}, stdin=subprocess.DEVNULL, stdout=subprocess.PIPE, stderr=read_end) as job:
        try:
            for index in range(2):
                assert select.select([job.stdout], [], [], 8)[0] and job.stdout.read(1) == b"!"
                assert h.pending.exists() and h.record.read_bytes() == before
                h.invoke(h.args(), error="busy")
                h.invoke(["pinned"], error="busy")
                if index == 0:
                    assert p.snapshot() == old
                    release.write(b"1")
                else:
                    assert image(p.a, p.b) != old[0] and log(p.b) != old[2]
                    job.kill()
                    assert job.wait(timeout=5)
        finally:
            if job.poll() is None:
                job.kill()
    h.invoke(h.args(), error="Pending")
    h.invoke(["pinned"], error="Pending")
    # Even loss of the pending name must not let a stale record advance.
    h.pending.rename(h.root / "saved-for-review")
    h.invoke(h.args(), error="Stale")
    assert h.read() == before
    p.run("status")
    assert versions(p.a) == versions(p.b) and p.pos[1] == 2
    approved = Host(p, "reviewed")
    approved.pin()
    assert approved.exchange()[0] == 0
    print("host: durable stage, caller serialization, killed before pin rename and stale publication")


def lost(p):
    p.scope = BOTH
    p.run("approve")
    h = Host(p)
    for args, data in ((h.pin_args(), BOTH), (h.args(), b"")):
        if not data:
            save(p.b, 1, b"after pin")
            save(p.a, 1, TEXT)
        with subprocess.Popen(h.command(args), env={}, stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                              stderr=subprocess.PIPE) as job:
            job.stdout.close()
            job.stdin.write(data)
            job.stdin.close()
            assert job.wait(timeout=8)
        p.run("status")
        h.read()
    assert versions(p.a, BOTH) == versions(p.b, BOTH) and len(versions(p.b, BOTH)) == 2
    snap = p.snapshot()
    assert h.exchange()[0] == 0 and p.snapshot() == snap
    print("host: lost pin and exchange replies, exact multi-project manifest and no duplicate append")


if __name__ == "__main__":
    pause_build()
    for test in (consent, paths, damage, failed, compete, interrupted, lost):
        with tempfile.TemporaryDirectory(dir=WORK) as folder:
            test(Pair(Path(folder)))
