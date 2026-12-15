"""Existing workspace headers must be recognized before any file is created."""
import fcntl
import os
import subprocess

from test import PROJECTS, WORK, fixture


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


def main():
    db = fixture("format")
    log = db / "log.ktl"
    lock = db / "lock"
    assert not lock.exists()
    run(db)
    tables = sorted(db.glob("*.ktb"))
    assert len(tables) == 87
    for path in tables:
        original = path.read_bytes()
        path.write_bytes(b"KTB2" + original[4:])
        run(db, b"newer format")
        path.write_bytes(original[:4] + bytes([original[4]+1]) + original[5:])
        run(db, b"Incompatible")
        path.write_bytes(original)
    for name, width in (("send_tickets", 13), ("provider_profiles", 8),
                        ("provider_choices", 2), ("provider_args", 2)):
        path = db / (name + ".ktb")
        assert not path.exists()
        path.write_bytes(b"KTB2" + bytes([width]))
        run(db, b"newer format")
        path.write_bytes(b"KTB1" + bytes([width+1]))
        run(db, b"Incompatible")
        # This check inspects headers only. Row decoding belongs to the reader.
        path.write_bytes(b"KTB1" + bytes([width]))
        run(db)
        path.unlink()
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
    print("format: 91 newer tables, 91 changed widths, log versions, writer lock and no side effects passed")


if __name__ == "__main__":
    main()
