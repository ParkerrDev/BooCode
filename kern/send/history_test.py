"""Exercise the bound watcher at native table capacities, offline."""
from contextlib import closing
from hashlib import sha256
from pathlib import Path
import runpy
import sqlite3
import subprocess
import sys
import tempfile
import time

from handoff import (MAGIC, PAIRED, ROOT, accepted, decode, fixture, image, interrupt,
                     launch_store, parse, read, refused, release, resolve, run, success,
                     target, watch, window)
from activity_test import unpack
from forms.log import Delete, Put, record

NAMES = ("messages", "reply_turns", "turn_issues", "send_tickets")


def key(kind, number):
    return sha256(f"{kind}:{number}".encode()).hexdigest()[:32]


def history(start, size, workspace, route, tools=0):
    for i in range(1, size + 1):
        prompt = start + (i - 1) * 2
        text = f"message {i}"
        turn = key("turn", i)
        yield (
            (prompt, 61, "user", text, None),
            (prompt + 1, 61, "assistant", "saved", None),
            (i, turn, 61, prompt, prompt + 1, 8, tools),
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


def prepare(work, importer, size, replay=0, *, tools=0):
    assert size >= 16 and 0 <= replay <= size and (not replay or (size - replay) % 128 == 0)
    store, (workspace, route, _) = fixture(work, "ledger")
    start = decode((store / "messages.ktb").read_bytes()).rows[-1][0] + 1
    source = history(start, size, workspace, route.decode(), tools)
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


def measurements(work, store, importer, peer, size):
    # Preserve the original fixture, including its attachment bytes.
    path = work / "metrics.db"
    queries = {
        "reply_context": "reply, rowid % 999, rowid % 2",
        "reply_usage": f"rowid, reply, 'sample', 'claude', {int(time.time())}, 11, 0, NULL, 3, NULL, 0",
        "activity": ("rowid, thread, 'local:' || turn || ':0', 'tool_call', 'completed', "
                     "'Read', '2026-12-15T00:00:00.000Z'"),
        "tool_details": "rowid, 'reference.md', 12, 1",
        "attachments": "rowid + 1000, prompt, 'sample', 'proof.dat', 'application/octet-stream', 4, x'00A9FF0A'",
    }
    with closing(sqlite3.connect(path)) as db:
        db.execute("ATTACH DATABASE ? AS history", (str(work / "rows.db"),))
        for name, fields in queries.items():
            table = decode((store / f"{name}.ktb").read_bytes())
            first, *rest = table.columns
            cols = ", ".join([f'"{first}" INTEGER PRIMARY KEY', *(f'"{c}"' for c in rest)])
            db.execute(f"CREATE TABLE sample_{name} ({cols})")
            if table.rows:
                insert(db, name, table.rows)
            db.execute(f"INSERT INTO sample_{name} SELECT {fields} FROM history.sample_reply_turns")
        db.executescript("""
            INSERT INTO sample_activity
                SELECT rowid + (SELECT count(*) FROM history.sample_reply_turns), thread,
                       'local:' || turn || ':1', 'tool_call', 'completed', 'Read', '2026-12-15T00:00:01.000Z'
                FROM history.sample_reply_turns;
            INSERT INTO sample_tool_details
                SELECT rowid + (SELECT count(*) FROM history.sample_reply_turns), 'notes.md', NULL, 2
                FROM history.sample_reply_turns;
        """)
        db.commit()
    output = work / "metrics"
    success(subprocess.run([importer, path, output], capture_output=True, timeout=90))
    for name in queries:
        (output / f"sample_{name}.ktb").replace(store / f"{name}.ktb")
    measured_peer(peer, size)


def measured_peer(peer, size, followup=False):
    count = 15 if followup else 16
    context = "".join(f"user: message {i}\nassistant: saved\n" for i in range(size - count + 1, size + 1))
    if followup:
        context += f"user: {PAIRED.decode()}\nassistant: final\n"
    expected = f"Conversation history for context:\n{context}\nCurrent request:\n".encode() + PAIRED
    peer.write_text(f"""#!/usr/bin/python3 -I
import sys
if sys.stdin.buffer.read(131073) != {expected!r}:
    raise SystemExit(1)
""" + """
print('{"type":"stream_event","event":{"type":"message_start","message":{"usage":{"input_tokens":23}}}}')
print('{"type":"assistant","message":{"content":[{"type":"tool_use","id":"x","name":"Read","input":{"file_path":"a.rs"}}]}}')
print('{"type":"result","subtype":"success","result":"final","modelUsage":{"a":{"inputTokens":1,"outputTokens":2,"costUSD":0},"π":{"inputTokens":0,"outputTokens":0}}}')
""")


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


def measured_sends(work, importer, size):
    store, _, peer, row = prepare(work, importer, size, tools=2)
    measurements(work, store, importer, peer, size)
    assert success(run(store, "check-links")) == b"ok\n"
    # Replaying an older binary replacement must not change the request.
    attachment_file = store / "attachments.ktb"
    original = sha256(attachment_file.read_bytes()).digest()
    attachment = Put("attachments", 1, (1001, row[10], "sample", "proof.dat",
                                        "application/octet-stream", 4, b"\x01\xfe\x00\x88"))
    with (store / "log.ktl").open("ab") as stream:
        stream.write(record([Delete("attachments", (1001,)), attachment]))
    latest = row[10] + 2 * size
    for index in range(2):
        address = target(store, rust=False)
        with window(store, address) as w:
            launch, query = release(w)
            interrupt(w)
        before = image(store)
        announcement, answer = success(watch(store, launch, peer)).split(b"\n", 1)
        turn = announcement.split()[2]
        reply, = parse(answer.decode()).rows
        message = latest + index * 2 + 1
        assert reply == (61, turn.decode(), message, "idle"), reply
        saved = image(store)
        assert saved.startswith(before)
        start, finish = read(MAGIC + saved[len(before):]).transactions
        assert [op.row[10:] for op in start if op.table == "send_tickets"] == [
            (message - 1, PAIRED.decode(), turn.decode())]

        def rows(name):
            return [op.row for op in finish if op.table == name]

        assert rows("messages") == [(message, 61, "assistant", "final", None)]
        assert rows("reply_context") == [(message, 23, 0)]
        usage = rows("reply_usage")
        assert [(*r[:4], *r[5:]) for r in usage] == [
            (size + index * 2 + 1, message, "a", "claude", 1, 0, 0, 2, 0, 0),
            (size + index * 2 + 2, message, "π", "claude", 0, 0, 0, 0, 0, None)]
        assert usage[0][4] == usage[1][4] > 0
        event = size * 2 + index + 1
        activity, = rows("activity")
        assert activity[:6] == (event, 61, f"local:{turn.decode()}:0", "tool_call", "interrupted", "Read")
        assert rows("tool_details") == [(event, "a.rs", None, 1)]
        assert rows("turn_issues") == [(size + index + 1, turn.decode(), 1)]
        proof = resolve(store, query)
        assert proof[64:96] == turn
        with window(store, address) as w:
            w.call("settle", "reconciled", proof)
        refused(launch_store(store, launch), b"already decided")
        assert success(run(store, "check-links")) == b"ok\n"
        assert accepted(run(store, "first-request", "61", str(message), "0"))[:5] == (61, message, 0, 23, 0)
        args = (61, message, 0, size + index + 1)
        work_row, = rows("reply_turns")
        calls = success(run(store, "reply-tools", *map(str, args)))
        assert unpack(calls, args) == [turn.decode(), work_row[5], 1, 1, [[1, "Interrupted", None, "Read", "a.rs"]]]
        assert image(store) == saved
        if index == 0:
            measured_peer(peer, size, True)
    measured_views(work, store, size, latest + 3)
    assert sha256(attachment_file.read_bytes()).digest() == original
    assert image(store) == saved
    print(f"receipts: {size} previous turns, two exact reports, proofs, tool lookups and terminal reopen")


def measured_views(work, store, size, last):
    # Use the same terminal packet driver and screen parser as the PTY
    # comparisons. Build out of tree so the watcher stays untouched.
    source = Path(__file__).resolve().parents[1] / "terminal"
    term = runpy.run_path(str(source / "compare.py"))
    binary = work / "reader" / "terminal"
    subprocess.run([sys.executable, "-B", source / "build.py", binary], check=True, timeout=60)
    with term["client"](binary, store, 61) as send:
        def screen(keys=b""):
            return "\n".join(text for _, text in send(keys, w=125, h=32).values())

        start = screen()
        assert "proof.dat (4 bytes)" in start and "First request · 23 tokens" in start
        panel = screen(term["B"] + b"t")
        assert f"Reply {last}   {size+2} of {size+2}" in panel and "Issues 1" in panel
        assert "Interrupted   Read   a.rs" in panel
        assert f"Reply {last-2}" in screen(term["LEFT"])
        earlier = screen(term["LEFT"])
        assert f"Reply {last-4}" in earlier and "Issues 0" in earlier and "Showing 2 of 2" in earlier
        assert "reference.md" in earlier and "notes.md" in earlier
        assert "Issues 1" in screen(term["RIGHT"])
        screen(b"\x1b")
        assert screen(None) == start
        assert "Saved tools" in screen(term["B"] + b"t")
        assert screen(b"\x03") == start

    report = success(subprocess.run([binary.with_name("statistics"), store, "statistics", "quarter",
                                     str(int(time.time())), "UTC"], capture_output=True, timeout=30))
    totals = f"total 1 {size+2} 0 2 {size*11+2} 0 0 {size*3+4} 0 {size*14+6} 0 ~"
    assert report.splitlines()[:2] == [b"usage 1 90 1 3 2", totals.encode()]


if __name__ == "__main__":
    with tempfile.TemporaryDirectory(dir=ROOT) as directory:
        capacity(Path(directory), Path(sys.argv[3]).resolve())
    with tempfile.TemporaryDirectory(dir=ROOT) as directory:
        measured_sends(Path(directory), Path(sys.argv[3]).resolve(), 160000)
