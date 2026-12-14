"""Compare each locked revision with changes frozen from a Rust checkpoint."""
from contextlib import ExitStack
import fcntl
import os
from pathlib import Path
import shutil
import subprocess
import tempfile

from replay import MAGIC, STORE, apply, decode, read, record, run
from writes import REF, image, tables


def race(store, args, body, stale):
    # Release four independent processes together. Only the first one
    # through the lock can still match this version.
    with ExitStack() as stack:
        procs = []
        with (store / "lock").open("a+b") as gate:
            fcntl.flock(gate, fcntl.LOCK_EX)
            for _ in range(4):
                p = stack.enter_context(subprocess.Popen(
                    [STORE, store, *args], stdin=subprocess.PIPE,
                    stdout=subprocess.PIPE, stderr=subprocess.PIPE))
                p.stdin.write(body)
                p.stdin.close()
                procs.append(p)
        results = [(p.wait(timeout=15), p.stdout.read(), p.stderr.read()) for p in procs]
    assert sorted(results) == [(0, b"", b"")] + [(2, b"", stale)] * 3, (args, results)


def invoke(store, args, body, result):
    p = run(store, *args, data=body)
    expected = (0, b"", b"") if result == "ok" else (2, b"", (result + "\n").encode())
    assert (p.returncode, p.stdout, p.stderr) == expected, (args, p, expected)


def verify(store):
    log = read((REF / "revisions.ktl").read_bytes())
    assert not log.torn
    setup, *commits = log.transactions
    names = {change.table for tx in log.transactions for change in tx}
    base = {n: decode((store / f"{n}.ktb").read_bytes()) for n in names}
    keys = dict.fromkeys(names, 1)
    expected = apply(base, [setup], keys)
    path = store / "log.ktl"
    path.write_bytes(MAGIC + record(setup))
    tables(store, expected)
    calls = [line.split("\t") for line in (REF / "revisions.txt").read_text().splitlines()]
    stale = next((err + "\n").encode() for _, _, err in calls if "another client" in err)
    raced = set()
    count = 0
    for command, data, result in calls:
        args, body = command.split(), bytes.fromhex(data)
        before = image(store)
        if result != "ok":
            invoke(store, args, body, result)
            assert image(store) == before, command
            # Even an otherwise repairable torn tail must survive a rejection.
            path.write_bytes(before + record(setup)[:15])
            torn = image(store)
            invoke(store, args, body, result)
            assert image(store) == torn, command
            path.write_bytes(before)
            continue
        if len(args) == 3 and args[0] not in raced:
            race(store, args, body, stale)
            raced.add(args[0])
        else:
            invoke(store, args, body, result)
        after = image(store)
        actual = read(after)
        assert after.startswith(before) and not actual.torn and len(actual.transactions) == count + 2
        expected = apply(expected, [commits[count]], keys)
        assert apply(base, actual.transactions, keys) == expected, command
        # Read all changed tables through a fresh native process after every commit.
        tables(store, {op.table: expected[op.table] for op in commits[count]})
        count += 1
    assert count == len(commits) and raced == {"undo", "redo", "edit"}
    tables(store, expected)
    for path in REF.glob("revised-*.out"):
        thread = path.stem.removeprefix("revised-")
        p = run(store, "messages", thread)
        assert p.returncode == 0 and p.stdout == path.read_bytes(), thread
    print(f"revisions: {count} commits, {len(calls)-count} refusals, {len(raced)} stale writer races passed")


if __name__ == "__main__":
    with tempfile.TemporaryDirectory(dir=os.environ["STORE_TMP"]) as work:
        verify(shutil.copytree(REF / "store", Path(work) / "store"))
