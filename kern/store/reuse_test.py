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

from replay import run
from turns import accepted, prepare
from forms.table import parse

HERE = Path(__file__).resolve().parent
TREE = Path(os.environ["SLOP_TREE"])


def instrument(root):
    marker = '    let t=load(put(path,at+n,".ktb"));'
    code = (HERE/"store.kn").read_text()
    assert code.count(marker) == 1
    source = root/"count.kn"
    source.write_text(code.replace(marker, marker + """
    if is(want,n,"messages") { warn("read messages"); }
    if is(want,n,"threads") { warn("read threads"); }"""))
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
        loads = result.stderr.splitlines()
        assert loads.count(b"read messages") == 1 and loads.count(b"read threads") == 1, (args, loads)
        assert len(loads) == 2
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
    print("reuse: ten commands, one decode each of threads and messages")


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
