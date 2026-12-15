"""Pair each store operation with the same call on an identical imported workspace."""
from hashlib import sha256
import os
from pathlib import Path
import shutil
from statistics import median
import subprocess
import sys
from tempfile import TemporaryDirectory
from time import monotonic_ns

REF = Path(__file__).resolve().parent / "reference"


def contents(db):
    return {path.name: path.read_bytes() for path in db.iterdir()}


def history():
    # One shared KTL1 image for both sides. Opening a pane layout must
    # validate committed changes even to tables the command never reads.
    sys.path.insert(0, os.environ["SLOP_TREE"])
    from forms.log import MAGIC, Put, record
    frames = []
    for i in range(160):
        rows = [Put("analysis_cache", 1, (i*100+j+1, f"lookup-{i}-{j}", "a"*200)) for j in range(100)]
        frames.append(record(rows))
    return MAGIC + b"".join(frames)


def measure(program, root, args, expected, log):
    with TemporaryDirectory(dir=root) as path:
        db = shutil.copytree(REF / "store", Path(path) / "workspace")
        (db / "lock").touch(mode=0o600)
        if log:
            (db / "log.ktl").write_bytes(log)
        before = contents(db)
        start = monotonic_ns()
        result = subprocess.run([program, db, *args], input=b"", env={}, capture_output=True,
                                timeout=5, check=True)
        elapsed = monotonic_ns() - start
        assert result.stdout == expected and not result.stderr, result
        after = contents(db)
        if args[0] == "save-layout":
            assert after.pop("log.ktl").startswith(b"KTL1")
            opened = subprocess.run([program, db, "workspace"], env={}, input=b"",
                                    capture_output=True, timeout=5, check=True)
            assert opened.stdout == (REF / "workspace-grid.out").read_bytes() and not opened.stderr
        assert before == after
        return elapsed, contents(db)


def workload(programs, root, args, expected, log):
    for i in range(36):
        trials = {}
        for side in (i % 2, 1 - i % 2):
            trials[side] = measure(programs[side], root, args, expected, log)
        assert trials[0][1] == trials[1][1], "saved files changed"
        if i >= 4:
            yield i - 3, trials[0][0], trials[1][0]


def main():
    if len(sys.argv) != 4:
        raise SystemExit("usage: measure_format.py TEMP_DIR EARLIER_STORE CURRENT_STORE")
    root, *programs = map(Path, sys.argv[1:])
    assert root.is_dir() and all(p.is_file() for p in programs)
    print("table executables {\nbuild sha256 bytes")
    for index, program in enumerate(programs):
        data = program.read_bytes()
        print(index, '"' + sha256(data).hexdigest() + '"', len(data))
    print("}")
    log = history()
    print("table history {\nbytes sha256")
    print(len(log), '"' + sha256(log).hexdigest() + '"')
    print("}")
    for name, args, expected in (
        ("layout", ("layout",), b"id\n2\n11\n"),
        ("logged_layout", ("layout",), b"id\n2\n11\n"),
        ("workspace", ("workspace",), (REF / "workspace.out").read_bytes()),
        ("save_layout", ("save-layout", "13", "21", "5", "2"), b""),
    ):
        rows = list(workload(programs, root, args, expected, log if name == "logged_layout" else None))
        print(f"table {name} {{\nsample before_ns after_ns")
        for row in rows:
            print(*row)
        print("}")
        for i in (1, 2):
            times = sorted(row[i] for row in rows)
            print(name, i - 1, "median", median(times), "p95", times[30], file=sys.stderr)


if __name__ == "__main__":
    main()
