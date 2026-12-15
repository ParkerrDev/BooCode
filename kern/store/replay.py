#!/usr/bin/env python3
"""Differential test of store.kn's native KTL1 replay against Kern's
reference (forms/log.py).

Copies the imported synthetic store, writes random change logs over some of
its tables and over two extra tables with text, bytes and composite keys,
then compares `store DIR table NAME` with forms.log.apply. Also checks torn
tails, damage before committed data, that an empty log changes nothing,
that the store's own answers see logged changes, and the native writer
(`store DIR append`): torn tails cut, damage and bad payloads refused, and
concurrent writers serialized by the lock.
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
from compare import case_args

HERE = Path(__file__).resolve().parent
STORE, KERN = sys.argv[1], sys.argv[2]
sys.path.insert(0, KERN)
from forms.log import MAGIC, Delete, Put, apply, read, record  # noqa: E402
from forms.storage import decode, encode  # noqa: E402
from forms.table import Table  # noqa: E402

KEYS = {"threads": 1, "messages": 1, "message_versions": 1, "attachments": 1,
        "context_versions": 1, "pairs": 2, "blobs": 1}
EXTRA = ("pairs", "blobs")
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


def run(store, *args, data=None):
    return subprocess.run([STORE, store, *args], input=data, capture_output=True, timeout=60)


def compare(name, store, tables, transactions, touched):
    final = apply(tables, transactions, {n: KEYS[n] for n in tables})
    for table in touched:
        r = run(store, "table", table, str(KEYS[table]), *EXTRA)
        if r.returncode != 0:
            failures.append(f"{name} {table}: exit {r.returncode} {r.stderr.decode()}")
            return
        if r.stdout.decode() != render(final[table]):
            failures.append(f"{name} {table}: replay differs")
            return


def main():
    seeds = int(sys.argv[3]) if len(sys.argv) > 3 else 300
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
        writer(store, tables, log_path)
        log_path.unlink()
        for command in (("threads",), ("table", "threads", "1"), ("append",), ("append", "pairs")):
            result = subprocess.run([STORE, store, *command], input=payload((Delete("threads", (1,)),)),
                                    capture_output=True, timeout=5)
            assert result.returncode == 2 and b"Incompatible workspace" in result.stderr
            assert not result.stdout and not log_path.exists()
        for name in ("threads", "pairs", "missing", "../blobs", "x"*65):
            result = subprocess.run([STORE, store, "append", *EXTRA, name],
                                    input=payload((Delete("threads", (1,)),)), capture_output=True, timeout=5)
            assert result.returncode == 2 and not result.stdout and not log_path.exists()
        assert run(store, "table", "pairs", "2", *EXTRA).stdout.decode() == render(extra["pairs"])
        for name in EXTRA:
            path = Path(store, name + ".ktb")
            assert path.read_bytes() == encode(extra[name])
            path.unlink()
        unchanged(store, log_path)
        answers(store, tables, log_path)
        readers_wait(store)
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
        r = run(store, "table", "threads", "1", *EXTRA)
        if r.returncode == 0 or b"damaged record before committed data" not in r.stderr:
            failures.append(f"damage at {at} was not refused")
    for bad in (b"KTB1", b"XX", b"KTL2" + first):
        log_path.write_bytes(bad)
        r = run(store, "threads")
        reason = b"newer format" if bad.startswith(b"KTL2") else b"Unrecognized workspace header"
        if r.returncode != 2 or r.stdout or reason not in r.stderr:
            failures.append(f"bad magic {bad[:4]!r} was not refused")
    for bad_change in (Put("threads", 1, (1, 2)), Put("threads", 2, tables["threads"].rows[0]),
                       Put("threads", 1, (1, "text") + tables["threads"].rows[0][2:]),
                       Delete("pairs", (1,))):
        log_path.write_bytes(MAGIC + record((bad_change,)))
        table = bad_change.table
        r = run(store, "table", table, str(KEYS[table]), *EXTRA)
        reason = b"ktl: change does not match" if table in EXTRA else b"Incompatible workspace format"
        if r.returncode != 2 or r.stdout or reason not in r.stderr:
            failures.append(f"mismatched change {bad_change!r} was not refused: {r.stderr!r}")


def unchanged(store, log_path):
    lines = (HERE / "reference" / "cases.txt").read_text().splitlines()
    for data in (b"", MAGIC, b"KT", MAGIC + bytes(30)):
        log_path.write_bytes(data)
        for line in lines:
            name, args, refused = case_args(line)
            if refused:
                continue
            r = run(store, *args)
            if r.returncode or r.stderr or r.stdout != (HERE / "reference" / f"{name}.out").read_bytes():
                failures.append(f"log {data[:8]!r} changed case {name}")
                return


def answers(store, tables, log_path):
    thread = tables["threads"].rows[0]
    message = next(r for r in tables["messages"].rows if r[1] == 13)
    log_path.write_bytes(MAGIC + record((
        Put("threads", 1, thread[:3] + ("zzlogged title",) + thread[4:]),
        Put("messages", 1, message[:3] + ("zzlogged body",) + message[4:]))))
    threads = run(store, "threads").stdout.decode()
    found = run(store, "find", "ZZLOGGED").stdout.decode().split()
    history = run(store, "messages", "13").stdout.decode()
    if '"zzlogged title"' not in threads or str(thread[0]) not in found[1:]:
        failures.append("threads and find do not see a logged title")
    if '"zzlogged body"' not in history:
        failures.append("messages do not see a logged body")


def readers_wait(store):
    import fcntl
    import time
    path = Path(store, "lock")
    with path.open("a+b") as held:
        for mode in (0o600, 0o400):
            path.chmod(mode)
            fcntl.flock(held, fcntl.LOCK_EX)
            try:
                reader = subprocess.Popen([STORE, store, "threads"], stdout=subprocess.PIPE,
                                          stderr=subprocess.PIPE)
                time.sleep(0.3)
                waiting = reader.poll() is None
            finally:
                fcntl.flock(held, fcntl.LOCK_UN)
                path.chmod(0o600)
            out, _ = reader.communicate(timeout=60)
            if not waiting or reader.returncode != 0 or not out:
                failures.append(f"reader did not wait for exclusive lock with mode {mode:o}")
    path.unlink()
    path.mkdir()
    try:
        r = run(store, "threads")
        if r.returncode == 0 or r.stdout or b"lock" not in r.stderr:
            failures.append("reader ignored an invalid lock path")
    finally:
        path.rmdir()
    Path(store).chmod(0o555)
    try:
        r = run(store, "threads")
        if r.returncode != 0 or not r.stdout:
            failures.append("reader could not open an immutable snapshot without a lock")
    finally:
        Path(store).chmod(0o755)


def payload(transaction):
    return record(transaction)[12:]


def writer(store, tables, log_path):
    rng = Random(99)
    log_path.unlink()
    done = []
    for i in range(40):
        transaction = random_changes(rng, tables, list(KEYS))
        try:
            apply(tables, done + [transaction], {n: KEYS[n] for n in tables})
        except ValueError:
            continue
        if i % 5 == 3:
            with open(log_path, "ab") as f:
                f.write(rng.choice([bytes(7), record(transaction)[:-2], b"\0" * 30]))
        r = run(store, "append", *EXTRA, data=payload(transaction))
        if r.returncode != 0:
            failures.append(f"append {i}: {r.stderr.decode()}")
            return
        done.append(transaction)
    result = read(log_path.read_bytes())
    if (result.transactions, result.torn) != (tuple(done), False):
        failures.append("appended log differs from the transactions")
    compare("appended", store, tables, done, sorted(KEYS))
    before = log_path.read_bytes()
    for bad in (b"", b"\x01\x09", payload((Put("threads", 1, (1,)),))[:-1]):
        r = run(store, "append", *EXTRA, data=bad)
        if r.returncode == 0 or b"invalid transaction" not in r.stderr:
            failures.append(f"bad payload {bad!r} was accepted")
    damaged_log = bytearray(before)
    damaged_log[10] ^= 1
    log_path.write_bytes(bytes(damaged_log))
    r = run(store, "append", *EXTRA, data=payload((Delete("threads", (1,)),)))
    if r.returncode == 0 or log_path.read_bytes() != bytes(damaged_log):
        failures.append("append after damage was not refused")
    log_path.unlink()
    one = payload((Put("message_versions", 1, (999999, 1)),))
    procs = [subprocess.Popen([STORE, store, "append", *EXTRA], stdin=subprocess.PIPE,
                              stdout=subprocess.DEVNULL, stderr=subprocess.PIPE) for _ in range(8)]
    for p in procs:
        p.stdin.write(one)
        p.stdin.close()
    codes = [p.wait(timeout=60) for p in procs]
    result = read(log_path.read_bytes())
    if codes != [0] * 8 or len(result.transactions) != 8 or result.torn:
        failures.append(f"concurrent appends: {codes} {len(result.transactions)} {result.torn}")


if __name__ == "__main__":
    sys.exit(main())
