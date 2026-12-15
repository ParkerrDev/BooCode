"""Check attachment contents independently of history length, with synthetic data only."""
from contextlib import closing
from hashlib import sha256
from pathlib import Path
import filecmp
import runpy
import sqlite3
import subprocess
import sys
import tempfile
import zlib

from history_test import (MAGIC, ROOT, Delete, Put, accepted, decode, image, insert, interrupt,
                          launch_store, parse, prepare, read, record, refused, release, resolve,
                          run, success, target, watch, window)
from forms.storage import encode
from forms.table import Table


def populate(work, importer, size, count=11):
    store, address, peer, row = prepare(work, importer, 32)
    source = work / "payloads.db"
    names = "id INTEGER PRIMARY KEY, message, source, name, mime, bytes, content"
    with closing(sqlite3.connect(source)) as db:
        db.execute("CREATE TABLE sample_attachments (" + names + ")")
        old = decode((store / "attachments.ktb").read_bytes())
        if old.rows:
            insert(db, "attachments", old.rows)
        for index in range(count):
            key = 1001 + index
            msg = row[10] + 62 - index * 2
            payload = b"a" * (size - 3) + f"{index:03d}".encode()
            insert(db, "attachments", [(key, msg, f"tasto:{key:032x}", f"large-{index}.txt",
                                        "text/plain", len(payload), payload)])
        db.commit()
    output = work / "native"
    success(subprocess.run([importer, source, output], capture_output=True, timeout=90))
    (output / "sample_attachments.ktb").replace(store / "attachments.ktb")
    return store, address, peer, row


def digest(path):
    result = sha256()
    with path.open("rb") as stream:
        while chunk := stream.read(1 << 20):
            result.update(chunk)
    return result.digest()


def terminal(store, binary):
    viewer = runpy.run_path(str(Path(__file__).resolve().parents[1] / "terminal/compare.py"))
    with viewer["client"](binary, store, 61) as send:
        def screen(data=b""):
            return "\n".join(line for _, line in send(data, w=125, h=32).values())

        first = screen()
        assert "large-0.txt (16777216 bytes)" in first and "large-1.txt" in first, first[-420:]
        assert "No saved tool calls" in screen(viewer["B"] + b"t")
        screen(b"\x1b")
        assert screen(None) == first
        assert screen(b"\x12") == first.rsplit("\n", 1)[0] + "\nReloaded"


def delivery(store, address, peer):
    with window(store, address) as w:
        launch, query = release(w)
        interrupt(w)
    before = image(store)
    announce, answer = success(watch(store, launch, peer)).split(b"\n", 1)
    turn = announce.split()[2]
    reply, = parse(answer.decode()).rows
    assert reply[:2] == (61, turn.decode()) and reply[3] == "idle"
    saved = image(store)
    assert saved.startswith(before)
    start, finish = read(MAGIC + saved[len(before):]).transactions
    assert sum(op.table == "send_tickets" for op in start) == 1
    assert [op.row for op in finish if op.table == "messages"] == [
        (reply[2], 61, "assistant", "final", None)]
    proof = resolve(store, query)
    assert proof[64:96] == turn
    with window(store, address) as w:
        w.call("settle", "reconciled", proof)
    refused(launch_store(store, launch), b"already decided")
    assert image(store) == saved
    address = target(store, turn=turn.decode(), rust=False)
    with window(store, address) as w:
        launch, query = release(w)
        interrupt(w)
    pending = success(launch_store(store, launch))[:32]
    proof = resolve(store, query)
    assert proof[64:96] == pending and turn != pending
    assert accepted(run(store, "recover", "61", pending)) == (61, pending.decode(), None, "stopped")
    assert resolve(store, query) == proof
    refused(launch_store(store, launch), b"already decided")


def changed_file(work, importer):
    # Compact the existing history after a single three-byte replacement.
    # Ask the Rust importer for an independent image even when the Python
    # table reader cannot fit it. Keep all ten other literals intact.
    db_path = work / "payloads.db"
    with closing(sqlite3.connect(db_path)) as db:
        db.execute("UPDATE sample_attachments SET bytes=3, content=? WHERE id=1001", (b"new",))
        row = db.execute("SELECT * FROM sample_attachments WHERE id=1001").fetchone()
        db.commit()
    changed = work / "changed"
    success(subprocess.run([importer, db_path, changed], capture_output=True, timeout=90))
    expected = changed / "sample_attachments.ktb"
    return record([Put("attachments", 1, row)]), expected


def compact_changed(work, importer, store):
    frame, expected = changed_file(work, importer)
    assert expected.stat().st_size > 160 << 20
    path = store / "attachments.ktb"
    for _ in range(2):
        with (store / "log.ktl").open("ab") as log:
            log.write(frame)
        success(run(store, "compact"))
        assert image(store) == MAGIC and filecmp.cmp(path, expected, shallow=False)
        assert success(run(store, "check-links")) == b"ok\n"
        assert b"final" in success(run(store, "messages", "61"))
    print("attachments: changed image over 160 MiB matched fresh Rust import before and after duplicate replay")


def capacity(work, importer, binary):
    store, address, peer, _ = populate(work, importer, 16 << 20)
    path = store / "attachments.ktb"
    assert path.stat().st_size > 176 << 20
    before = image(store)
    original = digest(path)
    assert success(run(store, "check-links")) == b"ok\n"
    assert b"message 32" in success(run(store, "messages", "61"))
    success(run(store, "desktop-view"))
    terminal(store, binary)
    assert image(store) == before
    # The source is readable. A branch that would have to publish all
    # eleven files still exceeds the size of a single KTL1 transaction.
    too_large = run(store, "snapshot", "61")
    assert too_large.returncode == 2 and not too_large.stdout, too_large
    assert image(store) == before and digest(path) == original
    delivery(store, address, peer)
    assert success(run(store, "check-links")) == b"ok\n"
    success(run(store, "compact"))
    assert success(run(store, "check-links")) == b"ok\n"
    assert digest(path) == original and image(store) == MAGIC
    assert b"final" in success(run(store, "messages", "61"))
    print("attachments: 176 MiB imported, terminal and desktop, send, settlement, recovery and compaction")
    compact_changed(work, importer, store)


def sealed(body):
    return body + zlib.crc32(body).to_bytes(4, "little")


def boundaries(work, importer):
    store, _, _, row = prepare(work, importer, 32)
    path = store / "attachments.ktb"
    columns = decode(path.read_bytes()).columns
    first = b"u" * 65532
    second = b"x" * 65532
    big = b"\x00\xfe\xff" + b"v" * ((1 << 20) + 4)
    # The second dictionary token straddles a page. The last reference
    # has a different logical row and no separate copy of the payload.
    files = [first, second, first, b"", None, big, second, b"n", b"n"]
    rows = [(1000+i, row[10]+2*i, f"source{i}", f"item{i}", "application/octet-stream",
             len(content or b""), content) for i, content in enumerate(files)]
    raw = encode(Table(columns, tuple(rows)))
    path.write_bytes(raw)
    assert raw.count(first) == raw.count(second) == raw.count(big) == 1
    assert success(run(store, "check-links")) == b"ok\n"
    before = image(store)
    damaged = bytearray(raw)
    damaged[raw.index(big)+821] ^= 1
    assert raw[-5] & 1
    body = raw[:-4]
    cases = [
        (damaged, b"checksum"),
        (sealed(body.replace(second, first)), b"duplicate literal"),
        (sealed(body[:-1] + b"\x7f"), b"missing text reference"),
        (sealed(body[:-1] + b"\x81\x00"), b"invalid binary length"),
        (sealed(body[:-1] + b"\xff\xff\xff\xff\x20"), b"invalid binary length"),
        (sealed(body[:-1] + b"\x80"), b"truncated column"),
        (sealed(body[:-1] + b"\x02"), b"truncated column"),
        (sealed(body + b"x"), b"trailing column"),
        (sealed(body[:raw.index(big)+127]), b"truncated column"),
    ]
    for value, error in cases:
        path.write_bytes(value)
        for command in (("check-links",), ("snapshot", "61")):
            result = run(store, *command)
            assert result.returncode == 2 and not result.stdout and error in result.stderr, (error, result)
        assert image(store) == before and path.read_bytes() == value
    path.write_bytes(raw)
    # Replace a reference from the image and remove another before
    # cloning. Binary bytes from log and image must stay distinguishable.
    replacement = b"\x00\xff\x01"
    rows[2] = (*rows[2][:5], len(replacement), replacement)
    with (store / "log.ktl").open("ab") as log:
        log.write(record([Put("attachments", 1, rows[2]), Delete("attachments", (1008,))]))
    assert success(run(store, "check-links")) == b"ok\n"
    prefix = image(store)
    success(run(store, "snapshot", "61"))
    frame, = read(MAGIC + image(store)[len(prefix):]).transactions
    copies = [op.row[2:] for op in frame if op.table == "attachments"]
    assert copies == [entry[2:] for entry in rows[:-1]]
    assert path.read_bytes() == raw
    success(run(store, "compact"))
    assert [r[2:] for r in decode(path.read_bytes()).rows] == copies * 2
    assert success(run(store, "check-links")) == b"ok\n"
    print("attachments: cross-page tokens, nulls, references, replacement, branch bytes, compaction and nine invalid images")


if __name__ == "__main__":
    importer = Path(sys.argv[3]).resolve()
    with tempfile.TemporaryDirectory(dir=ROOT) as folder:
        boundaries(Path(folder), importer)
    with tempfile.TemporaryDirectory(dir=ROOT) as folder:
        work = Path(folder)
        source = Path(__file__).resolve().parents[1] / "terminal/build.py"
        binary = work / "reader/terminal"
        subprocess.run([sys.executable, "-B", source, binary], check=True, timeout=60)
        capacity(work, importer, binary)
