"""Rewind the same completed local turn in a Rust PTY and the Kern desktop host."""
from contextlib import closing
from hashlib import sha256
import json
from math import ceil
import os
from pathlib import Path
import platform
import runpy
import sqlite3
from statistics import median
import subprocess
import sys
from tempfile import TemporaryDirectory
from time import perf_counter_ns

from catalog_test import click
from host import HERE, Workspace, connect
from panes_test import check_order, store
from rewind import Rewind
from rewind_test import rows
from search import Search

ROOT = HERE.parents[1]
TARGET = ROOT / os.environ.get("CARGO_TARGET_DIR", "target")
RUST = TARGET / "release/omarchycode"
IMPORT = TARGET / "debug/examples/store_import"
BENCH = ROOT / "bin/bench-rewind"
TERMINAL = runpy.run_path(str(BENCH))["terminal"]


def prepare(root, count):
    env = dict.fromkeys(("HOME", "TASTO_HOME", "PBRAINCODE_HOME", "OMARCHYCODE_HOME"), str(root))
    env.update(PATH=os.defpath, TERM="xterm-256color", LC_ALL="C.UTF-8")
    options = dict(cwd=root, env=env)
    provider = dict(name="Echo", command="sh", args=[
        "-c", 'cat >/dev/null; echo called >>"$TASTO_HOME/calls"; printf omitted'])
    (root/"providers.json").write_text(json.dumps([provider]))
    subprocess.check_output([RUST, "new", "1", "Echo"], timeout=8, **options)
    prefix = [("assistant" if i % 2 else "user", f"{i:04d}" + "x"*252) for i in range(count)]
    with closing(sqlite3.connect(root/"state.db")) as db:
        db.create_function("reusable", 1, lambda text: 1)
        with db:
            db.executemany("INSERT INTO messages(thread,role,body) VALUES(1,?,?)", prefix)
    subprocess.check_output([RUST, "send", "1", "mistake"], timeout=8, **options)
    scene = Workspace(root/"native", editable=True)
    subprocess.check_output([IMPORT, root/"state.db", scene.directory], timeout=10, **options)
    store(scene, "save-layout", 1)
    return scene, options, (prefix + [("user", "mistake"), ("assistant", "omitted")], prefix)


def desktop(scene):
    owner = Rewind(Search(scene))
    with connect(scene) as source:
        start = perf_counter_ns()
        page = owner.open(source)
        reviewed = perf_counter_ns()
        try:
            assert any(n.text == "mistake" for n in page.window.tree)
            pressed = perf_counter_ns()
            name, target = click(page.window, "rewind-confirm")
            assert name == "confirm-rewind"
            with closing(owner.confirm(page, source, target)) as result:
                end = perf_counter_ns()
                assert result.window.active == 1 and result.window.record()[1] == b""
        finally:
            owner.close(page)
    return reviewed-start, end-pressed


def trial(root, count, rust_first):
    scene, options, expected = prepare(root, count)
    if rust_first:
        elapsed = TERMINAL(RUST, options)
    review, confirm = desktop(scene)
    if not rust_first:
        elapsed = TERMINAL(RUST, options)
    check_order(scene, 2)
    with closing(sqlite3.connect(root/"state.db")) as db:
        assert db.execute("SELECT count(*) FROM threads").fetchone() == (2,)
        assert len(rows(scene, "table", "threads", 1)) == 2
        for thread, history in enumerate(expected, 1):
            query = "SELECT role,body FROM messages WHERE thread=? ORDER BY id"
            assert db.execute(query, (thread,)).fetchall() == history
            assert [r[1:3] for r in rows(scene, "messages", thread)] == history
    assert (root/"calls").read_text() == "called\n"
    return round(elapsed*1e6), review, confirm


def measure():
    print("table executables {\nname sha256 architecture kernel")
    for path in (RUST, IMPORT, BENCH, HERE/"build/desktop", HERE/"build/rewind", HERE/"build/store"):
        digest = sha256(path.read_bytes()).hexdigest()
        print(f'"{path.name}" "{digest}" "{platform.machine()}" "{platform.release()}"')
    print("}\ntable rewind_samples {\ngroup pair messages rust_first terminal_ns review_ns confirmation_ns")
    for group in range(2):
        samples = {2: [], 1000: []}
        for pair in range(21):
            sizes = (2, 1000) if (pair+group) % 2 == 0 else (1000, 2)
            for size in sizes:
                first = (pair+group) % 2
                with TemporaryDirectory() as temp:
                    values = trial(Path(temp), size, first)
                print(group+1, pair, size, first, *values, flush=True)
                if pair:
                    samples[size].append(values)
        for size, sample in samples.items():
            for key, data in zip(("Rust PTY", "Kern review", "Kern confirmation"), zip(*sample)):
                p95 = sorted(data)[ceil(.95*len(data))-1]
                print(group+1, size, key, f"{median(data)/1e6:.3f} / {p95/1e6:.3f} ms", file=sys.stderr)
    print("}")


if __name__ == "__main__":
    measure()
