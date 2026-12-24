"""Exercise the native pair driver with independent caller evidence."""
import os
from pathlib import Path
import select
import subprocess
import tempfile

from build import once, source
from cases import A, B, DRAFTS, FAMILY, WORK, SYNC, STORE, decode, log, parse, write
from pair_test import Pair, SCOPE, BOTH, TEXT, image, local, save, versions

COLUMNS = "left right epoch generation sent received rounds pages_ab pages_ba rows_ab rows_ba outcome"


def command(p, *args, pos=None):
    return [SYNC, p.a, *p.args("run"), *map(str, (pos or p.pos)[:2]), *map(str, args)]


def reject(p, cmd, error, scope=SCOPE):
    before = p.snapshot()
    result = subprocess.run(cmd, input=scope, capture_output=True, env={}, timeout=8)
    assert result.returncode == 2 and error.encode() in result.stderr and not result.stdout, result
    assert p.snapshot() == before


def report(p, raw):
    result = parse(raw.decode())
    assert result.columns == tuple(COLUMNS.split())
    row, = result.rows
    assert row[:3] == (p.left, p.right, p.pos[0])
    rounds, ab, ba, sent, received, outcome = row[6:]
    assert row[3] == p.pos[1]+ab+ba and row[4] >= p.pos[2] and row[5] >= p.pos[3]
    assert max(ab, ba) <= rounds <= min(128, ab+ba)
    assert ab <= sent <= 32*ab and ba <= received <= 32*ba
    assert outcome in ("complete", "resume")
    p.run("status")
    assert p.pos == row[2:6]
    return row[6:]


def drive(p, *args):
    result = subprocess.run(command(p, *args), input=p.scope, capture_output=True,
                            cwd=p.a.parent, env={}, timeout=45)
    assert result.returncode == 0 and not result.stderr, result
    return report(p, result.stdout)


def idle(p):
    before = p.snapshot()
    times = {path: path.stat().st_mtime_ns for path in before[0]}
    assert drive(p) == (0, 0, 0, 0, 0, "complete")
    assert p.snapshot() == before and all(path.stat().st_mtime_ns == t for path, t in times.items())


def evidence(p):
    reject(p, command(p, pos=("a"*32, 0)), "Missing")
    p.run("approve")
    idle(p)
    save(p.a, 1, TEXT)
    save(p.b, 1, b"excluded")
    old = p.pos
    prior = image(p.a, p.b)
    for args in ((0,), (-1,), (129,), (1, 2)):
        reject(p, command(p, *args), "")
    reject(p, command(p)[:-1], "arguments")
    reject(p, command(p), "mismatch", BOTH)
    reject(p, command(p), "nonempty", SCOPE+b"x")
    reject(p, command(p, pos=("0"*32, 0)), "Stale")
    reject(p, command(p, pos=(old[0], 1)), "Stale")
    swapped = command(p)
    swapped[4], swapped[5] = swapped[5], swapped[4]
    reject(p, swapped, "identity")
    assert drive(p, 1) == (1, 1, 1, 1, 1, "complete")
    assert p.pos[1:] == (2, 1, 2)
    assert versions(p.a) == versions(p.b) and len(versions(p.a, BOTH)) == 1
    reject(p, command(p, pos=old), "Stale")
    current = image(p.a, p.b)
    for path, data in prior.items():
        path.write_bytes(data)
    # Both copies and proofs agree. Only the independent generation
    # distinguishes this coordinated rollback from a lost response.
    reject(p, command(p), "Stale")
    for path, data in current.items():
        path.write_bytes(data)
    proof = next(p.b.glob("*-proof.ktb"))
    proof.write_bytes(prior[proof])
    reject(p, command(p), "mismatch")
    proof.write_bytes(current[proof])
    idle(p)
    p.run("rescan")
    reject(p, command(p, pos=old), "Stale")
    assert drive(p) == (1, 1, 1, 1, 1, "complete")
    idle(p)
    print("run: empty environment, no approval, no-op, scope, arguments, stale epoch and coordinated rollback")


def mixed(p):
    p.scope = BOTH
    p.run("approve")
    uid = "b"*32
    write(p.a, DRAFTS, [(1, 1, uid, TEXT.decode())]+[
        (i, 2, f"{i:032x}", str(i)) for i in range(2, 36)])
    write(p.b, DRAFTS, [(i, 2, f"{i+100:032x}", "𐐀"*32768) for i in range(1, 5)])
    assert drive(p, 1) == (1, 1, 1, 32, 3, "resume")
    assert p.pos[1:] == (2, 32, 3)
    local(p.a, "compact")
    local(p.b, "compact")
    assert drive(p) == (2, 2, 2, 7, 36, "complete")
    assert versions(p.a, BOTH) == versions(p.b, BOTH) and len(versions(p.b, BOTH)) == 39
    assert versions(p.b)[uid.encode()] == (A, TEXT, None)
    for db, project, text in ((p.a, 1, b"left"), (p.b, 2, b"right")):
        local(db, "drafts", project, "edit", uid, data=text)
    assert drive(p)[-1] == "complete"
    shared = versions(p.a, BOTH)
    assert shared == versions(p.b, BOTH) and len(shared) == 41
    assert shared[uid.encode()] == (A, None, None)
    assert {text for _, text, family in shared.values() if family == uid.encode()} == {b"left", b"right"}
    assert sum(key == B for key, _, _ in shared.values()) == 34
    idle(p)
    print("run: mixed byte and row pages, echo, restart, compaction, concurrent edits and tombstones")


def conflicts(p):
    rows = [(i, 1, f"{i:032x}", f"draft {i}") for i in range(1, 66)]
    write(p.a, DRAFTS, rows)
    _, _, uid, body = rows[-1]
    write(p.a, FAMILY, [(1, uid, "a"*32)])
    for project, text, family, error in (
        (2, "conflict", None, "contents"), (1, body, None, "another project"),
        (2, body, "b"*32, "family"),
    ):
        write(p.b, DRAFTS, [(1, project, uid, text)])
        write(p.b, FAMILY, [(1, uid, family)] if family else [])
        p.run("rescan")
        reject(p, command(p, 1), error)
    write(p.b, FAMILY, [])
    p.run("rescan")
    assert drive(p)[-1] == "complete"
    assert versions(p.a) == versions(p.b) and versions(p.b)[uid.encode()][2] == b"a"*32
    print("run: conflicts beyond the round budget, excluded owner collision and family enrichment")


def excess(p):
    for db, project, offset in ((p.a, 1, 0), (p.b, 2, 2049)):
        rows = [(i, project, f"{i+offset:032x}", str(i)) for i in range(1, 2050)]
        write(db, DRAFTS, rows)
    p.run("approve")
    reject(p, command(p, 1), "Too many")
    for db, project, offset in ((p.a, 1, 0), (p.b, 2, 65)):
        rows = [(i, project, f"{i+offset:032x}", "x"*131072) for i in range(1, 64)]
        write(db, DRAFTS, rows)
        # Stay below the fixture encoder limit and cross 16 MiB via real log writes.
        save(db, project, b"y"*131072)
    save(p.b, 2, b"z")
    p.run("rescan")
    reject(p, command(p, 1), "Too much")
    print("run: refuse combined row and byte overflow before the first partial round")


def limit(p):
    rows = [(i, 2, f"{i:032x}", str(i)) for i in range(1, 4097)]
    write(p.b, DRAFTS, rows)
    p.run("approve")
    assert drive(p) == (128, 127, 128, 4064, 4096, "resume")
    assert p.pos[1:] == (255, 4064, 4096)
    local(p.a, "compact")
    actual = decode((p.a / "project_drafts.ktb").read_bytes()).rows
    assert actual == tuple((i, 1, uid, body) for i, _, uid, body in rows)
    assert drive(p) == (1, 1, 0, 32, 0, "complete")
    idle(p)
    print("run: 128 productive rounds, 4096 drafts, durable resume and exact compacted rows")


def instrument():
    # A private test build pauses after its first synced frame. A pipe
    # on fd 2 gates continuation without a production hook or timing race.
    marker = "      publish_frame(run_start[i],run_length[i]);"
    gate = """
      if i==0 {
        write(1,head,0,put(head,0,"!"));
        if read(2,head,0,1)!=1 { fail("No test release"); }
      }"""
    task = WORK / "pause.kn"
    task.write_text(once(source(), marker, marker+gate))
    subprocess.run([os.environ["KERN"], "build", task, "--files", "--io",
                    "--include", os.environ["KERN_TREE"], "-o", WORK / "pause"], check=True)


def gated(p, crash):
    cmd = command(p)
    cmd[0] = WORK / "pause"
    rd, wr = os.pipe()
    with os.fdopen(rd, "rb") as read_end, os.fdopen(wr, "wb", buffering=0) as release, \
            subprocess.Popen(cmd, env={}, stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=read_end) as sync:
        try:
            sync.stdin.write(p.scope)
            sync.stdin.close()
            assert select.select([sync.stdout], [], [], 8)[0] and sync.stdout.read(1) == b"!"
            reject(p, command(p), "busy")
            if crash:
                sync.kill()
                assert sync.wait(timeout=5) and sync.stdout.read() == b""
                return
            with subprocess.Popen([STORE, p.a, "drafts", "1", "save"], stdin=subprocess.PIPE,
                                  stdout=subprocess.PIPE, stderr=subprocess.PIPE, env={}) as edit:
                try:
                    edit.stdin.write(b"concurrent")
                    edit.stdin.close()
                    try:
                        edit.wait(timeout=0.1)
                        raise AssertionError("writer bypassed the pair lock")
                    except subprocess.TimeoutExpired:
                        pass
                    release.write(b"1")
                    assert sync.wait(timeout=8) == 0
                    assert edit.wait(timeout=8) == 0, edit.stderr.read()
                finally:
                    if edit.poll() is None:
                        edit.kill()
            assert report(p, sync.stdout.read())[-1] == "complete"
        finally:
            if sync.poll() is None:
                sync.kill()


def interrupted(p):
    instrument()
    save(p.a, 1, TEXT)
    save(p.b, 2, b"independent")
    p.run("approve")
    before, left, right = p.snapshot()
    gated(p, True)
    assert image(p.a, p.b) == before and log(p.a) == left and log(p.b) != right
    committed = log(p.b)
    assert drive(p)[-1] == "complete" and log(p.b) == committed
    assert versions(p.a) == versions(p.b) and len(versions(p.a)) == 2
    save(p.a, 1, b"before lock")
    gated(p, False)
    assert len(versions(p.a)) == 4 and len(versions(p.b)) == 3
    assert drive(p)[-1] == "complete"
    assert versions(p.a) == versions(p.b) and len(versions(p.a)) == 4
    save(p.b, 2, b"reply lost")
    original = command(p)
    with subprocess.Popen(original, env={}, stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                          stderr=subprocess.PIPE) as sync:
        sync.stdout.close()
        sync.stdin.write(p.scope)
        sync.stdin.close()
        assert sync.wait(timeout=8)
    reject(p, original, "Stale")
    last = p.pos
    p.run("status")
    assert p.pos[0] == last[0] and p.pos[1] == last[1]+2
    assert versions(p.a) == versions(p.b) and len(versions(p.a)) == 5
    idle(p)
    print("run: killed after one append, retry, competing pair and writer, committed but lost reply")


if __name__ == "__main__":
    for test in (evidence, mixed, conflicts, excess, limit, interrupted):
        with tempfile.TemporaryDirectory(dir=WORK) as folder:
            test(Pair(Path(folder)))
