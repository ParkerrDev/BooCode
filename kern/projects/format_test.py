"""Existing workspace headers must be recognized before any file is created."""
import fcntl
import os
import subprocess
import sys
from pathlib import Path

from test import OPEN, PROJECTS, WORK, fixture, packet
sys.path.append(str(Path(__file__).resolve().parents[1] / "store"))
from schema_cases import OPTIONAL, VALUES, future_files, optional, renamed, spans, swapped, typed_tables, wrong_last
from forms.storage import encode
from forms.table import Table


def run(db, reason=b""):
    before = snapshot(db)
    result = subprocess.run([PROJECTS, db, "check-format"], input=b"", capture_output=True, timeout=5)
    assert not result.stdout and result.returncode == (2 if reason else 0), result
    if reason:
        assert reason in result.stderr and len(result.stderr.splitlines()) == 1, result
    else:
        assert not result.stderr
    assert snapshot(db) == before


def snapshot(db):
    return {p.name: (s.st_ino, s.st_size, s.st_mtime_ns, s.st_ctime_ns)
            for p in db.iterdir() for s in (p.lstat(),)}


def direct():
    db = fixture("direct-format")
    folder = WORK / "admission"
    folder.mkdir()
    body = packet("Fresh", [folder])
    commands = [(("create",), body), (OPEN, body+b"\1"), (("roots", "1"), b""),
                (("plan-open", *OPEN[1:]), body), (("save-open", *OPEN[1:]), body+b"\1")]
    for locked in (False, True):
        if locked:
            (db/"lock").touch()
        for name, header in (("reply_usage.ktb", b"KTB2"), ("log.ktl", b"KTL2")):
            path = db/name
            original = path.read_bytes() if path.exists() else None
            path.write_bytes(header)
            before = snapshot(db)
            for args, data in commands:
                response = subprocess.run([PROJECTS, db, *args], input=data, capture_output=True, timeout=5)
                assert response.returncode == 2 and not response.stdout, response
                assert response.stderr == b"This workspace uses a newer format. Update P3 Code before opening it.\n"
                assert snapshot(db) == before
            if original is None:
                path.unlink()
            else:
                path.write_bytes(original)
    print("format: 20 direct requests stopped without a preview, transaction or new lock")


def typed(root):
    # Exercise every declared kind with nonempty, mixed and untyped columns.
    for nulls in (0, 1, 2):
        for name, fields in typed_tables():
            row = tuple(VALUES[kind] for kind in fields.values())
            blank = (None,)*len(row)
            rows = ((row,), (row, blank), (blank,))[nulls]
            (root / f"{name}.ktb").write_bytes(encode(Table(tuple(fields), rows)))
        run(root)
    for name, fields in typed_tables():
        path = root / f"{name}.ktb"
        original = path.read_bytes()
        path.write_bytes(wrong_last(original, fields))
        run(root, b"Incompatible")
        path.write_bytes(original)
    print("format: 92 schemas with typed, mixed and untyped columns accepted, 92 changed final types refused")


def main():
    direct()
    typed(fixture("column-types"))
    db = fixture("format")
    log = db / "log.ktl"
    lock = db / "lock"
    assert not lock.exists()
    run(db)
    for path, changed in future_files(db):
        path.write_bytes(changed)
        run(db, b"Incompatible")
        path.unlink()
    tables = sorted(db.glob("*.ktb"))
    assert len(tables) == 87
    for path in tables:
        original = path.read_bytes()
        path.write_bytes(b"KTB2" + original[4:])
        run(db, b"newer format")
        path.write_bytes(original[:4] + bytes([original[4]+1]) + original[5:])
        run(db, b"Incompatible")
        path.write_bytes(renamed(original))
        run(db, b"Incompatible")
        path.write_bytes(original)
    for name, columns in OPTIONAL.items():
        width = len(columns.split())
        path = db / (name + ".ktb")
        assert not path.exists()
        path.write_bytes(b"KTB2" + bytes([width]))
        run(db, b"newer format")
        path.write_bytes(b"KTB1" + bytes([width+1]))
        run(db, b"Incompatible")
        path.write_bytes(b"KTB1" + bytes([width]))
        run(db, b"Incompatible")
        path.write_bytes(renamed(optional(name)))
        run(db, b"Incompatible")
        path.write_bytes(optional(name))
        run(db)
        path.unlink()
    for i, (name, raw) in enumerate(spans(), start=1):
        path = db / f"{name}.ktb"
        original = path.read_bytes() if path.exists() else None
        path.write_bytes(raw)
        run(db)
        for invalid in (renamed(raw), swapped(raw)):
            path.write_bytes(invalid)
            run(db, b"Incompatible")
        if original is None:
            path.unlink()
        else:
            path.write_bytes(original)
    print(f"format: 92 renamed columns, {i} encoded spans including page splits and reordered columns")
    for length in range(5):
        log.write_bytes(b"KTL1"[:length])
        run(db)
    for header in (b"KTL2", b"KTL9"):
        log.write_bytes(header)
        run(db, b"newer format")
    for header in (b"X", b"KTL?", b"KTL0", b"KTB1"):
        log.write_bytes(header)
        run(db, b"Incompatible" if header.startswith(b"KTL") else b"Unrecognized")
    log.write_bytes(b"KTL1")
    # A writer may replace the log before releasing the existing lock.
    with lock.open("xb") as writer:
        fcntl.flock(writer, fcntl.LOCK_EX)
        with subprocess.Popen([PROJECTS, db, "check-format"], stdout=subprocess.PIPE,
                              stderr=subprocess.PIPE) as task:
            try:
                task.wait(timeout=.1)
                raise AssertionError("workspace check ignored the current writer")
            except subprocess.TimeoutExpired:
                pass
            log.write_bytes(b"KTL2")
            fcntl.flock(writer, fcntl.LOCK_UN)
            out, err = task.communicate(timeout=5)
            assert not out and task.returncode == 2 and b"newer format" in err
    log.write_bytes(b"KTL1")
    run(db)
    log.unlink()
    os.mkfifo(log)
    run(db, b"regular workspace file")
    empty = WORK / "empty-format"
    empty.mkdir()
    run(empty, b"No thread table")
    print("format: 92 newer tables, 92 changed widths, log versions, writer lock and no side effects passed")


if __name__ == "__main__":
    main()
