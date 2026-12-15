"""Exercise the bound watcher at native table capacities, offline."""
from contextlib import closing
from hashlib import sha256
from pathlib import Path
import sqlite3
import subprocess
import sys
import tempfile

from handoff import (MAGIC, PAIRED, ROOT, accepted, decode, fixture, image, interrupt,
                     launch_store, parse, read, refused, release, resolve, run, success,
                     target, watch, window)
from forms.log import Delete, Put, record

NAMES = ("messages", "reply_turns", "turn_issues", "send_tickets")


def key(kind, number):
    return sha256(f"{kind}:{number}".encode()).hexdigest()[:32]


def history(start, size, workspace, route):
    for i in range(1, size + 1):
        prompt = start + (i - 1) * 2
        text = f"message {i}"
        turn = key("turn", i)
        yield (
            (prompt, 61, "user", text, None),
            (prompt + 1, 61, "assistant", "saved", None),
            (i, turn, 61, prompt, prompt + 1, 8, 0),
            (i, turn, 0),
            (i, key("ticket", i), workspace, 0, 1, 61, i, route, "", "c" * 64, prompt, text, turn),
        )


def insert(db, name, rows):
    placeholders = ",".join("?" for _ in rows[0])
    db.executemany(f"INSERT INTO sample_{name} VALUES ({placeholders})", rows)


def images(store, importer, source, size, replay):
    # Use the real importer to exercise the full native cell limit.
    # The smaller Python table reader only reads the original fixtures.
    work = store.parent
    path = work / "rows.db"
    log = bytearray(MAGIC)
    with closing(sqlite3.connect(path)) as db:
        for name in NAMES:
            table = decode((store / f"{name}.ktb").read_bytes())
            first, *rest = table.columns
            cols = ", ".join([f'"{first}" INTEGER PRIMARY KEY', *(f'"{c}"' for c in rest)])
            db.execute(f"CREATE TABLE sample_{name} ({cols})")
            if table.rows:
                insert(db, name, table.rows)
        for start in range(0, size, 128):
            batch = [next(source) for _ in range(min(128, size - start))]
            ops = []
            for j, name in enumerate(NAMES):
                rows = ([msg for pair in batch for msg in pair[:2]] if j == 0
                        else [pair[j + 1] for pair in batch])
                if start < size - replay:
                    insert(db, name, rows)
                else:
                    ops.extend(Put(name, 1, row) for row in rows)
            if ops:
                log.extend(record(ops))
        db.commit()
    output = work / "images"
    success(subprocess.run([importer, path, output], capture_output=True, timeout=90))
    for name in NAMES:
        (output / f"sample_{name}.ktb").replace(store / f"{name}.ktb")
    (store / "log.ktl").write_bytes(log)


def prepare(work, importer, size, replay=0):
    assert size >= 16 and 0 <= replay <= size and (not replay or (size - replay) % 128 == 0)
    store, (workspace, route, _) = fixture(work, "ledger")
    start = decode((store / "messages.ktb").read_bytes()).rows[-1][0] + 1
    source = history(start, size, workspace, route.decode())
    images(store, importer, source, size, replay)
    assert success(run(store, "check-links")) == b"ok\n"
    address = target(store, rust=False)
    assert address[:2] == (workspace, route) and address[2]
    context = "".join(f"user: message {i}\nassistant: saved\n" for i in range(size - 15, size + 1))
    expected = f"Conversation history for context:\n{context}\nCurrent request:\n".encode() + PAIRED
    peer = work / "peer"
    peer.write_text(f"""#!/usr/bin/python3 -I
import sys
if sys.stdin.buffer.read(131073) != {expected!r}:
    raise SystemExit(1)
print('{{"type":"result","subtype":"success","result":"final"}}')
""")
    peer.chmod(0o700)
    return store, address, peer, next(history(start, 1, workspace, route.decode()))[-1]


def edited(store, row):
    # Exercise real prompt revision history and old-key replay in all
    # three tables. A discarded temporary message must stay absent.
    prompt = row[10]
    success(run(store, "edit", str(prompt), data=b"updated first message"))
    success(run(store, "undo", str(prompt)))
    success(run(store, "redo", str(prompt)))
    work = Put("reply_turns", 1, (1, row[-1], 61, prompt, prompt + 1, 9, 0))
    transient = Put("messages", 1, (prompt + 900000, 61, "assistant", "temporary", None))
    with (store / "log.ktl").open("ab") as log:
        log.write(record([work, transient]))
        log.write(record([Put("send_tickets", 1, row), Delete("messages", (transient.row[0],))]))
    assert success(run(store, "check-links")) == b"ok\n"
    return target(store, rust=False)


def overflow(work, importer, store, launch):
    # Even a single copy of these linked tables exceeds the real cell
    # budget. Keep the extra messages on a different thread.
    path = work / "extra.db"
    with closing(sqlite3.connect(path)) as db:
        db.execute("ATTACH DATABASE ? AS source", (str(work / "rows.db"),))
        db.executescript("""
            CREATE TABLE large(id INTEGER PRIMARY KEY, thread, role, body, source);
            INSERT INTO large SELECT * FROM source.sample_messages;
            INSERT INTO large SELECT id+600000,2,'assistant','other',NULL FROM source.sample_messages;
        """)
    output = work / "extra"
    success(subprocess.run([importer, path, output], capture_output=True, timeout=90))
    table = store / "messages.ktb"
    backup = work / "original.ktb"
    original = image(store)
    table.replace(backup)
    try:
        (output / "large.ktb").replace(table)
        refused(launch_store(store, launch), b"exceed reader capacity")
        assert image(store) == original
    finally:
        backup.replace(table)


def capacity(work, importer):
    store, _, peer, row = prepare(work, importer, 160000)
    address = edited(store, row)
    with window(store, address) as w:
        launch, query = release(w)
        interrupt(w)
    overflow(work, importer, store, launch)
    before = image(store)
    result = watch(store, launch, peer)
    announce, answer = success(result).split(b"\n", 1)
    _, thread, turn, mode = announce.split()
    reply, = parse(answer.decode()).rows
    assert (thread, mode) == (b"61", b"0") and reply[:2] == (61, turn.decode()) and reply[3] == "idle"
    saved = image(store)
    assert saved.startswith(before)
    first, second = read(MAGIC + saved[len(before):]).transactions
    assert sum(op.table == "send_tickets" for op in first) == 1
    assert [op.row for op in second if op.table == "messages"] == [
        (reply[2], 61, "assistant", "final", None)]
    proof = resolve(store, query)
    assert proof[64:96] == turn
    with window(store, address) as w:
        w.call("settle", "reconciled", proof)
    refused(launch_store(store, launch), b"already decided")
    assert image(store) == saved and success(run(store, "check-links")) == b"ok\n"
    print("ledger: capacity refusal, 160000 prior tickets after edit, undo and redo, accepted once, exact reply and settlement")
    address = target(store, turn=turn.decode(), rust=False)
    with window(store, address) as w:
        launch, query = release(w)
        interrupt(w)
    # Simulate process death immediately after a second acceptance.
    pending = success(launch_store(store, launch))[:32]
    proof = resolve(store, query)
    assert proof[64:96] == pending and turn != pending
    assert accepted(run(store, "recover", "61", pending)) == (61, pending.decode(), None, "stopped")
    assert resolve(store, query) == proof
    refused(launch_store(store, launch), b"already decided")
    assert success(run(store, "check-links")) == b"ok\n"
    print("ledger: interrupted follow-up explicitly stopped, no invented reply or automatic retry")


if __name__ == "__main__":
    with tempfile.TemporaryDirectory(dir=ROOT) as directory:
        capacity(Path(directory), Path(sys.argv[3]).resolve())
