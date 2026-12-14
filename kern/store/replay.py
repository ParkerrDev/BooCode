#!/usr/bin/env python3
"""Differential test of store.kn's native KTL1 replay against Kern's
reference (forms/log.py).

Copies the imported synthetic store, writes random change logs over some of
its tables and over two extra tables with text, bytes and composite keys,
then compares `store DIR table NAME` with forms.log.apply. Also checks torn
tails, damage before committed data and that an empty log changes nothing.
Usage: replay.py STORE_BINARY KERN_TREE [SEEDS]
"""
import json
import os
import shutil
import struct
import subprocess
import sys
import tempfile
from pathlib import Path
from random import Random

HERE = Path(__file__).resolve().parent
STORE, KERN = sys.argv[1], sys.argv[2]
sys.path.insert(0, KERN)
from forms.log import MAGIC, Delete, Put, apply, read, record  # noqa: E402
from forms.storage import decode, encode  # noqa: E402
from forms.table import Table  # noqa: E402

KEYS = {"threads": 1, "messages": 1, "message_versions": 1, "attachments": 1,
        "context_versions": 1, "pairs": 2, "blobs": 1}
failures = []


def text(value):
    return json.dumps(value, ensure_ascii=False)


def render(table):
    lines = [" ".join(table.columns)]
    for row in table.rows:
        cells = []
        for value in row:
            if value is None:
                cells.append("~")
            elif type(value) is int:
                cells.append(str(value))
            elif type(value) is str:
                cells.append(text(value))
            elif type(value) is bytes:
                cells.append("0x" + value.hex())
            else:
                cells.append("f" + struct.pack(">d", value).hex())
        lines.append(" ".join(cells))
    return "\n".join(lines) + "\n"


def extra_tables():
    pairs = Table(("name", "n", "weight", "note"),
                  tuple((name, n, float(n) / 3, None if n % 2 else "x")
                        for name in ("", "a", "b", "é") for n in (-1, 0, 5)))
    blobs = Table(("key", "data"), ((b"", b"\0"), (b"\x01", b""), (b"\x01\x00", None)))
    return {"pairs": pairs, "blobs": blobs}


def value_like(rng, kind):
    if kind == "INTEGER":
        return rng.choice([0, 1, -7, 2**63 - 1, -(2**63), rng.randrange(-1000, 1000)])
    if kind == "TEXT":
        return rng.choice(["", "x", "needle", "Ünïcode \"q\" \\ \n\t\u0001", "😀"])
    if kind == "BYTES":
        return rng.choice([b"", b"\0\xff", bytes(range(10))])
    if kind == "REAL":
        return rng.choice([0.5, -0.0, float("inf"), 1e300])
    return None


def random_key(rng, table, count):
    if table.rows and rng.random() < 0.6:
        return rng.choice(table.rows)[:count]
    key = []
    for i in range(count):
        kind = table.types[i]
        if kind == "ANY":
            kind = "INTEGER"
        key.append(value_like(rng, kind) if kind != "INTEGER" else rng.randrange(-5, 5000))
    return tuple(key)


def random_changes(rng, tables, names):
    made = []
    for _ in range(rng.randrange(1, 6)):
        name = rng.choice(names)
        table, count = tables[name], KEYS[name]
        key = random_key(rng, table, count)
        if rng.random() < 0.25:
            made.append(Delete(name, key))
            continue
        row = list(key)
        for i in range(count, len(table.columns)):
            kind = table.types[i]
            row.append(None if kind == "ANY" or rng.random() < 0.2 else value_like(rng, kind))
        made.append(Put(name, count, tuple(row)))
    return tuple(made)


def run(store, *args):
    return subprocess.run([STORE, store, *args], capture_output=True, timeout=60)


def compare(name, store, tables, transactions, touched):
    final = apply(tables, transactions, {n: KEYS[n] for n in tables})
    for table in touched:
        r = run(store, "table", table, str(KEYS[table]))
        if r.returncode != 0:
            failures.append(f"{name} {table}: exit {r.returncode} {r.stderr.decode()}")
            return
        if r.stdout.decode() != render(final[table]):
            failures.append(f"{name} {table}: replay differs")
            return


def main():
    seeds = int(sys.argv[3]) if len(sys.argv) > 3 else 200
    with tempfile.TemporaryDirectory(dir=os.environ.get("STORE_TMP")) as work:
        store = os.path.join(work, "store")
        shutil.copytree(HERE / "reference" / "store", store)
        extra = extra_tables()
        for name, table in extra.items():
            Path(store, name + ".ktb").write_bytes(encode(table))
        tables = {name: decode(Path(store, name + ".ktb").read_bytes()) for name in KEYS}
        names = list(KEYS)
        log_path = Path(store, "log.ktl")
        for seed in range(seeds):
            rng = Random(seed)
            transactions = []
            for _ in range(rng.randrange(1, 5)):
                try:
                    candidate = random_changes(rng, tables, names)
                    apply(tables, transactions + [candidate], {n: KEYS[n] for n in tables})
                except ValueError:
                    continue
                transactions.append(candidate)
            data = MAGIC + b"".join(record(t) for t in transactions)
            tail = rng.choice([b"", b"", bytes(rng.randrange(1, 40)),
                               record(random_changes(rng, tables, names))[:-3]])
            log_path.write_bytes(data + tail)
            assert read(data + tail).transactions == tuple(transactions)
            touched = sorted({c.table for t in transactions for c in t}) or ["threads"]
            compare(f"seed {seed}", store, tables, transactions, touched)
            if len(failures) > 5:
                break
        damaged(store, tables, log_path)
        unchanged(store, log_path)
    for f in failures:
        print("FAIL", f)
    print(f"replay: {len(failures)} failures")
    return 1 if failures else 0


def damaged(store, tables, log_path):
    first = record((Put("threads", 1, tables["threads"].rows[0]),))
    second = record((Delete("threads", (1,)),))
    for at in (4, 4 + 5, 4 + 13, 4 + len(first) - 1):
        data = bytearray(MAGIC + first + second)
        data[at] ^= 0x10
        log_path.write_bytes(bytes(data))
        r = run(store, "table", "threads", "1")
        if r.returncode == 0 or b"damaged record before committed data" not in r.stderr:
            failures.append(f"damage at {at} was not refused")
    for bad in (b"KTB1", b"XX", b"KTL2" + first):
        log_path.write_bytes(bad)
        r = run(store, "threads")
        if r.returncode == 0 or b"not a KTL1 log" not in r.stderr:
            failures.append(f"bad magic {bad[:4]!r} was not refused")
    for bad_change in (Put("threads", 1, (1, 2)), Put("threads", 2, tables["threads"].rows[0]),
                       Put("threads", 1, (1, "text") + tables["threads"].rows[0][2:]),
                       Delete("pairs", (1,))):
        log_path.write_bytes(MAGIC + record((bad_change,)))
        table = bad_change.table
        r = run(store, "table", table, str(KEYS[table]))
        if r.returncode == 0 or b"ktl: change does not match" not in r.stderr:
            failures.append(f"mismatched change {bad_change!r} was not refused: {r.stderr!r}")


def unchanged(store, log_path):
    lines = (HERE / "reference" / "cases.txt").read_text().splitlines()
    for data in (b"", MAGIC, b"KT", MAGIC + bytes(30)):
        log_path.write_bytes(data)
        for line in lines:
            parts = line.split(" ")
            if parts[-1] == "!":
                continue
            name, command = parts[0], parts[1]
            args = [command]
            if command == "find":
                args.append(bytes.fromhex(parts[2]).decode("utf-8"))
            elif len(parts) > 2:
                args.append(parts[2])
            r = run(store, *args)
            if r.stdout != (HERE / "reference" / f"{name}.out").read_bytes():
                failures.append(f"log {data[:8]!r} changed case {name}")
                return


if __name__ == "__main__":
    sys.exit(main())
