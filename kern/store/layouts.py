"""Compare pane writes with Rust and read each result from a fresh process."""
from contextlib import ExitStack
import fcntl
import os
from pathlib import Path
import signal
import tempfile

from compact import fixture, verify_images
from recovery import blocked, compact, instrument, pause, process, refused
from replay import MAGIC, STORE, Delete, Put, Table, apply, encode, read, record, run
from writes import REF, image, tables


INITIAL = (2, 11)
GRID = (13, 21, 5, 2)
SCENES = {INITIAL: (REF / "workspace.out").read_bytes(),
          GRID: (REF / "workspace-grid.out").read_bytes()}


def panes(ids):
    return Table(("position", "thread"), tuple(enumerate(ids)))


def order(ids):
    return ("id\n" + "".join(f"{v}\n" for v in ids)).encode()


def check(store, ids):
    p = run(store, "layout")
    assert (p.returncode, p.stdout, p.stderr) == (0, order(ids), b""), p
    tables(store, {"panes": panes(ids)})
    p = run(store, "workspace")
    if not ids:
        assert (p.returncode, p.stdout, p.stderr) == (
            2, b"", b"store: no saved panes, specify a thread id\n")
        assert run(store, "workspace", *map(str, GRID)).stdout == SCENES[GRID]
        return
    assert p.returncode == 0 and not p.stderr
    if ids in SCENES:
        assert p.stdout == SCENES[ids]
    else:
        assert p.stdout == run(store, "workspace", *map(str, ids)).stdout


def calls(work, retire):
    store = fixture(work, f"layout-{retire}", None)
    current = INITIAL
    check(store, current)
    lines = (REF / "layouts.txt").read_text().splitlines()
    for line in lines:
        command, result, answer = line.split("\t")
        ids = tuple(map(int, answer.split()[1:]))
        before = image(store)
        p = run(store, *command.split())
        if result != "ok":
            assert (p.returncode, p.stdout, p.stderr) == (2, b"", (result + "\n").encode()), p
            assert image(store) == before and current == ids
        else:
            assert (p.returncode, p.stdout, p.stderr) == (0, b"", b""), p
            if current or ids:
                data = image(store)
                assert data.startswith(before or MAGIC)
                log = read(MAGIC + data[len(before or MAGIC):])
                assert len(log.transactions) == 1 and not log.torn
                merged = apply({"panes": panes(current)}, log.transactions, {"panes": 1})
                assert merged == {"panes": panes(ids)}
            else:
                assert image(store) == before
        current = ids
        check(store, current)
        if retire:
            compact(store)
            verify_images(store, {"panes": panes(ids)})
            check(store, current)
    compact(store)
    verify_images(store, {"panes": panes(current)})


def interrupted(work):
    store = fixture(work, "torn-layout", None)
    args = ["save-layout", *map(str, GRID)]
    assert run(store, *args).returncode == 0
    committed = image(store)
    path = store / "log.ktl"
    for i in range(len(committed)):
        path.write_bytes(committed[:i])
        assert run(store, "layout").stdout == order(INITIAL)
        assert run(store, "workspace").stdout == SCENES[INITIAL]
    for bad in ("x", "1.0", "", "9223372036854775808", "-9223372036854775809", "9999"):
        p = run(store, "save-layout", "2", bad)
        assert p.returncode == 2 and not p.stdout and image(store) == committed[:-1], bad
    assert run(store, *args).returncode == 0 and image(store) == committed
    tool = instrument(work)
    for step in range(8):
        copy = fixture(work, f"pane-{step}", committed)
        with process(tool, copy, "compact") as child:
            pause(child, step)
            child.kill()
            assert child.wait(timeout=10) == -signal.SIGKILL
        check(copy, GRID)
        compact(copy)
        verify_images(copy, {"panes": panes(GRID)})


def invalid(work):
    store = fixture(work, "invalid", None)
    path = store / "log.ktl"
    for changes, reason in (
        ([Put("panes", 1, (4, 2)), Delete("panes", (4,))], b"invalid pane position"),
        ([Delete("panes", (-1,))], b"invalid pane position"),
        ([Put("panes", 1, (1, 2))], b"repeated pane thread"),
        ([Put("panes", 1, (1, 9999))], b"unknown pane thread"),
        ([Put("panes", 1, (0, None))], b"unexpected null"),
        ([Put("panes", 1, (0, "2"))], b"Incompatible workspace format"),
    ):
        path.write_bytes(MAGIC + record(changes))
        refused(store, reason)
    # SQLite permits positions with gaps. Reading sorts by position and
    # replacing must remove the old positions as well as the visible IDs.
    path.write_bytes(MAGIC)
    (store / "panes.ktb").write_bytes(encode(Table(("position", "thread"), ((1, 2), (3, 11)))))
    assert run(store, "layout").stdout == order(INITIAL)
    assert run(store, "save-layout", "5").returncode == 0
    check(store, (5,))


def concurrent(work):
    store = fixture(work, "race", None)
    with (store / "lock").open("a+b") as gate, ExitStack() as stack:
        fcntl.flock(gate, fcntl.LOCK_EX)
        # The writer must see an ID removed while it waited for the lock.
        with process(STORE, store, "save-layout", "2", "13") as writer:
            blocked(writer)
            data = MAGIC + record([Delete("threads", (13,))])
            (store / "log.ktl").write_bytes(data)
            fcntl.flock(gate, fcntl.LOCK_UN)
            assert writer.communicate(timeout=10) == (b"", b"FOREIGN KEY constraint failed\n")
            assert writer.returncode == 2 and image(store) == data
        check(store, INITIAL)
        fcntl.flock(gate, fcntl.LOCK_EX)
        (store / "log.ktl").write_bytes(MAGIC)
        readers = [stack.enter_context(process(STORE, store, command))
                   for command in ("layout", "workspace")]
        writer = stack.enter_context(process(STORE, store, "save-layout", *map(str, GRID)))
        for child in [*readers, writer]:
            blocked(child)
        fcntl.flock(gate, fcntl.LOCK_UN)
        for child, allowed in zip(readers, ([order(INITIAL), order(GRID)], SCENES.values()), strict=True):
            out, err = child.communicate(timeout=10)
            assert not err and child.returncode == 0 and out in allowed
        assert writer.communicate(timeout=10) == (b"", b"") and writer.returncode == 0
    check(store, GRID)


if __name__ == "__main__":
    with tempfile.TemporaryDirectory(dir=os.environ["STORE_TMP"]) as directory:
        work = Path(directory)
        calls(work, False)
        calls(work, True)
        interrupted(work)
        invalid(work)
        concurrent(work)
    print("layout: Rust saves, workspace, compaction, interruptions and concurrent access passed")
