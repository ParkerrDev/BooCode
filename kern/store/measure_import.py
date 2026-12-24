"""Pair two one-time importers against the same disposable Rust store."""
from contextlib import closing
from hashlib import sha256
import os
from pathlib import Path
import sqlite3
import subprocess
import sys
from tempfile import TemporaryDirectory
from time import monotonic_ns

REFERENCE = Path(__file__).resolve().parent / "reference/store"


def tables(root):
    return {p.name: p.read_bytes() for p in root.iterdir()}


def opening(binaries, root, snapshot, project, action):
    args = ["project", "added", project] if action == "project" else ["status"]
    print(f"table {action}_store {{\nsample before_ns after_ns")
    for trial in range(36):
        elapsed = [0, 0]
        replies = []
        for side in (trial % 2, 1 - trial % 2):
            with TemporaryDirectory(dir=root) as parent:
                db = Path(parent) / "state.db"
                db.write_bytes(snapshot)
                env = {"OMARCHYCODE_HOME": parent}
                cmd = [binaries[side], *args]
                start = monotonic_ns()
                run = subprocess.run(cmd, capture_output=True, cwd=project, env=env,
                                     check=True, timeout=15)
                elapsed[side] = monotonic_ns() - start
                assert run.stdout and not run.stderr
                with closing(sqlite3.connect(db)) as con:
                    if action == "project":
                        assert con.execute("SELECT name FROM projects WHERE id=?",
                                           (int(run.stdout),)).fetchone() == ("added",)
                    elif action == "recover":
                        assert con.execute("SELECT count(*) FROM threads WHERE status='running'").fetchone() == (0,)
                    else:
                        assert db.read_bytes() == snapshot
                    replies.append((run.stdout, db.read_bytes()))
        assert replies[0] == replies[1], (action, trial)
        if trial >= 4:
            print(trial - 3, *elapsed)
    print("}")
    return replies[0][1]


def run(before, after, fixture, *cli):
    expected = tables(REFERENCE)
    assert len(expected) == 87
    print("table executables {\nbuild sha256 bytes")
    for i, path in enumerate((before, after, *cli)):
        data = path.read_bytes()
        print(i, '"' + sha256(data).hexdigest() + '"', len(data))
    print("}")
    with TemporaryDirectory() as temp:
        root = Path(temp)
        home, project = root / "home", root / "project"
        home.mkdir()
        project.mkdir()
        subprocess.run([fixture, root / "data", root / "answers"], timeout=30,
                       check=True, cwd=project, env={"HOME": str(home), "PATH": os.defpath},
                       capture_output=True)
        original = root / "data/initial.db"
        snapshot = original.read_bytes()
        if cli:
            with closing(sqlite3.connect(original)) as db:
                assert db.execute("SELECT count(*) FROM threads WHERE status='running'").fetchone() == (15,)
            idle = opening(cli, root, snapshot, project, "recover")
            for action in ("status", "project"):
                opening(cli, root, idle, project, action)
        print("table import_store {\nsample before_ns after_ns")
        for trial in range(36):
            elapsed = [0, 0]
            for side in (trial % 2, 1 - trial % 2):
                with TemporaryDirectory(dir=root) as parent:
                    out = Path(parent) / "imported"
                    args = [(before, after)[side], original, out]
                    start = monotonic_ns()
                    result = subprocess.run(args, capture_output=True, timeout=15, env={}, check=True)
                    elapsed[side] = monotonic_ns() - start
                    assert not result.stderr and not result.stdout
                    assert tables(out) == expected and original.read_bytes() == snapshot
                    if side == 1:
                        assert out.stat().st_mode & 0o077 == 0
                        assert all(p.stat().st_mode & 0o077 == 0 for p in out.iterdir())
            if trial >= 4:
                print(trial - 3, *elapsed)
        print("}")


if __name__ == "__main__":
    if len(sys.argv) not in (4, 6) or not __debug__:
        raise SystemExit("usage: measure_import.py PRIOR CURRENT STORE_REFERENCE [OLD_CLI NEW_CLI]")
    run(*(Path(arg).resolve() for arg in sys.argv[1:]))
