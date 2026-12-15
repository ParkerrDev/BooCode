"""Compare two native exchanges against identical copies of a disposable pinned pair."""
from hashlib import sha256
from pathlib import Path
import shutil
from statistics import median
import subprocess
import sys
from tempfile import TemporaryDirectory
from time import monotonic_ns

from cases import SYNC, WORK, parse
from format_test import bound_pair


def contents(roots):
    return tuple({p.name: p.read_bytes() for p in db.iterdir()} for db in roots)


def measure(program, host, productive):
    with TemporaryDirectory(dir=WORK) as folder:
        private, a, b = roots = tuple(shutil.copytree(path, Path(folder)/path.name)
                                    for path in (host.root, host.p.a, host.p.b))
        args = [program, private, "exchange", a, b]
        before = contents(roots)
        start = monotonic_ns()
        result = subprocess.run(args, env={}, input=b"", capture_output=True, timeout=8, check=True)
        elapsed = monotonic_ns()-start
        assert not result.stderr
        row, = parse(result.stdout.decode()).rows
        assert row[-1] == "complete"
        # Each direction also acknowledges the draft received from its peer.
        assert row[3:6] == (3, 2, 2), row
        assert row[6:11] == ((2, 2, 1, 2, 2) if productive else (0, 0, 0, 0, 0)), row
        after = contents(roots)
        assert (before != after) == productive
        return elapsed, (result.stdout, after)


def workload(host, programs, productive):
    for i in range(36):
        trials = [None, None]
        for side in (i%2, 1-i%2):
            trials[side] = measure(programs[side], host, productive)
        assert trials[0][1] == trials[1][1], "exchange response or saved files changed"
        if i >= 4:
            yield i-3, trials[0][0], trials[1][0]


def main():
    if len(sys.argv) != 3:
        raise SystemExit("usage: measure_exchange.py ABSOLUTE_BUILD_DIR EARLIER_SYNC")
    programs = Path(sys.argv[2]).resolve(), SYNC
    assert WORK.is_absolute() and all(p.is_file() for p in programs)
    print("table executables {\nbuild sha256")
    for i, program in enumerate(programs):
        print(i, '"' + sha256(program.read_bytes()).hexdigest() + '"')
    print("}")
    with TemporaryDirectory(dir=WORK) as folder:
        host = bound_pair(Path(folder))
        for name, productive in (("exchange", True), ("caught_up", False)):
            if not productive:
                assert host.exchange()[-1] == "complete"
            rows = list(workload(host, programs, productive))
            print(f"table {name} {{\nsample before_ns after_ns")
            for row in rows:
                print(*row)
            print("}")
            for i in (1, 2):
                times = sorted(row[i] for row in rows)
                print(name, i-1, "median", median(times), "p95", times[30], file=sys.stderr)


if __name__ == "__main__":
    main()
