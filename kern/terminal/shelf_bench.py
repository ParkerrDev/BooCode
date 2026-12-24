"""Repeat the project edit comparison or summarize saved Slop tables."""
import argparse
from decimal import Decimal
from hashlib import sha256
import os
from pathlib import Path
import platform
from statistics import median
import subprocess
import sys
from tempfile import TemporaryDirectory

sys.path.insert(0, os.environ["KERN_TREE"])
from forms import source
from forms.table import Table, encode

HERE = Path(__file__).resolve().parent
PROGRAMS = ("terminal", "session", "store", "rewind")
SIZES = (40, 4096, 131072)
ORDER = ("snapshot", "journal")
NAMES = ("insert", "backspace", "written", "median", "p95", "next", "reopen")
FIELDS = ("run", "method", "size", "insert_ns", "backspace_ns", "written",
          "twice_median_ns", "p95_ns", "next_ns", "reopen_ns")
SCALE = (10**6, 10**6, 1, 2*10**6, 10**6, 10**6, 10**6)


def schedule():
    for run in range(1, 9):
        for method in ORDER if run in (1, 3, 6, 8) else ORDER[::-1]:
            yield run, method


def executable_rows(builds):
    for name, folder in builds.items():
        for program in PROGRAMS:
            digest = sha256((folder/program).read_bytes()).hexdigest()
            yield name, program, digest, platform.machine(), platform.release(), platform.python_version()


def report(run, method, short, cycle):
    for size, a, b in zip(SIZES, short.splitlines(), cycle.splitlines(), strict=True):
        left, right = a.split(), b.split()
        if left[:5] != [str(size), "insert", "and", "backspace", "ms"] or right[0] != str(size):
            raise ValueError("Unexpected project edit measurement")
        values = tuple(Decimal(x)*scale for x, scale in zip(left[5:]+right[1:], SCALE, strict=True))
        if any(not x.is_finite() or x <= 0 or x != int(x) for x in values):
            raise ValueError("Expected positive measurements with exact units")
        yield run, method, size, *map(int, values)


def trial(folder, script):
    with TemporaryDirectory(dir=os.environ.get("TMPDIR", "/var/tmp")) as work:
        (Path(work)/".build").symlink_to(folder.resolve(), target_is_directory=True)
        result = subprocess.run([sys.executable, "-B", HERE/script, work, "--measure"],
                                stdout=subprocess.PIPE, text=True, check=True, timeout=60)
        return result.stdout


def capture(builds):
    stamps = tuple(executable_rows(builds))
    samples = []
    for run, method in schedule():
        short = trial(builds[method], "shelf_recovery_test.py")
        cycle = trial(builds[method], "shelf_log_test.py")
        samples.extend(report(run, method, short, cycle))
    if stamps != tuple(executable_rows(builds)):
        raise ValueError("A terminal build changed during the comparison")
    return tables(stamps, samples)


def tables(stamps, samples):
    metadata = ("method", "program", "sha256", "architecture", "kernel", "python")
    binaries = encode(Table(metadata, tuple(stamps)))
    edits = encode(Table(FIELDS, tuple(samples)))
    return f"table executables {{\n{binaries}\n}}\n\ntable edits {{\n{edits}\n}}\n"


def summarize(path):
    assets, _ = source.read(path)
    records = assets["edits"].value
    stamps = assets["executables"].value.rows
    if [(row[0], row[1]) for row in stamps] != [(m, p) for m in ORDER for p in PROGRAMS]:
        raise ValueError("Incomplete program inventory")
    schedule_rows = [(r, m, n) for r, m in schedule() for n in SIZES]
    if records.columns != FIELDS or [row[:3] for row in records.rows] != schedule_rows:
        raise ValueError("Incomplete or misordered comparison")
    print("method size", *NAMES)
    for method in ORDER:
        for n in SIZES:
            group = [row[3:] for row in records.rows if row[1:3] == (method, n)]
            totals = []
            for column, unit in zip(zip(*group, strict=True), SCALE, strict=True):
                if not all(type(x) is int and x > 0 for x in column):
                    raise ValueError("Invalid measurement")
                totals.append(median(Decimal(x) for x in column)/unit)
            print(method, n, *totals)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    mode = parser.add_mutually_exclusive_group(required=True)
    mode.add_argument("--read", type=Path, help="report medians in milliseconds and bytes")
    mode.add_argument("--run", nargs=2, type=Path, metavar=("PREVIOUS_BIN_DIR", "NEW_BIN_DIR"))
    args = parser.parse_args()
    if args.read:
        summarize(args.read)
    else:
        print(capture(dict(zip(ORDER, args.run, strict=True))), end="")
