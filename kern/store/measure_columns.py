"""Compare identical locked reads with width checks, scalar tokens and page scans."""
from hashlib import sha256
from itertools import permutations
import os
from pathlib import Path
import shutil
from statistics import median
import subprocess
import sys
from tempfile import TemporaryDirectory
from time import monotonic_ns

from format_test import HERE, image
from forms.storage import decode, encode
from forms.table import Table

REFERENCE = HERE / "reference/store"
ORDERS = tuple(permutations(range(3)))


def scalar(root):
    # Force the existing single-token fallback on every value. The
    # generated benchmark program is never a product build input.
    source = (HERE / "store.kn").read_text()
    marker = "while left>0 && pos_<format_end && format_page[pos_]<128 {"
    assert source.count(marker) == 1
    task = root / "scalar.kn"
    task.write_text(source.replace(marker, "while left>0 && pos_<format_end && format_page[pos_]<0 {"))
    target = root / "scalar"
    subprocess.run([os.environ["SLOP"], "build", task, "--io", "--files", "--include",
                    os.environ["SLOP_TREE"], "-o", target], check=True, timeout=30)
    return target


def workloads(root):
    db = shutil.copytree(REFERENCE, root / "original")
    (db / "lock").touch(mode=0o600)
    yield "original", db
    large = shutil.copytree(db, root / "large")
    table = large / "messages.ktb"
    messages = decode(table.read_bytes())
    payload = tuple((i, 2, "assistant", chr(65+i)*1500000, None) for i in range(1, 5))
    table.write_bytes(encode(Table(messages.columns, payload)))
    assert decode(table.read_bytes()).rows == payload
    yield "four_bodies", large
    dense = shutil.copytree(db, root / "dense")
    table = dense / "analysis_cache.ktb"
    rows = tuple((i+1, str(i), "{}") for i in range(65536))
    table.write_bytes(encode(Table(decode(table.read_bytes()).columns, rows)))
    assert decode(table.read_bytes()).rows == rows
    yield "many_keys", dense


def samples(programs, db):
    before = image(db)
    for i in range(42):
        elapsed = [0]*3
        for side in ORDERS[i % len(ORDERS)]:
            args = [programs[side], db, "layout"]
            start = monotonic_ns()
            p = subprocess.run(args, env={}, input=b"", capture_output=True, timeout=5, check=True)
            elapsed[side] = monotonic_ns() - start
            assert p.stdout == b"id\n2\n11\n" and not p.stderr
            assert before == image(db)
        if i >= 6:
            yield i-5, *elapsed


def main():
    if len(sys.argv) != 4:
        raise SystemExit("usage: measure_columns.py TEMP_DIR EARLIER_STORE CURRENT_STORE")
    with TemporaryDirectory(dir=sys.argv[1]) as path:
        root = Path(path)
        programs = Path(sys.argv[2]).resolve(), scalar(root), Path(sys.argv[3]).resolve()
        print("table executables {\nbuild sha256 bytes")
        for i, program in enumerate(programs):
            data = program.read_bytes()
            print(i, '"' + sha256(data).hexdigest() + '"', len(data))
        print("}")
        for name, db in workloads(root):
            rows = list(samples(programs, db))
            print(f"table {name} {{\nsample earlier_ns scalar_ns current_ns")
            for row in rows:
                print(*row)
            print("}")
            for i in (1, 2, 3):
                ns = sorted(row[i] for row in rows)
                print(name, i-1, "median", median(ns), "p95", ns[34], file=sys.stderr)


if __name__ == "__main__":
    main()
