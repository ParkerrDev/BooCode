"""Count actual image decodes across planning, replay and transaction previews."""
from contextlib import closing
import hashlib
import json
import os
from pathlib import Path
from random import Random
import sqlite3
import subprocess
import sys
import tempfile

from replay import Delete, MAGIC, Put, apply, decode, encode, record, render, run
from schema_cases import OPTIONAL
from turns import accepted, prepare
from forms.table import Table, parse

HERE = Path(__file__).resolve().parent
TREE = Path(os.environ["SLOP_TREE"])


def instrument(root, cells=None):
    marker = '    let t=load(put(path,at+n,".ktb"));'
    code = (HERE/"store.kn").read_text()
    assert code.count(marker) == 1
    raw = "dump_table(keyed_table(n,k,0))"
    append = "    return extend_history(t,added);"
    assert code.count(raw) == code.count(append) == 1
    code = code.replace(raw, "dump_table(keyed_table(n,k,1))")
    code = code.replace(append, '    warn("extend history");\n' + append)
    mixed = "return merge_history(t,added);"
    assert code.count(mixed) == 1
    code = code.replace(mixed, 'warn("merge history"); ' + mixed)
    # Dumping a null cell cannot reveal a stale nonzero column tag.
    dump = "  proc dump_table(t) {"
    assert code.count(dump) == 1
    code = code.replace(dump, dump + """
    var probe_column=0;
    while probe_column<tab_width[t] {
      let probe_k=tab_first[t]+probe_column;
      let probe_start=col_cells[probe_k];
      var probe_row=0;
      while probe_row<tab_rows[t] && cl[probe_start+probe_row]<0 { probe_row=probe_row+1; }
      if probe_row==tab_rows[t] && col_tag[probe_k]!=0 { fail("stale history type"); }
      probe_column=probe_column+1;
    }""")
    if cells is not None:
        code = code.replace(marker, f"    cells_used=len(cv)-{cells};\n" + marker)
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
        loads = [line for line in result.stderr.splitlines() if line not in (b'extend history', b'merge history')]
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
    exact_capacity(root, store)


def tail_row(name, i, revised=False):
    text = f"revised π {i}" if revised else f"history {i}"
    if name == "messages":
        return (i, 1, "user", text, "source" if revised else None)
    if name == "reply_turns":
        return (i, f"{i:032x}", 1, i * 2, i * 2 + 1 if revised else None, int(revised), 0)
    if name == "reply_context":
        return (i, i * 11, int(revised))
    if name == "reply_usage":
        return (i, i * 2, text, "claude", 1800009000, 11, None, None, 0, None, 0 if revised else None)
    if name == "activity":
        return (i, 1, text, "tool_call", "completed", text if revised else None, "")
    if name == "tool_details":
        return (i, text, 0 if revised else None, 1)
    if name == "turn_issues":
        return (i, f"{i:032x}", int(revised))
    if name == "attachments":
        return (i, 1, text, "proof.dat", "application/octet-stream", 4, b"\0\xff\n\x80" if revised else None)
    assert name == "send_tickets"
    return (i, f"{i:032x}", "a" * 32, 0, 1, 1, i, "b" * 64, "", "c" * 64, i, text, f"{i:032x}")


def mixed_cases(name, keys, put):
    def drop(key):
        return Delete(name, (key,))

    # Alternate left and right shifts within a column for each final
    # stride. The edge keys and the only non-null value can disappear.
    left = [drop(2), put(3), put(5), drop(10), drop(12), put(21)]
    right = [put(1), drop(6), drop(8), put(13), put(15), drop(20)]
    for moves in (left, right):
        for end in ([], [put(99)], [drop(30)]):
            yield [moves + end]
    yield [[drop(i) for i in reversed(keys)]]
    yield [[put(i) for i in keys]]
    yield [[put(1, True), drop(2)], [drop(1), put(2), put(2, True)], [drop(2)]]
    yield [[drop(10), put(10), drop(10)], [put(10, True), drop(14), put(14)]]
    yield [[put(1), drop(32), put(33)], [drop(1), drop(33), put(32)]]
    for seed in range(64):
        rng = Random(seed)
        changes = [[drop(2)]]
        for _ in range(rng.randint(1, 5)):
            chunk = []
            for _ in range(rng.randint(1, 36)):
                key = rng.randint(1, keys[-1] + 8)
                chunk.append(drop(key) if rng.randrange(2) else put(key, bool(rng.randrange(2))))
            changes.append(chunk)
        yield changes


def compare_history(store, tool, name, base, changes, append, tail=b""):
    log = store / "log.ktl"
    data = MAGIC + b"".join(record(ops) for ops in changes) + tail
    log.write_bytes(data)
    result = subprocess.run([tool, store, "table", name, "1"], capture_output=True, timeout=5)
    general = run(store, "table", name, "1")
    assert result.returncode == general.returncode == 0, (name, result.stderr, general.stderr)
    assert (b"extend history" in result.stderr) == (append and bool(base.rows))
    assert (b"merge history" in result.stderr) == (not append and bool(base.rows))
    assert result.stdout == general.stdout
    expected = apply({name: base}, changes, {name: 1})[name]
    assert result.stdout.decode() == render(expected) and log.read_bytes() == data


def tails(store, tool):
    count = 0
    log = store / "log.ktl"
    for name in ("messages", "reply_turns", "send_tickets", "reply_context", "reply_usage",
                 "activity", "tool_details", "turn_issues", "attachments"):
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
                compare_history(store, tool, name, base, changes, append)
                count += 1
        keys = tuple(range(2, 33, 2))
        base = Table(cols, tuple(tail_row(name, i, i == 2) for i in keys))
        path.write_bytes(encode(base))
        for index, changes in enumerate(mixed_cases(name, keys, put)):
            tail = record([put(1, True)])[:-1] if index % 3 == 0 else b""
            compare_history(store, tool, name, base, changes, False, tail)
            count += 1
        # Both paths still have to validate the order of the entire base.
        path.write_bytes(encode(Table(cols, (tail_row(name, 2), tail_row(name, 1)))))
        for change in (put(3), put(1), Delete(name, (2,))):
            log.write_bytes(MAGIC + record([change]))
            bad = subprocess.run([tool, store, "table", name, "1"], capture_output=True, timeout=5)
            assert bad.returncode == 2 and b"not in key order" in bad.stderr and not bad.stdout
    print(f"reuse: {count} appended and mixed histories matched general replay and Python, bad bases refused")


def exact_capacity(root, store):
    # Leave precisely 32 message rows at the far end of the real slab.
    tool = instrument(root, cells=32 * 5)
    name = "messages"
    path = store / "messages.ktb"
    cols = decode(path.read_bytes()).columns
    base = Table(cols, tuple(tail_row(name, i) for i in range(2, 64, 2)))
    data = encode(base)
    path.write_bytes(data)
    edit = Put(name, 1, tail_row(name, 2, True))
    extra = Put(name, 1, tail_row(name, 3))
    last = Put(name, 1, tail_row(name, 63))
    compare_history(store, tool, name, base, [[edit, extra]], False)
    changes = [edit, extra, last]
    log = store / "log.ktl"
    frame = MAGIC + record(changes)
    log.write_bytes(frame)
    bad = subprocess.run([tool, store, "table", name, "1"], capture_output=True, timeout=5)
    assert bad.returncode == 2 and not bad.stdout and b"ktl: tables exceed reader capacity" in bad.stderr
    assert log.read_bytes() == frame and path.read_bytes() == data
    compare_history(store, tool, name, base, [changes, [Delete(name, (16,))]], False)
    print("reuse: exact cell budget, one row over and a final delete restoring capacity")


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
