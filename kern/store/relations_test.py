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


def colliders():
    # Low seven FNV-1a bits also collide for all the smaller test capacities.
    keys = []
    for i in range(8192):
        key = f"{i:08x}"
        h = 14695981039346656037
        for byte in key.encode():
            h = ((h ^ byte) * 1099511628211) & 127
        if h == 0:
            keys.append(key)
            if len(keys) == 18:
                return keys
    raise AssertionError("missing collision fixture")


def pair_keys(db, root):
    # The three owners share their low seven bits. Equal sources
    # therefore require checking the full owner even in small tables.
    owners = [(-127, 1, None, "A", "Codex", "idle", None),
              (129, 1, None, "B", "Codex", "idle", None)]
    log = root / "log.ktl"
    collisions = colliders()
    count = 0

    def compare(keys, duplicate):
        nonlocal count
        events = [(i, owner, source, "tool_call", "completed", None, "")
                  for i, (owner, source) in enumerate(keys, start=2)]
        db.execute("SAVEPOINT pairs")
        try:
            db.executemany("INSERT INTO threads VALUES(?,?,?,?,?,?,?)", owners)
            db.executemany("INSERT INTO activity VALUES(?,?,?,?,?,?,?)", events)
        except sqlite3.IntegrityError as exc:
            assert duplicate and "UNIQUE constraint failed: activity.thread, activity.source" in str(exc), exc
        else:
            assert not duplicate and not list(db.execute("PRAGMA foreign_key_check"))
        finally:
            db.execute("ROLLBACK TO pairs")
            db.execute("RELEASE pairs")
        ops = [Put("threads", 1, row) for row in owners] + [Put("activity", 1, row) for row in events]
        log.write_bytes(MAGIC + record(ops))
        check(root, b"duplicate logical key" if duplicate else b"")
        count += 1

    for n in (15, 16, 17, 31, 32, 33, 63):
        pairs = [(1, f"k{i}") for i in range(n - 4)]
        for source in ("", "shared", "é" * 32, "é" * 32 + "x"):
            keys = pairs + [(1, source), (-127, source), (129, source)]
            compare(keys, False)
            compare(keys[:-1] + [(1, source)], True)
        for depth in (15, 16, 17):
            if depth < n:
                keys = [(1, key) for key in collisions[:depth]] + pairs[:n-1-depth]
                compare(keys, False)
                compare(keys[:-1] + [keys[0]], True)
    log.unlink()
    print(f"links: {count} SQLite owner and source comparisons, signed owners and colliding text")


def populated_keys(db, root):
    log = root / "log.ktl"
    duplicate = b"duplicate logical key"
    missing = b"unresolved workspace reference"
    conflicts = colliders()
    count = 0

    def compare(turns, issues, prompts, reason=b""):
        nonlocal count
        size = len(turns) + 1
        assert len(issues) == len(prompts) == size - 1
        tables = {
            "messages": [(i, 1, "user", "prompt", None) for i in range(3, size + 1)],
            "reply_turns": [(i, key, 1, prompt, None, 1, 0)
                            for i, (key, prompt) in enumerate(zip(turns, prompts), 2)],
            "turn_issues": [(i, key, 1) for i, key in enumerate(issues, 2)],
        }
        db.execute("SAVEPOINT ledger")
        try:
            for name, rows in tables.items():
                cols = ",".join(typed[name])
                marks = ",".join("?" for _ in rows[0])
                db.executemany(f"INSERT INTO {name} ({cols}) VALUES ({marks})", rows)
        except sqlite3.IntegrityError as exc:
            assert reason == duplicate and "UNIQUE constraint failed" in str(exc), exc
        else:
            assert (missing if list(db.execute("PRAGMA foreign_key_check")) else b"") == reason
        finally:
            db.execute("ROLLBACK TO ledger")
            db.execute("RELEASE ledger")
        ops = [Put(name, 1, row) for name, rows in tables.items() for row in rows]
        log.write_bytes(MAGIC + record(ops))
        check(root, reason)
        count += 1

    typed = dict(typed_tables())
    # Include the original row in each threshold. Null keys may repeat.
    for n in (15, 16, 31, 32, 33, 64, 65):
        prompts = list(range(2, n + 1))
        keys = ["", None, None, "é" * 32] + [str(i) for i in range(6, n + 1)]
        issues = keys[::-1]
        compare(keys, issues, prompts)
        compare(keys, issues, prompts[::-1])
        compare(keys, issues, prompts[:-1] + [n - 1], duplicate)
        compare(keys, issues, prompts[:-1] + [2], duplicate)
        compare(keys, issues, prompts[:-1] + [n + 1], missing)
        compare(keys[:-1] + [""], issues, prompts, duplicate)
        compare(keys, issues[:-1] + ["é" * 32 + "x"], prompts, missing)
        wide = keys[:-1] + ["é" * 32 + "x"]
        compare(wide, wide[::-1], prompts)
        compare(wide, issues, prompts, missing)
    for depth in (16, 17):
        keys = conflicts[:depth] + [None] * (31 - depth)
        prompts = list(range(2, 33))
        compare(keys, keys[::-1], prompts)
        compare(keys, keys[:-1] + [conflicts[-1]], prompts, missing)
        compare(keys[:-1] + [keys[0]], keys, prompts, duplicate)
    log.unlink()
    print(f"links: {count} SQLite histories with colliding keys, wide text, nulls and reordered IDs")


def native_row(table, **fields):
    columns = OPTIONAL[table].split()
    assert not set(fields).difference(columns)
    return tuple(fields.get(name) for name in columns)


def native_snapshot(root):
    # Optional schemas are installed before the transaction. A sealed
    # absence has no live destination. A retry can predate newer messages.
    profile = (1, 1, "Offline", "tool", 1, None, None, None)
    retry = (1, "Codex", 2, "a"*32)
    send = (1, "1"*32, "2"*32, 0, 1, 1, 9, "3"*64, "", "4"*64, 1, "original", "sample")
    absent = (2, "5"*32, "2"*32, 0, 2, 101, 10, "3"*64, "", "6"*64, 0, "", "")
    rows = {
        "provider_args": ((1, "option"),),
        "provider_profiles": (profile,),
        "provider_choices": ((10, 2),),
        "retry_receipts": (retry, (10, "Claude", 0, "b"*96)),
        "send_tickets": (send, absent),
    }
    assert rows.keys() == OPTIONAL.keys()
    log = root/"log.ktl"
    log.write_bytes(MAGIC)
    for name in rows:
        (root/f"{name}.ktb").write_bytes(encode(Table(tuple(OPTIONAL[name].split()), ())))
        check(root)
    for name, group in rows.items():
        (root/f"{name}.ktb").write_bytes(encode(Table(tuple(OPTIONAL[name].split()), group)))
    check(root)
    return rows


def native_edges(root):
    rows = native_snapshot(root)
    log = root/"log.ktl"
    cases = [
        ("provider_choices", 0, dict(thread=101), b"unresolved workspace reference"),
        ("provider_choices", 0, dict(version=0), b"invalid provider choice version"),
        ("provider_choices", 0, dict(version=None), b"null in required field"),
        ("retry_receipts", 0, dict(thread=101), b"unresolved workspace reference"),
        ("retry_receipts", 0, dict(tip=3), b"invalid message owner"),
        ("retry_receipts", 1, dict(tip=1), b"invalid message owner"),
        ("retry_receipts", 0, dict(tip=-1), b"missing message evidence"),
        ("send_tickets", 0, dict(thread=101), b"missing send thread"),
        ("send_tickets", 0, dict(prompt=3), b"invalid message owner"),
        ("send_tickets", 0, dict(thread=10), b"invalid message owner"),
        ("send_tickets", 0, dict(prompt=2), b"mismatched send turn"),
        ("send_tickets", 0, dict(turn="other"), b"unresolved workspace reference"),
        ("send_tickets", 0, dict(turn=""), b"missing send turn"),
        ("send_tickets", 1, dict(body="should be empty"), b"invalid absent send"),
        ("send_tickets", 1, dict(turn="missing"), b"invalid absent send"),
        ("send_tickets", 1, dict(ticket="1"*32), b"duplicate logical key"),
        ("send_tickets", 1, dict(id=4), b"broken ticket sequence"),
        ("provider_profiles", 0, dict(argc=0), b"orphan provider arguments"),
        ("provider_profiles", 0, dict(argc=2), b"invalid provider arguments"),
        ("provider_profiles", 0, dict(version=-1), b"invalid provider profile"),
        ("provider_args", 0, dict(id=65), b"invalid provider arguments"),
    ]
    for name, index, updates, reason in cases:
        before = rows[name][index]
        fields = dict(zip(OPTIONAL[name].split(), before, strict=True))
        row = native_row(name, **(fields | updates))
        delete = [Delete(name, (before[0],))] if before[0] != row[0] else []
        data = MAGIC + record([*delete, Put(name, 1, row)])
        restore = record([Delete(name, (row[0],)), Put(name, 1, before)])
        log.write_bytes(data + restore[:-1])
        check(root, reason)
        log.write_bytes(data + restore)
        check(root)
    # Both a native ticket and a SQL secondary reference must be able to
    # resolve a turn past row zero, in a different order from the row IDs.
    third = (3, "7"*32, *rows["send_tickets"][0][2:10], 2, "earlier body", "another")
    log.write_bytes(MAGIC + record([
        Put("turn_issues", 1, (2, "another", 1)),
        Put("send_tickets", 1, third),
        Put("reply_turns", 1, (2, "another", 1, 2, None, 0, 0)),
    ]))
    check(root)
    log.write_bytes(MAGIC + record([Put("messages", 1, (1, 1, "assistant", "edited", "sample"))]))
    check(root, b"missing send prompt")
    log.write_bytes(MAGIC + record([Put("reply_turns", 1, (1, "sample", 10, 1, 1, 0, 0))]))
    check(root, b"mismatched send turn")
    log.write_bytes(MAGIC + record([Put("provider_profiles", 1, (2, 1, "Offline", "x", 0, None, None, None))]))
    check(root, b"duplicate provider name")
    for name, group in rows.items():
        path = root/f"{name}.ktb"
        raw = path.read_bytes()
        path.unlink()
        log.write_bytes(MAGIC + record([Delete(name, (group[0][0],))]))
        check(root, b"missing table for committed changes" if name == "send_tickets"
              else b"missing provider table")
        path.write_bytes(raw)
    log.write_bytes(MAGIC)
    check(root)
    print(f"links: five native tables, {len(cases)} torn and complete repairs, absent sends and missing images")


def native_writes(work):
    sample, data = prepare(work, "native")
    next_thread = data["threads"].rows[-1][0] + 1
    next_message = data["messages"].rows[-1][0] + 1
    cases = [
        ("provider_choices", (next_thread, 9), b"unresolved workspace reference"),
        ("retry_receipts", (next_thread, "Codex", 0, "a"*32), b"unresolved workspace reference"),
        ("retry_receipts", (61, "Codex", next_message, "b"*32), b"invalid message owner"),
        ("send_tickets", (1, "1"*32, "2"*32, 0, 1, next_thread, 9, "3"*64, "",
                          "4"*64, next_message, "old", "5"*32), b"missing send thread"),
    ]
    check(sample)
    for i, (name, row, reason) in enumerate(cases):
        root, _ = prepare(work, f"native-{i}")
        log = root/"log.ktl"
        table = root/f"{name}.ktb"
        cols = tuple(OPTIONAL[name].split())
        args = ("begin", "61") if i == 2 else ("thread", "3", "Codex")
        put = record([Put(name, 1, row)])
        for saved in (False, True):
            table.write_bytes(encode(Table(cols, (row,) if saved else ())))
            log.write_bytes(MAGIC if saved else MAGIC + put)
            before = state(root)
            result = run(root, *args, data=b"new prompt")
            assert result.returncode == 2 and not result.stdout and reason in result.stderr, result
            check(root, reason)
            assert state(root) == before
        log.write_bytes(MAGIC + record([Delete(name, (row[0],))]))
        result = run(root, *args, data=b"new prompt")
        assert not result.returncode and not result.stderr, result
        check(root)
    print("links: stale native owners refused during allocation, repaired histories reopened")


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
        populated_keys(db, root)
        pair_keys(db, root)
        native_edges(root)
    if sys.argv[3:4] == ["--cross"]:
        print("links: read-only x86-64 and ARM64 matched the locked store on all snapshots")
        return
    with tempfile.TemporaryDirectory() as d:
        writes(Path(d))
        native_writes(Path(d))
        race(Path(d))
        repeated_search(Path(d))


if __name__ == "__main__":
    main()
