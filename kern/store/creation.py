"""Create root and child threads against frozen Rust checkpoints."""
from contextlib import ExitStack
import fcntl
import os
from pathlib import Path
import tempfile

from compact import ORIGINAL, compact, fixture, verify_images
from layouts import order, panes
from recovery import process
from replay import MAGIC, STORE, apply, decode, encode, read, run
from writes import REF, image, tables


SETUP, *CHANGES = read((REF / "creations.ktl").read_bytes()).transactions
NAMES = {op.table for tx in [SETUP, *CHANGES] for op in tx}
KEYS = dict.fromkeys(NAMES, 1)
BASE = apply({name: decode(ORIGINAL[name]) for name in NAMES}, [SETUP], KEYS)


def prepare(work, name):
    store = fixture(work, name, MAGIC)
    for op in SETUP:
        (store / f"{op.table}.ktb").write_bytes(encode(BASE[op.table]))
    return store


def create(work, retire):
    store = prepare(work, f"create-{retire}")
    current = BASE
    count = 0
    calls = (REF / "creations.txt").read_text().splitlines()
    for line in calls:
        command, value, result = line.split("\t")
        before = image(store)
        p = run(store, *command.split())
        if result != "ok":
            assert (p.returncode, p.stdout, p.stderr) == (2, b"", (result + "\n").encode()), p
            assert image(store) == before
            continue
        assert (p.returncode, p.stdout, p.stderr) == (0, order((int(value),)), b""), p
        data = image(store)
        assert data.startswith(before)
        log = read(MAGIC + data[len(before):])
        assert len(log.transactions) == 1 and not log.torn
        expected = apply(current, [CHANGES[count]], KEYS)
        assert apply(current, log.transactions, KEYS) == expected, command
        tables(store, {op.table: expected[op.table] for op in CHANGES[count]})
        current = expected
        if retire:
            compact(store)
            verify_images(store, current)
        count += 1
    assert count == len(CHANGES)
    assert run(store, "threads").stdout == (REF / "created.out").read_bytes()
    ids = (61, 62, 63, 67)
    assert run(store, "save-layout", *map(str, ids)).returncode == 0
    for _ in range(2):
        assert run(store, "workspace").stdout == (REF / "created-grid.out").read_bytes()
        compact(store)
    verify_images(store, current | {"panes": panes(ids)})


def interrupt(work):
    store = prepare(work, "cut")
    command = ["thread", "1", "Brainshell", "11"]
    p = run(store, *command)
    assert p.stdout == order((61,)) and p.returncode == 0
    data = image(store)
    path = store / "log.ktl"
    # Cut inside the frame, the inherited folder and the revision snapshot.
    for size in (0, 3, 4, 10, 16, 48, 90, len(data) // 2, len(data) - 1):
        path.write_bytes(data[:size])
        tables(store, BASE)
        assert run(store, *command).stdout == order((61,))
        assert image(store) == data
    compact(store)
    verify_images(store, apply(BASE, read(data).transactions, KEYS))


def race(work):
    store = prepare(work, "race")
    with ExitStack() as stack:
        with (store / "lock").open("a+b") as gate:
            fcntl.flock(gate, fcntl.LOCK_EX)
            children = [stack.enter_context(process(STORE, store, "thread", "1", "Codex", "11"))
                        for _ in range(4)]
        results = [p.communicate(timeout=10) for p in children]
        assert all(p.returncode == 0 for p in children)
        assert sorted(results) == [(order((i,)), b"") for i in range(61, 65)]
    log = read(image(store))
    assert not log.torn and len(log.transactions) == 4
    final = apply(BASE, log.transactions, KEYS)
    for child in range(61, 65):
        rows = [row for row in final["handoff_revisions"].rows if row[1] == child]
        assert len(rows) == 32
    compact(store)
    verify_images(store, final)


if __name__ == "__main__":
    with tempfile.TemporaryDirectory(dir=os.environ["STORE_TMP"]) as directory:
        work = Path(directory)
        create(work, False)
        create(work, True)
        interrupt(work)
        race(work)
    print("creation: Rust roots, children, refusals, workspace, torn writes and concurrent ids passed")
