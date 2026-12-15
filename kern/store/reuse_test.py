"""Count actual image decodes across planning, replay and transaction previews."""
from contextlib import closing
import hashlib
import json
import os
from pathlib import Path
import sqlite3
import subprocess
import sys
import tempfile

from replay import Delete, MAGIC, Put, apply, decode, encode, record, run
from schema_cases import OPTIONAL
from turns import accepted, prepare
from forms.table import Table, parse

HERE = Path(__file__).resolve().parent
TREE = Path(os.environ["SLOP_TREE"])


def instrument(root):
    marker = '    let t=load(put(path,at+n,".ktb"));'
    code = (HERE/"store.kn").read_text()
    assert code.count(marker) == 1
    raw = "dump_table(keyed_table(n,k,0))"
    append = "    return extend_history(t,added);"
    assert code.count(raw) == code.count(append) == 1
    code = code.replace(raw, "dump_table(keyed_table(n,k,1))")
    code = code.replace(append, '    warn("extend history");\n' + append)
    source = root/"count.kn"
    source.write_text(code.replace(marker, marker + """
    if is(want,n,"messages") { warn("read messages"); }
    if is(want,n,"threads") { warn("read threads"); }
    if is(want,n,"reply_turns") { warn("read turns"); }"""))
    exe = root/"count"
    subprocess.run([os.environ["SLOP"], "build", source, "--opt", "--files", "--io",
                    "--include", TREE, "-o", exe], check=True, timeout=60)
    return exe


def counts(root):
    store, _ = prepare(root, "sample")
    tool = instrument(root)

    def command(*args, data=b""):
        result = subprocess.run([tool, store, *args], input=data, capture_output=True, timeout=10)
        assert result.returncode == 0, (args, result)
        loads = [line for line in result.stderr.splitlines() if line != b'extend history']
        assert loads.count(b"read messages") == 1 and loads.count(b"read threads") == 1, (args, loads)
        turns = loads.count(b"read turns")
        if args[0] in ("begin", "finish", "check-links"):
            assert turns == 1, (args, loads)
        assert len(loads) == 2 + turns
        assert run(store, "check-links").returncode == 0
        return result.stdout

    command("edit", "1", data=b"verified revision")
    command("undo", "1")
    command("redo", "1")
    command("thread", "3", "Codex")
    command("thread", "3", "Codex", "61")
    command("message", "61", "external:1", "user", data=b"linked message")
    command("title", "1", "1", data=b"Title")
    row, = parse(command("begin", "61", data=b"New prompt").decode()).rows
    command("finish", "61", row[1], "assistant", "17", data=b"New reply")
    command("check-links")
    print("reuse: ten commands, threads and messages read once, single turn decode at begin and finish")
    tails(store, tool)


def tail_row(name, i, revised=False):
    text = f"revised π {i}" if revised else f"history {i}"
    if name == "messages":
        return (i, 1, "user", text, "source" if revised else None)
    if name == "reply_turns":
        return (i, f"{i:032x}", 1, i * 2, i * 2 + 1 if revised else None, int(revised), 0)
    return (i, f"{i:032x}", "a" * 32, 0, 1, 1, i, "b" * 64, "", "c" * 64, i, text, f"{i:032x}")


def tails(store, tool):
    count = 0
    log = store / "log.ktl"
    for name in ("messages", "reply_turns", "send_tickets"):
        path = store / f"{name}.ktb"
        cols = tuple(OPTIONAL[name].split()) if name in OPTIONAL else decode(path.read_bytes()).columns

        def put(i, revised=False):
            return Put(name, 1, tail_row(name, i, revised))

        for size in (0, 1, 7, 33, 257):
            base = Table(cols, tuple(tail_row(name, 2 * i) for i in range(1, size + 1)))
            path.write_bytes(encode(base))
            top = 2 * size
            last = top + 7
            cases = (
                ([[put(last)]], True),
                ([[put(last), put(top + 1)], [put(last, True), put(top + 2)]], True),
                ([[put(top + i) for i in range(65, 0, -1)], [put(last, True)]], True),
                ([[put(last)], [Delete(name, (last,))]], False),
                ([[put(last)], [put(max(1, top), True)]], False),
                ([[put(last)], [put(1), Delete(name, (2,))]], False),
            )
            for changes, append in cases:
                data = MAGIC + b"".join(record(ops) for ops in changes)
                log.write_bytes(data)
                result = subprocess.run([tool, store, "table", name, "1"], capture_output=True, timeout=5)
                general = run(store, "table", name, "1")
                assert result.returncode == general.returncode == 0, (name, result.stderr, general.stderr)
                assert (b"extend history" in result.stderr) == (append and size > 0)
                assert result.stdout == general.stdout
                expected = apply({name: base}, changes, {name: 1})[name]
                assert parse(result.stdout.decode()) == expected and log.read_bytes() == data
                count += 1
        # A fast append still has to validate the order of the entire base.
        path.write_bytes(encode(Table(cols, (tail_row(name, 2), tail_row(name, 1)))))
        log.write_bytes(MAGIC + record([put(3)]))
        bad = subprocess.run([tool, store, "table", name, "1"], capture_output=True, timeout=5)
        assert bad.returncode == 2 and b"not in key order" in bad.stderr and not bad.stdout
    print(f"reuse: {count} growing and replaced tables matched general replay and Python, bad bases refused")


def large_history(root, importer):
    # Keep the active thread small. A different thread owns the large
    # transcript and should not prevent a completed turn being saved.
    source = HERE.parents[1] / "src"
    db = root / "state.db"
    project = root / "large-project"
    project.mkdir()
    stat = project.stat()
    with closing(sqlite3.connect(db)) as conn:
        conn.create_function("reusable", 1, lambda _: 1)
        conn.executescript("PRAGMA foreign_keys=ON; BEGIN;" + (source/"schema.sql").read_text()
                           + (source/"catalog.sql").read_text() + "PRAGMA user_version=4;")
        conn.execute("INSERT INTO projects VALUES(1,'test',?,NULL)", (json.dumps([str(project)]),))
        conn.execute("INSERT INTO folder_identities VALUES(1,?,?)",
                     (str(project), f"{stat.st_dev}:{stat.st_ino}"))
        conn.executemany("INSERT INTO threads(id,project,provider) VALUES(?,1,'Claude')", [(1,), (2,)])
        conn.executemany("INSERT INTO messages VALUES(?,2,'assistant',?,NULL)",
                         ((i, f"{i:04}" + "x" * ((1 << 20)-4)) for i in range(1, 85)))
        assert not list(conn.execute("PRAGMA foreign_key_check"))
        conn.commit()
    store = root / "large"
    subprocess.run([importer, db, store], check=True, timeout=90)
    table = store/"messages.ktb"
    size = table.stat().st_size
    assert (84 << 20) < size < (85 << 20)
    original = digest(table)
    first = accepted(run(store, "begin", "1", data=b"small question"))
    assert first[2] == 85
    args = ("finish", "1", first[1], "assistant", "19")
    assert accepted(run(store, *args, data=b"small answer"))[2:] == (86, "idle")
    saved = (store/"log.ktl").read_bytes()
    assert run(store, *args, data=b"duplicate").returncode == 2
    assert run(store, "check-links").returncode == 0
    view = run(store, "workspace", "1")
    assert not view.returncode and view.stdout.count(b"small answer") == 1
    assert b"duplicate" not in view.stdout and (store/"log.ktl").read_bytes() == saved
    assert digest(table) == original
    print(f"reuse: {size} imported message bytes, saved turn, stale reply and exact reopen")
    # A staged edit must be visible to the renderer before acknowledgement.
    assert run(store, "save-layout", "1").returncode == 0
    prior = (store/"log.ktl").read_bytes()
    packet = (7).to_bytes(4, "little") + b"preview"
    edit = ("pane-change", "7", "1", "86", "0", "1", "1")
    cancelled = run(store, *edit, data=packet+b"\0")
    assert cancelled.returncode == 2 and b"cancelled" in cancelled.stderr, cancelled.stderr
    assert b'"preview"' in cancelled.stdout
    assert prior == (store/"log.ktl").read_bytes()
    committed = run(store, *edit, data=packet+b"\1")
    assert committed.returncode == 0 and committed.stdout == cancelled.stdout, committed.stderr
    current = run(store, "desktop-view")
    assert current.returncode == 0 and current.stdout.count(b'"preview"') == 1
    assert run(store, "check-links").returncode == 0 and digest(table) == original
    print("reuse: staged edit, cancellation, publication and reopened desktop view")


def digest(path):
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").digest()


if __name__ == "__main__":
    with tempfile.TemporaryDirectory() as tmp:
        if len(sys.argv) == 3:
            counts(Path(tmp))
        elif len(sys.argv) == 4:
            large_history(Path(tmp), Path(sys.argv[3]).absolute())
        else:
            raise SystemExit("usage: reuse_test.py STORE SLOP_TREE [RUST_IMPORTER]")
