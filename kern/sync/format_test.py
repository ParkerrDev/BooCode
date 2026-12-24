"""Verify admission before touching either store, checkpoints or caller evidence."""
from contextlib import contextmanager
import fcntl
import os
from pathlib import Path
import subprocess
import sys
import tempfile

from cases import SYNC, WORK, ID, A, Table, decode, encode, page, seed
from host_test import Host
from pair_test import Pair, SCOPE, TEXT, save, versions, local
from run_test import command
sys.path.append(str(Path(__file__).resolve().parents[1] / "store"))
from schema_cases import OPTIONAL, future_files, optional, renamed, retyped, typed_tables, wrong_last

NEWER = b"This workspace uses a newer format. Update P3 Code before syncing drafts.\n"
LAYOUT = b"Incompatible workspace format. Check your P3 Code version before syncing drafts.\n"


def tree(*roots):
    def state(p):
        s = p.lstat()
        data = p.read_bytes() if p.is_file() else None
        return s.st_ino, s.st_mode, s.st_size, s.st_mtime_ns, s.st_ctime_ns, data
    return {p: state(p) for root in roots for p in (root, *root.iterdir())}


@contextmanager
def replaced(path, data):
    old = path.read_bytes() if path.exists() else None
    path.write_bytes(data)
    try:
        yield
    finally:
        if old is None:
            path.unlink()
        else:
            path.write_bytes(old)


def refuse(roots, args, data=b"", reason=NEWER, status=78):
    before = tree(*roots)
    result = subprocess.run(args, input=data, capture_output=True, env={}, timeout=6)
    assert result.returncode == status and not result.stdout, result
    assert result.stderr == reason, result
    assert tree(*roots) == before, args


def bound_pair(root):
    p = Pair(root)
    p.run("approve")
    h = Host(p)
    h.pin()
    save(p.a, 1, TEXT)
    save(p.b, 2, b"second store")
    return h


def resume(h):
    p = h.p
    assert h.exchange()[-1] == "complete"
    assert len(versions(p.a)) == 2 and versions(p.a) == versions(p.b)
    for db in (p.a, p.b):
        local(db, "compact")
    prior = tree(p.a, p.b, h.root)
    assert h.exchange()[0] == 0
    assert tree(p.a, p.b, h.root) == prior


def single(root):
    db = root / "leaf"
    seed(db)
    raw = page(SCOPE, 0, [(1, A, ID, TEXT, None)])
    for args, data in ((["projects"], b""), (["shared"], SCOPE), (["export", "0"], SCOPE),
                       (["import", "0"], SCOPE+raw), (["reconcile", "0", "0"], SCOPE+raw)):
        for name in ("projects.ktb", "project_drafts.ktb", "draft_families.ktb", "log.ktl"):
            with replaced(db / name, b"KTL2" if name.endswith("ktl") else b"KTB2"):
                refuse([db], [SYNC, db, *args], data)
        for table in ("projects", "project_drafts", "draft_families"):
            path = db / (table + ".ktb")
            with replaced(path, retyped(path.read_bytes(), value=1)):
                refuse([db], [SYNC, db, *args], data, LAYOUT)
    assert not (db/"lock").exists()
    lock = db / "lock"
    with lock.open("xb") as writer:
        fcntl.flock(writer, fcntl.LOCK_EX)
        with subprocess.Popen([SYNC, db, "import", "0"], env={}, stdin=subprocess.PIPE,
                              stdout=subprocess.PIPE, stderr=subprocess.PIPE) as task:
            task.stdin.write(SCOPE+raw)
            task.stdin.close()
            try:
                task.wait(timeout=.15)
                raise AssertionError("read through active writer")
            except subprocess.TimeoutExpired:
                pass
            with replaced(db / "log.ktl", b"KTL2"):
                before = tree(db)
                fcntl.flock(writer, fcntl.LOCK_UN)
                assert task.wait(timeout=5) == 78
                assert not task.stdout.read() and task.stderr.read() == NEWER
                assert tree(db) == before
    print("formats: 35 lockless refusals, no lock creation, writer replaced log before import")


def workspaces(h):
    p = h.p
    roots = p.a, p.b, h.root
    exchange = h.command(h.args())
    for db in (p.a, p.b):
        for target, changed in future_files(db):
            with replaced(target, changed):
                refuse(roots, exchange, reason=LAYOUT)
                refuse(roots, [SYNC, db, "export", "0"], SCOPE, LAYOUT)
        paths = [f for f in db.glob("*.ktb") if not f.name.startswith("draft-peer-")]
        assert len(paths) == 87
        for f in paths:
            raw = f.read_bytes()
            with replaced(f, b"KTB9"+raw[4:]):
                refuse(roots, exchange)
            with replaced(f, raw[:4]+bytes([raw[4]+1])+raw[5:]):
                refuse(roots, exchange, reason=LAYOUT)
            with replaced(f, renamed(raw)):
                refuse(roots, exchange, reason=LAYOUT)
        for name, columns in OPTIONAL.items():
            width = len(columns.split())
            with replaced(db/(name+".ktb"), renamed(optional(name))):
                refuse(roots, exchange, reason=LAYOUT)
            with replaced(db/(name+".ktb"), b"KTB2"):
                refuse(roots, exchange)
            with replaced(db/(name+".ktb"), b"KTB1"+bytes([width+1])):
                refuse(roots, exchange, reason=LAYOUT)
        for name, fields in typed_tables():
            path = db / f"{name}.ktb"
            raw = path.read_bytes() if path.exists() else optional(name)
            with replaced(path, wrong_last(raw, fields)):
                refuse(roots, exchange, reason=LAYOUT)
        with replaced(db / "log.ktl", b"KTL3"):
            refuse(roots, exchange)
        with replaced(db / "reply_usage.ktb", b"KTB7"):
            for args in (["projects"], ["export", "0"], ["import", "0"], ["reconcile", "0", "0"]):
                refuse(roots, [SYNC, db, *args], b"" if len(args)==1 else SCOPE)
        bad = db / "provider_args.ktb"
        os.mkfifo(bad, 0o600)
        refuse(roots, exchange, reason=b"Expected a regular workspace file.\n", status=2)
        bad.unlink()
    print("formats: 92 future versions, 92 changed widths, 92 renamed columns, 92 changed types, eleven additions or log changes, KTL and FIFO on each side")


def evidence(h):
    p = h.p
    roots = p.a, p.b, h.root
    exchange = h.command(h.args())
    reset = [SYNC, p.a, *p.args("rescan")]
    for f in (h.record, *p.a.glob("draft-peer-*.ktb"), *p.b.glob("draft-peer-*.ktb")):
        raw = f.read_bytes()
        table = decode(raw)
        changed = Table(("changed", *table.columns[1:]), table.rows)
        other = h.command(["pinned"]) if f == h.record else reset
        body = b"" if f == h.record else SCOPE
        for replacement, reason in ((b"KTB3"+raw[4:], NEWER), (raw[:4]+b"\x30"+raw[5:], LAYOUT)):
            with replaced(f, replacement):
                refuse(roots, exchange, reason=reason)
                refuse(roots, other, body, reason)
        for replacement in (encode(changed), retyped(raw, value=0.25)):
            with replaced(f, replacement):
                refuse(roots, other, body, LAYOUT)
                refuse(roots, exchange, reason=LAYOUT)
    print("formats: pin, checkpoints and proofs refused on version, width, name and type changes")


def commands(h):
    p = h.p
    other = Host(p, "other")
    roots = p.a, p.b, h.root, other.root
    frame = p.run("offer", "ab")
    with replaced(p.b/"messages.ktb", b"KTB2"):
        for verb in ("status", "rescan", "approve", "offer", "apply"):
            args = p.args(verb, "ab" if verb in ("offer", "apply") else None)
            refuse(roots, [SYNC, p.a, *map(str, args)], SCOPE+(frame if verb=="apply" else b""))
        refuse(roots, command(p), SCOPE)
        refuse(roots, other.command(other.pin_args()), SCOPE)
    for path in (p.a/"projects.ktb", p.b/"project_drafts.ktb", p.a/"draft_families.ktb"):
        table = decode(path.read_bytes())
        bad = encode(Table((*table.columns[:-1], "unknown"), table.rows))
        with replaced(path, bad):
            refuse(roots, h.command(h.args()), reason=LAYOUT)
    with (p.b/"lock").open("rb") as writer:
        fcntl.flock(writer, fcntl.LOCK_EX)
        refuse(roots, h.command(h.args()), reason=b"Workspace busy. Retry draft sync.\n", status=2)
    print("formats: all pair commands and pin, three renamed columns and retryable lock contention")


if __name__ == "__main__":
    with tempfile.TemporaryDirectory(dir=WORK) as folder:
        root = Path(folder)
        single(root)
        host = bound_pair(root)
        commands(host)
        evidence(host)
        workspaces(host)
        resume(host)
        print("formats: after restoring compatible headers both drafts converged once across compaction")
