"""Check native table replacement on disposable copies of the Rust store."""
import os
from pathlib import Path
import shutil
import tempfile

from freeze_revisions import snapshot
from replay import MAGIC, apply, decode, encode, read, record, run
from revisions import invoke
from writes import REF, image, tables


LOG = (REF / "revisions.ktl").read_bytes()
COMMITS = read(LOG).transactions
NAMES = {op.table for tx in COMMITS for op in tx}
KEYS = dict.fromkeys(NAMES, 1)
ORIGINAL = snapshot(REF / "store")
BASE = {name: decode(ORIGINAL[name]) for name in NAMES}


def fixture(work, name, log=LOG):
    store = shutil.copytree(REF / "store", work / name)
    if log is not None:
        (store / "log.ktl").write_bytes(log)
    return store


def compact(store):
    p = run(store, "compact")
    assert (p.returncode, p.stdout, p.stderr) == (0, b"", b""), p


def verify_images(store, expected):
    assert image(store) == MAGIC
    actual = snapshot(store)
    wanted = ORIGINAL | {n: encode(t) for n, t in expected.items()}
    assert actual == wanted, [n for n in actual.keys() | wanted.keys() if actual.get(n) != wanted.get(n)]


def revisions(work):
    # Replay the same calls as the Rust example, discarding the entire
    # committed log via compact after every success, starting with setup.
    setup, *changes = COMMITS
    store = fixture(work, "history", MAGIC + record(setup))
    expected = apply(BASE, [setup], KEYS)
    compact(store)
    verify_images(store, expected)
    calls = (REF / "revisions.txt").read_text().splitlines()
    count = 0
    for line in calls:
        command, body, result = line.split("\t")
        invoke(store, command.split(), bytes.fromhex(body), result)
        if result == "ok":
            expected = apply(expected, [changes[count]], KEYS)
            count += 1
            compact(store)
        verify_images(store, expected)
    assert count == len(changes)
    tables(store, expected)
    for path in REF.glob("revised-*.out"):
        p = run(store, "messages", path.stem.removeprefix("revised-"))
        assert p.returncode == 0 and p.stdout == path.read_bytes(), path
    print(f"compact: {len(COMMITS)} checkpoints, {len(calls)} Rust calls, {len(ORIGINAL)} tables each passed")


def repeat(work):
    store = fixture(work, "repeat", None)
    compact(store)
    assert not (store / "log.ktl").exists()
    for tail in (b"", b"K", b"KT", b"KTL", MAGIC):
        (store / "log.ktl").write_bytes(tail)
        compact(store)
        verify_images(store, BASE)
    # Interrupted appends with a partial header or partial payload.
    expected = apply(BASE, COMMITS, KEYS)
    for size in (1, 11, 12, 13, len(record(COMMITS[0])) - 1):
        (store / "log.ktl").write_bytes(LOG + record(COMMITS[0])[:size])
        compact(store)
        verify_images(store, expected)
    inodes = {p: p.stat().st_ino for p in store.iterdir()}
    compact(store)
    assert inodes == {p: p.stat().st_ino for p in store.iterdir()}
    verify_images(store, expected)


if __name__ == "__main__":
    with tempfile.TemporaryDirectory(dir=os.environ["STORE_TMP"]) as folder:
        revisions(Path(folder))
        repeat(Path(folder))
