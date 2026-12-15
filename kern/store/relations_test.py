"""Compare native workspace relations with the actual SQLite schema offline."""
from contextlib import closing
from pathlib import Path
import fcntl
import sqlite3
import subprocess
import sys
import tempfile

from recovery import blocked, process
from replay import Delete, MAGIC, Put, STORE, Table, decode, encode, record, run
from relations import OPTIONAL, SCHEMA, typed_tables
from turns import prepare


def seed(db, root):
    db.executescript(SCHEMA.read_text())
    # Supply one real, linked SQLite row for every imported table. Reserve
    # extra thread ids for branch ordering and for alternate unique keys.
    extra = {
        "threads": dict(parent=None, status="idle"),
        "messages": dict(role="user"),
        "harness_modes": dict(command="codex"),
        "github_link_status": dict(status="open"),
        "incidents": dict(status="open"),
        "conversation_branches": dict(thread=100, root=1, origin=10, action="branch"),
        "preference_receipts": dict(request=bytes(16)),
        "name_formats": dict(revision=10**12, action="name-file"),
    }
    types = {"TEXT": "sample", "INTEGER": 1, "REAL": 1.0, "BLOB": bytes(32)}
    data = {}
    for name, fields in typed_tables():
        if name in OPTIONAL:
            continue
        values = {col: types[kind] for col, kind in fields.items()}
        values.update(extra.get(name, {}))
        rows = [tuple(values.values())]
        if name == "threads":
            for key in (10, 100):
                rows.append(tuple(dict(values, id=key, source=None).values()))
        if name == "messages":
            rows.append(tuple(dict(values, id=2, source=None).values()))
        columns = ",".join(f'"{col}"' for col in fields)
        insert = f'INSERT INTO "{name}" ({columns}) VALUES ({",".join("?" for _ in fields)})'
        try:
            db.executemany(insert, rows)
        except sqlite3.Error as exc:
            raise AssertionError(name) from exc
        data[name] = Table(tuple(fields), tuple(rows))
        (root / f"{name}.ktb").write_bytes(encode(data[name]))
    assert len(data) == 87 and not list(db.execute("PRAGMA foreign_key_check"))
    assert list(db.execute("PRAGMA integrity_check")) == [("ok",)]
    db.commit()
    return data


def check(root, reason=b""):
    result = run(root, "check-links")
    if sys.argv[3:4] == ["--cross"]:
        x86, emulator, arm = sys.argv[4:]
        before = state(root)
        for reader in ([x86], [emulator, arm]):
            other = subprocess.run([*reader, root, "check-links"], env={}, input=b"",
                                   capture_output=True, timeout=6)
            assert (other.returncode, other.stdout, other.stderr) == (
                result.returncode, result.stdout, result.stderr), (reader, result, other)
            assert state(root) == before
    if reason:
        assert result.returncode == 2 and not result.stdout and reason in result.stderr, result
    else:
        assert (result.returncode, result.stdout, result.stderr) == (0, b"ok\n", b""), result


def foreign(db, root, tables):
    log = root / "log.ktl"
    count = 0
    for name, table in tables.items():
        for key, _, col in db.execute('SELECT id,seq,"from" FROM pragma_foreign_key_list(?)', (name,)):
            idx = table.columns.index(col)
            value = 997
            if isinstance(table.rows[0][idx], str):
                value = "missing"
            if name == "conversation_branches":
                value = dict(root=5, origin=55).get(col, value)
            first = table.rows[0]
            row = list(first)
            row[idx] = value
            db.execute("SAVEPOINT orphan")
            db.execute(f'UPDATE "{name}" SET "{col}"=? WHERE "{table.columns[0]}"=?', (value, first[0]))
            issues = list(db.execute("PRAGMA foreign_key_check"))
            assert any(t == name and k == key for t, _, _, k in issues), (name, col, issues)
            db.execute("ROLLBACK TO orphan")
            db.execute("RELEASE orphan")
            # Replay the same update, including removal of the old key.
            changes = [Delete(name, (first[0],))] if idx == 0 else []
            data = MAGIC + record([*changes, Put(name, 1, tuple(row))])
            log.write_bytes(data)
            check(root, b"unresolved workspace reference")
            assert log.read_bytes() == data
            count += 1
    log.unlink()
    check(root)
    assert count == 87, count
    print(f"links: {count} orphaned fields matched SQLite foreign_key_check")


def alternate(name, key, table):
    row = list(table.rows[0])
    row[0] = 2 if name == "panes" else 10
    if name == "threads":
        row[0] = 999
    if name == "github_views":
        row[2] = "SAMPLE"
    # Avoid a collision with the other keys in tables with multiple indexes.
    if name == "reply_turns":
        for i in (1, 3, 4):
            if table.columns[i] not in key:
                row[i] = "fresh" if i == 1 else 2
    elif name == "ci_events":
        i = 2 if "digest" in key else 4
        row[i] = 2 if i == 2 else "another"
    elif name == "github_creations":
        row[3 if "item" in key else 2] = "other"
    elif name == "github_link_shares":
        row[1 if "peer" in key else 3] = "different"
    return tuple(row)


def unique(db, root, tables):
    log = root / "log.ktl"
    count = 0
    for name, table in tables.items():
        for ix, in db.execute('SELECT name FROM pragma_index_list(?) WHERE "unique"=1', (name,)):
            key = [c for c, in db.execute('SELECT name FROM pragma_index_info(?) ORDER BY seqno', (ix,))]
            if tuple(key) == table.columns[:len(key)]:
                continue
            row = alternate(name, key, table)
            cols = ",".join(f'"{c}"' for c in table.columns)
            try:
                db.execute(f'INSERT INTO "{name}" ({cols}) VALUES ({",".join("?" for _ in row)})', row)
            except sqlite3.IntegrityError as exc:
                detail = ", ".join(f"{name}.{col}" for col in key)
                assert str(exc) == f"UNIQUE constraint failed: {detail}", (name, key, exc)
            else:
                raise AssertionError((name, key))
            data = MAGIC + record([Put(name, 1, row)])
            log.write_bytes(data)
            check(root, b"duplicate logical key")
            assert log.read_bytes() == data
            count += 1
    log.unlink()
    assert count == 53
    check(root)
    print(f"links: {count} duplicate logical keys matched SQLite, including NOCASE and partial indexes")


def state(root):
    return {p.name: (p.stat().st_ino, p.read_bytes()) for p in root.iterdir() if p.name != "lock"}


def writes(work):
    original, data = prepare(work, "original")
    check(original)
    next_thread = data["threads"].rows[-1][0] + 1
    next_message = data["messages"].rows[-1][0] + 1
    start = ("begin", "61")
    create = ("thread", "3", "Codex")
    cases = [
        ("messages", (next_message, next_thread, "user", "other history", None), create),
        ("message_versions", (next_message, 9), start),
        ("revisions", (9999, next_message, "other revision"), start),
        ("reply_context", (next_message, 990, 1), start),
        ("live_turns", (next_thread, "old", 0, 0), create),
        ("threads", (next_thread, 3, next_thread+1, "orphan", "Codex", "idle", None), create),
        ("messages", (next_message, next_thread, "user", "unrelated", None), ("edit", "1")),
        ("context_versions", (next_thread, 1), create),
        ("threads", (next_thread, 1, None, "same", "Codex", "idle", "two"), start),
        ("reply_usage", (99, next_message, "m", "h", 0, *(None,)*6), start),
        ("prompts", (9999, data["prompts"].rows[0][1]), start),
    ]
    for i, (name, row, args) in enumerate(cases):
        root, _ = prepare(work, f"invalid-{i}")
        log = root / "log.ktl"
        put = record([Put(name, 1, row)])
        table = root / f"{name}.ktb"
        image = decode(table.read_bytes())
        for placement in ("log", "table"):
            if placement == "table":
                table.write_bytes(encode(Table(image.columns, (*image.rows, row))))
            log.write_bytes(MAGIC + (put if placement == "log" else b"") + put[:13])
            before = state(root)
            result = run(root, *args, data=b"valid prompt")
            reason = b"duplicate logical key" if name == "prompts" or (name == "threads" and args == start) else b"unresolved workspace reference"
            assert result.returncode == 2 and not result.stdout and reason in result.stderr, (name, result)
            check(root, reason)
            assert state(root) == before
        # A committed deletion repairs the final state. A torn deletion cannot.
        repair = record([Delete(name, (row[0],))])
        log.write_bytes(MAGIC + repair[:-1])
        check(root, reason)
        log.write_bytes(MAGIC + repair)
        check(root)
        result = run(root, *args, data=b"valid prompt")
        assert not result.returncode and not result.stderr, (name, result)
        check(root)
    print(f"links: {len(cases)} writes refused orphan or duplicate data from images and replay, repairs reopened")


def race(work):
    store, data = prepare(work, "race")
    next_id = data["threads"].rows[-1][0] + 1
    log = store / "log.ktl"
    change = Put("context_versions", 1, (next_id, 1))
    for command in (("check-links",), ("thread", "3", "Codex")):
        log.write_bytes(MAGIC)
        with (store / "lock").open("a+b") as gate:
            fcntl.flock(gate, fcntl.LOCK_EX)
            with process(STORE, store, *command) as child:
                blocked(child)
                log.write_bytes(MAGIC + record([change]))
                before = state(store)
                fcntl.flock(gate, fcntl.LOCK_UN)
                out, err = child.communicate(timeout=5)
                assert (child.returncode, out, err) == (2, b"", b"store: unresolved workspace reference\n")
                assert state(store) == before
    print("links: reader and allocator observed the winning writer's committed state under lock")


def replay_edges(root, data):
    log = root / "log.ktl"
    # An in-frame forward reference and a repeated nullable source are legal.
    row = data["incidents"].rows[0]
    closed = (2, *row[1:10], "dismissed", *row[11:])
    base = record([Put("messages", 1, (3, 4, "user", "before parent", None)),
                   Put("threads", 1, (4, 1, 1, "new", "Codex", "idle", None)),
                   Put("incidents", 1, closed), Put("github_views", 1, (2, "Sample", "sample", "x", 1)),
                   Put("github_views", 1, (3, "sample", "é", "x", 1)),
                   Put("github_views", 1, (4, "sample", "É", "x", 1))])
    log.write_bytes(MAGIC + base)
    check(root)
    log.write_bytes(MAGIC + base + record([Delete("threads", (4,))]))
    check(root, b"unresolved workspace reference")
    log.write_bytes(MAGIC + base + record([Put("incidents", 1, (2, *row[1:]))]))
    check(root, b"duplicate logical key")
    log.write_bytes(MAGIC + base + record([Put("projects", 1, (7, None, "[]", None))]))
    check(root, b"null in required field")
    log.write_bytes(MAGIC + base)
    path = root / "analysis_cache.ktb"
    original = path.read_bytes()
    path.unlink()
    check(root, b"incomplete workspace")
    path.write_bytes(original)
    check(root)
    print("links: nullable keys, mixed case, partial indexes, deletes, forward links and missing tables")


def repeated_search(work):
    root, _ = prepare(work, "repeated")
    # A shared KTB1 string can be referenced more often than all the
    # individual strings would fit in the arena. Exercise the fold budget.
    path = root / "messages.ktb"
    common = "COBALT" * 1024
    rows = [(i, 1, "user", common if i % 2 else common + "Y", None) for i in range(1, 201)]
    rows.append((201, 2, "assistant", "HÉLIOS", None))
    rows.append((202, 3, "error", "HÉLIOS", None))
    path.write_bytes(encode(Table(decode(path.read_bytes()).columns, tuple(rows))))
    assert path.stat().st_size < 100_000
    (root / "log.ktl").write_bytes(MAGIC + record([Put("messages", 1, (203, 3, "user", "NEBULA", None))]))
    before = state(root)
    for query, ids in (("cObALty", "1\n"), ("hÉliOs", "2\n"), ("héLios", ""), ("nebuLA", "3\n")):
        result = run(root, "find", query)
        assert (result.returncode, result.stdout, result.stderr) == (0, ("id\n" + ids).encode(), b""), result
    assert state(root) == before
    print("search: repeated dictionary entries, case, UTF-8, excluded errors and log-only matches")


def main():
    with tempfile.TemporaryDirectory() as d, closing(sqlite3.connect(":memory:")) as db:
        root = Path(d)
        data = seed(db, root)
        check(root)
        foreign(db, root, data)
        unique(db, root, data)
        replay_edges(root, data)
    if sys.argv[3:4] == ["--cross"]:
        print("links: read-only x86-64 and ARM64 matched the locked store on all snapshots")
        return
    with tempfile.TemporaryDirectory() as d:
        writes(Path(d))
        race(Path(d))
        repeated_search(Path(d))


if __name__ == "__main__":
    main()
