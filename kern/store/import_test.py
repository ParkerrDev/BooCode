"""Run the actual SQLite importer on disposable stores and inspect the Slop files."""
from contextlib import closing, contextmanager
from pathlib import Path
import os
import signal
import sqlite3
import stat
import subprocess
import sys
from tempfile import TemporaryDirectory
from time import sleep

sys.path.insert(0, os.environ["KERN_TREE"])
from forms.storage import decode


BINARY = Path(sys.argv[1]).resolve()
BASE = "CREATE TABLE a(id INTEGER PRIMARY KEY, t TEXT); INSERT INTO a VALUES (1,'before');"


def invoke(db, out, code=0, error=b""):
    p = subprocess.run([BINARY, db, out], cwd=db.parent, capture_output=True, timeout=20)
    assert p.returncode == code and not p.stdout, p
    if error:
        assert error in p.stderr, p
        if code == 78:
            assert len(p.stderr.splitlines()) == 1
    else:
        assert not p.stderr, p


def contents(folder):
    return {p.name: (p.stat().st_ino, p.read_bytes()) for p in folder.iterdir() if p.is_file()}


def assert_private(directory):
    assert stat.S_IMODE(directory.stat().st_mode) == 0o700
    for image in directory.iterdir():
        assert image.is_file() and stat.S_IMODE(image.stat().st_mode) == 0o600


def errors(root, current):
    db = root / "source.db"
    out = root / "new"
    for statement, code, message in (
        (f"PRAGMA user_version={current+1}", 78, b"compatible version"),
        ("PRAGMA user_version=-1", 78, b"compatible version"),
        ("CREATE TABLE z(value); INSERT INTO z VALUES ('x'),(1)", 1, b"mixes storage classes"),
        ("CREATE TABLE z(i, j AS (i+1))", 1, b"generated column"),
        ("CREATE TABLE z(value TEXT); INSERT INTO z VALUES (char(0))", 1, b"text with NUL"),
    ):
        with closing(sqlite3.connect(db)) as c:
            c.executescript(BASE + statement)
        before = contents(root)
        invoke(db, out, code, message)
        assert contents(root) == before and list(root.iterdir()) == [db]
        db.unlink()
    with closing(sqlite3.connect(db)) as c:
        c.executescript("BEGIN;"+"".join(f"CREATE TABLE tab{i}(x);" for i in range(4097))+"COMMIT;")
    before = contents(root)
    invoke(db, out, 1, b"too many tables")
    assert contents(root) == before and list(root.iterdir()) == [db]
    print("import: future and negative versions, three late failures and 4097 tables left no output")


def existing(root):
    db = root / "input.db"
    with closing(sqlite3.connect(db)) as c:
        c.executescript(BASE + "CREATE TABLE sqlitex(i); INSERT INTO sqlitex VALUES(7);")
    original = contents(root)
    invoke(db, "relative")
    out = root / "relative"
    assert_private(out)
    assert decode((out / "sqlitex.ktb").read_bytes()).rows == ((1, 7),)
    placed = contents(out)
    for _ in range(2):
        invoke(db, out, 1, b"new directory")
        assert contents(out) == placed and contents(root) == original
    alias = root / "link"
    alias.symlink_to(root / "missing")
    invoke(db, alias, 1, b"new directory")
    assert alias.is_symlink() and not alias.exists()
    print("import: relative destination, sqlite prefix, private modes, repeated calls and dangling link")


@contextmanager
def paused(db, out):
    # Wait for the first actual table, then stop this child while it writes
    # the large second image. Never infer a live process from a file alone.
    with subprocess.Popen([BINARY, db, out], stdout=subprocess.PIPE, stderr=subprocess.PIPE) as p:
        try:
            for _ in range(4000):
                assert p.poll() is None, "import ended before staging could be observed"
                first = next(out.parent.glob(".p3-import-*/a.ktb"), None)
                if first and first.stat().st_size:
                    break
                sleep(0.002)
            else:
                raise AssertionError("no staged import")
            p.send_signal(signal.SIGSTOP)
            for _ in range(1000):
                pid, status = os.waitpid(p.pid, os.WUNTRACED | os.WNOHANG)
                if pid:
                    assert os.WIFSTOPPED(status)
                    break
                sleep(0.002)
            else:
                raise AssertionError("could not pause import")
            assert not out.exists() and not (first.parent / "z.ktb").exists()
            assert_private(first.parent)
            yield p, first.parent
        finally:
            if p.poll() is None:
                p.kill()
                p.wait(timeout=5)


def resume(child, success=True):
    child.send_signal(signal.SIGCONT)
    out, err = child.communicate(timeout=20)
    assert not out and child.returncode == (0 if success else 1), (child.returncode, err)
    if success:
        assert not err
    else:
        assert b"without replacing OUT" in err


def competing(root, current):
    db = root / "source.db"
    out = root / "new"
    with closing(sqlite3.connect(db)) as c:
        c.executescript("PRAGMA journal_mode=WAL;" + BASE + f"PRAGMA user_version={current};"
                        "CREATE TABLE b(big BLOB); INSERT INTO b VALUES(zeroblob(4194304));"
                        "CREATE TABLE z(seq INTEGER); INSERT INTO z VALUES(1);")
        with paused(db, out) as (p, stage):
            c.executescript("BEGIN IMMEDIATE; UPDATE a SET t='after'; UPDATE z SET seq=2;"
                            f"PRAGMA user_version={current+1}; COMMIT;")
            resume(p)
        assert not stage.exists()
        assert_private(out)
        assert decode((out / "a.ktb").read_bytes()).rows == ((1, "before"),)
        assert decode((out / "z.ktb").read_bytes()).rows == ((1, 1),)
        assert c.execute("SELECT seq FROM z").fetchone() == (2,)
        wal = root / "source.db-wal"
        saved = db.read_bytes(), wal.read_bytes()
        invoke(db, root / "future", 78, b"compatible version")
        assert not (root / "future").exists()
        assert (db.read_bytes(), wal.read_bytes()) == saved
        c.execute(f"PRAGMA user_version={current}")
    before = contents(root)
    raced = root / "raced"
    with paused(db, raced) as (p, stage):
        raced.mkdir()
        inode = raced.stat().st_ino
        resume(p, False)
    assert not stage.exists() and not list(raced.iterdir()) and inode == raced.stat().st_ino
    interrupted = root / "interrupted"
    with paused(db, interrupted) as (p, stage):
        p.kill()
        assert p.wait(timeout=5) == -signal.SIGKILL
    assert not interrupted.exists()
    remaining = contents(stage)
    assert_private(stage)
    invoke(db, interrupted)
    assert decode((interrupted / "a.ktb").read_bytes()).rows == ((1, "after"),)
    assert decode((interrupted / "z.ktb").read_bytes()).rows == ((1, 2),)
    assert contents(stage) == remaining
    # SQLite can open a WAL database for reading by creating an empty
    # log and a shared-memory index. Neither file belongs to the importer.
    after = contents(root)
    assert set(after) - set(before) <= {"source.db-wal", "source.db-shm"}
    assert all(after[name] == record for name, record in before.items())
    if wal.name not in before and wal.exists():
        assert wal.stat().st_size == 0
    print("import: consistent WAL snapshot, directory collision, killed import and independent retry")


if __name__ == "__main__":
    source = Path(sys.argv[2]).resolve()
    with closing(sqlite3.connect(source.as_uri()+"?mode=ro", uri=True)) as db:
        version, = db.execute("PRAGMA user_version").fetchone()
    assert version > 0
    with TemporaryDirectory() as folder:
        errors(Path(folder), version)
    with TemporaryDirectory() as folder:
        existing(Path(folder))
    with TemporaryDirectory() as folder:
        competing(Path(folder), version)
