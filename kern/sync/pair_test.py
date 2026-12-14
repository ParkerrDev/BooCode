"""Two private synthetic workspaces. No transport or installed state."""
import fcntl
import os
from pathlib import Path
import resource
import struct
import subprocess
import tempfile
import zlib

from cases import A, B, WORK, SYNC, STORE, call, decode, log, manifest, parse, unpack, write

SCOPE = manifest(A)
BOTH = manifest(A, B)
TEXT = "  雪\r\n\t\u0301🦀\\\"\n".encode()


def local(db, *args, **kwargs):
    return call(db, *args, binary=STORE, **kwargs)


def create(db, name, fresh=True):
    root = db.parent / (db.name+"-project")
    root.mkdir(exist_ok=True)
    folder = os.fsencode(root)
    data = struct.pack("<II", len(name), len(folder))+name+folder
    verb = "create"
    if fresh:
        verb = "init"
        data += b"\1"
    return call(db, verb, data=data, binary=WORK / "projects")


def image(*dirs):
    return {path: path.read_bytes() for db in dirs for path in db.glob("draft-peer*.ktb")}


def position(data):
    record = parse(data.decode())
    assert record.columns == ("epoch", "generation", "sent", "received")
    row, = record.rows
    assert len(row[0]) == 32 and min(row[1:]) >= 0
    return row


class Pair:
    def __init__(self, root):
        self.a, self.b = root / "left", root / "right"
        create(self.a, b"Alpha")
        create(self.a, b"Beta", False)
        create(self.b, b"Beta")
        create(self.b, b"Alpha", False)
        self.left, self.right = (local(db, "workspace-id").strip().decode() for db in (self.a, self.b))
        self.scope = SCOPE
        self.pos = None

    def args(self, op, direction=None, pos=None):
        args = [op, self.b, self.left, self.right]
        if direction:
            args += [*(pos or self.pos)[:2], direction]
        return args

    def run(self, op, direction=None, frame=b"", *, error=None, pos=None, scope=None):
        data = (self.scope if scope is None else scope)+frame
        before = self.snapshot()
        result = call(self.a, *self.args(op, direction, pos), data=data, error=error)
        if error is not None or op in ("status", "offer"):
            assert self.snapshot() == before
        if error is None and op != "offer":
            self.pos = position(result)
        return result

    def snapshot(self):
        return image(self.a, self.b), log(self.a), log(self.b)

    def step(self, direction):
        old = self.pos
        frame = self.run("offer", direction)
        assert frame[:4] == b"DPG1" and frame[4:68] == (self.left+self.right).encode()
        assert frame[68:100] == old[0].encode()
        assert struct.unpack_from("<qB", frame, 100) == (old[1], int(direction == "ba"))
        assert struct.unpack("<I", frame[-4:])[0] == zlib.crc32(frame[:-4])
        index = 2 if direction == "ab" else 3
        rows = unpack(frame[109:-4], self.scope, old[index])
        self.run("apply", direction, frame)
        assert self.pos[index] == (rows[-1][0] if rows else old[index])
        assert self.pos[5-index] == old[5-index] and self.pos[1] == old[1]+bool(rows)
        return rows

    def converge(self):
        for _ in range(128):
            sent = self.step("ab")
            got = self.step("ba")
            if not sent and not got:
                return
        raise AssertionError("drafts failed to converge")


def save(db, project, text):
    local(db, "drafts", project, "save", data=text)


def versions(db, scope=SCOPE):
    result = {}
    after = 0
    for _ in range(129):
        rows = unpack(call(db, "export", after, data=scope), scope, after)
        if not rows:
            return result
        for seq, key, uid, body, family in rows:
            assert seq > after and uid not in result
            result[uid] = key, body, family
            after = seq
    raise AssertionError("too many export pages")


def binding(p):
    a, b = p.a, p.b
    save(a, 1, TEXT)
    save(b, 1, b"excluded")
    p.run("status", error="Missing")
    p.run("approve", scope=manifest(), error="nonempty")
    p.run("approve")
    assert p.pos[1:] == (0, 0, 0)
    p.run("approve", error="Existing")
    p.run("status", scope=BOTH, error="mismatch")
    p.run("offer", "ab", scope=manifest(B), error="mismatch")
    call(b, "status", a, p.right, p.left, data=SCOPE, error="mismatch")
    call(a, "status", b, p.right, p.left, data=SCOPE, error="identity")
    old = p.pos
    frame = p.run("offer", "ab")
    assert TEXT in frame and b"excluded" not in frame
    assert p.run("offer", "ab") == frame
    p.run("apply", "ba", frame, error="Stale")
    p.run("apply", "ab", frame, error="Stale draft generation", pos=(old[0], 1))
    for malformed in (frame[:-1], frame+b"x", frame[:109], b"", frame[1:]):
        p.run("apply", "ab", malformed, error="Stale")
    for i in (4, 36, 68, 100, 108, 122, frame.index(TEXT)):
        changed = bytearray(frame[:-4])
        changed[i] ^= 1
        p.run("apply", "ab", changed+struct.pack("<I", zlib.crc32(changed)), error="Stale")
    p.run("apply", "ab", frame)
    assert p.pos[1:] == (1, 1, 0)
    p.run("apply", "ab", frame, pos=old, error="Stale")
    p.run("apply", "ab", frame, error="Stale")
    p.converge()
    assert versions(a) == versions(b) and len(versions(b)) == 1
    uid, = versions(a)
    for db, project, body in ((a, 1, b"left edit"), (b, 2, b"right edit")):
        local(db, "drafts", project, "edit", uid.decode(), data=body)
        local(db, "compact")
    p.converge()
    assert versions(a) == versions(b)
    assert set(versions(b).values()) == {(A, None, None), (A, b"left edit", uid), (A, b"right edit", uid)}
    snap = image(a, b)
    assert len(snap) == 4
    for path, data in snap.items():
        assert path.stat().st_mode & 0o777 == 0o600
        assert all(body not in data for body in (TEXT, b"excluded", b"left edit", b"right edit"))
        assert decode(data).rows
    p.scope = BOTH
    p.run("status", error="mismatch")
    p.run("rescan")
    assert p.pos[0] != old[0] and p.pos[1:] == (0, 0, 0)
    p.converge()
    assert versions(a, BOTH) == versions(b, BOTH) and len(versions(a, BOTH)) == 4
    print("pairs: explicit scope, both directions, replay, forged pages, offline edits, compaction and rescan")


def damage(p):
    a, b = p.a, p.b
    save(a, 1, b"first")
    p.run("approve")
    before = image(a, b)
    old_log = log(b)
    p.step("ab")
    after = image(a, b)
    current = log(b)
    for path, data in after.items():
        path.unlink()
        p.run("status", error="Missing")
        for bad in (before[path], data[:-1], data[:-1]+bytes([data[-1]^1])):
            path.write_bytes(bad)
            path.chmod(0o600)
            p.run("status", error="")
        path.write_bytes(data)
        path.chmod(0o644)
        p.run("status", error="private")
        path.chmod(0o600)
        alias = path.with_suffix(".alias")
        path.rename(alias)
        path.symlink_to(alias)
        call(a, *p.args("rescan"), data=SCOPE, error="private")
        path.unlink()
        alias.rename(path)
    for path in after:
        if not path.name.endswith("-proof.ktb"):
            path.write_bytes(before[path])
    p.run("status", error="mismatch")
    for path, data in after.items():
        path.write_bytes(data)
    (b / "log.ktl").write_bytes(old_log)
    p.run("offer", "ab", error="Missing draft history")
    save(b, 2, b"reused sequence")
    p.run("status", error="Missing draft history")
    (b / "log.ktl").write_bytes(current[:-1])
    p.run("status", error="Incomplete")
    (b / "log.ktl").write_bytes(current)
    p.run("status")
    create(a, b"Alpha", False)
    p.run("status", error="Project changed")
    print("pairs: missing, corrupt, rolled-back and unsafe checkpoints, stale names and workspace rollback")


def identities(p):
    a, b = p.a, p.b
    path = b / "sync-id"
    data = path.read_bytes()
    path.unlink()
    p.run("approve", error="Missing")
    assert not path.exists()
    for value in (data[:-1], data+b"!", bytes.fromhex(p.left)):
        path.write_bytes(value)
        path.chmod(0o600)
        p.run("approve", error="identity")
    call(a, "approve", b, p.left, p.left, data=SCOPE, error="another workspace")
    path.write_bytes(data)
    b.chmod(0o755)
    p.run("approve", error="private")
    b.chmod(0o700)
    with (b / "lock").open("rb") as held:
        fcntl.flock(held, fcntl.LOCK_EX)
        p.run("approve", error="busy")
    p.run("approve")
    path.write_bytes(b"x"*16)
    p.run("status", error="identity")
    print("pairs: authoritative identities, copied IDs, lock contention and private directories")


def interrupted(p):
    a, b = p.a, p.b
    for i in range(7):
        save(a, 1, f"item {i}".encode())
    local(b, "compact")
    p.run("approve")
    frame = p.run("offer", "ab")
    prior = image(a, b)
    def stop():
        # The incoming log frame fits. The larger proof replacement does not.
        resource.setrlimit(resource.RLIMIT_FSIZE, (720, 720))
    args = [SYNC, a, *map(str, p.args("apply", "ab"))]
    result = subprocess.run(args, input=SCOPE+frame, capture_output=True, timeout=8, preexec_fn=stop)
    assert result.returncode and not result.stdout and image(a, b) == prior
    assert versions(a) == versions(b) and len(versions(a)) == 7
    committed = log(b)
    p.run("apply", "ab", frame)
    assert log(b) == committed and p.pos[2] == 7
    # Every prefix of the four durable replacements can survive a crash.
    final = image(a, b)
    order = [next(path for path in final if path.parent == db and path.name.endswith("-proof.ktb") == proof)
             for db in (a, b) for proof in (True, False)]
    for cut in (1, 2, 3):
        for i, path in enumerate(order):
            path.write_bytes((final if i < cut else prior)[path])
        p.run("status", error="")
        p.run("apply", "ab", frame, error="")
    p.run("rescan")
    assert p.pos[1:] == (0, 0, 0)
    p.run("apply", "ab", frame, error="Stale")
    p.converge()
    assert log(b) == committed
    save(a, 1, b"lost response")
    request = p.run("offer", "ab")
    args = [SYNC, a, *map(str, p.args("apply", "ab"))]
    old = p.pos
    with subprocess.Popen(args, stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.PIPE) as task:
        task.stdout.close()
        task.stdin.write(SCOPE+request)
        task.stdin.close()
        assert task.wait(timeout=8)
    p.run("status")
    assert p.pos[1] == old[1]+1
    p.run("apply", "ab", request, pos=old, error="Stale")
    p.converge()
    assert versions(a) == versions(b) and len(versions(a)) == 8
    print("pairs: interrupted acknowledgement, repeated page, partial checkpoints and lost response")


def pages(p):
    for i in range(36):
        save(p.a, 1, f"page {i}".encode())
    p.run("approve")
    assert len(p.step("ab")) == 32
    page = p.run("offer", "ab")
    uid, *_ = versions(p.a)
    local(p.a, "drafts", 1, "discard", uid.decode())
    p.run("apply", "ab", page, error="Stale")
    p.converge()
    assert versions(p.a) == versions(p.b) and len(versions(p.a)) == 36
    assert versions(p.b)[uid] == (A, None, None)
    print("pairs: pagination, intervening deletion and complete replay")


def capacity(p):
    save(p.a, 1, TEXT)
    rows = [(i, 2, f"{i:032x}", f"body {i}") for i in range(1, 4097)]
    write(p.b, "project_drafts", rows)
    p.run("approve")
    p.run("status")
    request = p.run("offer", "ab")
    p.run("apply", "ab", request, error="Too many saved drafts")
    assert len(versions(p.a)) == 1
    proof = next(p.b.glob("draft-peer-*-proof.ktb"))
    assert len(decode(proof.read_bytes()).rows) == 4096
    print("pairs: full 4096-row checkpoint, preflight refusal before excess receiver append")


if __name__ == "__main__":
    for test in (identities, binding, damage, interrupted, pages, capacity):
        with tempfile.TemporaryDirectory(dir=WORK) as folder:
            test(Pair(Path(folder)))
