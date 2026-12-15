"""Interrupt a disposable build at each durable replacement boundary."""
from contextlib import contextmanager
import fcntl
import os
from pathlib import Path
import select
import signal
import subprocess
import tempfile

from compact import BASE, COMMITS, KEYS, LOG, NAMES, compact, fixture, verify_images
from freeze_revisions import snapshot
from replay import HERE, KERN, MAGIC, STORE, Delete, Put, Table, apply, encode, record, render, run
from writes import image, tables


def refused(store, reason):
    before = snapshot(store), image(store)
    inodes = {p: p.lstat().st_ino for p in store.iterdir() if p.name != "lock"}
    p = run(store, "compact")
    assert p.returncode == 2 and not p.stdout and reason in p.stderr, p
    assert (snapshot(store), image(store)) == before
    assert {p: p.lstat().st_ino for p in store.iterdir() if p.name != "lock"} == inodes


def damaged(work):
    store = fixture(work, "damage")
    path = store / "log.ktl"
    setup = MAGIC + record(COMMITS[0])
    for offset in (4, 8, 12, 16, len(setup) - 1):
        data = bytearray(LOG)
        data[offset] ^= 1
        path.write_bytes(data)
        refused(store, b"damaged record before committed data")
    for offset in (4, 8, 12, 16, len(setup) - 1):
        data = bytearray(setup)
        data[offset] ^= 1
        path.write_bytes(data)
        refused(store, b"suspect final record")
    path.write_bytes(b"KTL2" + LOG[4:])
    refused(store, b"newer format")
    # The later valid put must not hide an invalid change.
    valid = Put("prompts", 1, (1, "valid"))
    for bad, reason in (
        (Delete("unknown", (1,)), b"Incompatible workspace format"),
        (Delete("projects", (1,)), b"unsupported table"),
        (Delete("prompts", ("unexpected",)), b"Incompatible workspace format"),
        (Put("prompts", 2, (1, "wide")), b"Incompatible workspace format"),
        (Put("prompts", 1, (1,)), b"Incompatible workspace format"),
        (Put("prompts", 1, (1, b"raw")), b"Incompatible workspace format"),
        (Put("prompts", 1, (1, None)), b"unexpected null"),
    ):
        path.write_bytes(LOG + record([bad, valid]))
        refused(store, reason)
    path.write_bytes(LOG)
    table = store / "thread_speed.ktb"
    original = table.read_bytes()
    for bad, reason in (
        (original[:-1] + bytes([original[-1] ^ 1]), b"checksum mismatch"),
        (encode(Table(("thread", "other"), ())), b"Incompatible workspace format"),
        (encode(Table(("thread", "tier"), ((1, 3),))), b"Incompatible workspace format"),
        (encode(Table(("thread", "tier"), ((1, None),))), b"null in table"),
        (encode(Table(("thread", "tier"), ((2, "a"), (1, "b")))), b"keys out of order"),
    ):
        table.write_bytes(bad)
        refused(store, reason)
    table.unlink()
    refused(store, b"missing compaction table")
    for target in (table, path):
        saved = target.with_suffix(".saved")
        if target == table:
            saved.write_bytes(original)
        else:
            target.rename(saved)
        target.symlink_to(saved)
        refused(store, b"regular workspace file")
        assert target.is_symlink()
        target.unlink()
        target.hardlink_to(saved)
        refused(store, b"unsafe compaction target")
        saved.unlink()


def stale(work):
    store = fixture(work, "stale")
    first = store / ".compact.0"
    first.write_bytes(b"left over")
    second = store / ".compact.1"
    second.symlink_to("log.ktl")
    (store / ".compact.2").mkdir()
    for i in range(3, 64):
        (store / f".compact.{i}").touch()
    refused(store, b"too many stale")
    (store / ".compact.63").unlink()
    compact(store)
    verify_images(store, apply(BASE, COMMITS, KEYS))
    assert first.read_bytes() == b"left over" and second.readlink() == Path("log.ktl")
    assert not (store / ".compact.63").exists()


def instrument(work, source=None):
    # Only the test binary waits for a byte after each operation. The
    # original command, file descriptors, lock and durable writes run as usual.
    if source is None:
        source = (HERE / "store.kn").read_text()
    start = source.index("  proc install(")
    end = source.index("  proc compact_cmd(")
    lines = source[start:end].splitlines(keepends=True)
    steps = ("write(fd,", "try sync(fd)", "try rename(", "try sync(directory)")
    matches = [i for i, line in enumerate(lines) if line.strip().startswith(steps)]
    assert len(matches) == len(steps)
    for i, step in zip(matches, steps, strict=True):
        assert lines[i].strip().startswith(step)
        lines[i] += '''    write(1,head,0,put(head,0,"."));
    if read(0,head,0,1)!=1 { fail("missing test acknowledgement"); }
'''
    task, tool = work / "interrupt.kn", work / "interrupt"
    task.write_text(source[:start] + "".join(lines) + source[end:])
    subprocess.run([os.environ["KERN"], "build", task, "--include", KERN,
                    "--io", "--files", "--no-solver", "-o", tool], check=True, timeout=60)
    return tool


@contextmanager
def process(tool, store, *args):
    with subprocess.Popen([tool, store, *args], stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                          stderr=subprocess.PIPE, bufsize=0) as child:
        try:
            yield child
        finally:
            if child.poll() is None:
                child.kill()
            child.wait(timeout=10)


def pause(child, step):
    if step:
        child.stdin.write(b"+" * step)
    for _ in range(step + 1):
        assert select.select([child.stdout], [], [], 10)[0], step
        assert child.stdout.read(1) == b".", step


def interrupted(work, tool):
    expected = apply(BASE, COMMITS, KEYS)
    total = 4 * (len(NAMES) + 1)
    for step in range(total):
        with tempfile.TemporaryDirectory(dir=work) as folder:
            store = fixture(Path(folder), "restart")
            old = {p: p.stat().st_ino for p in store.glob("*.ktb")}
            with process(tool, store, "compact") as child:
                pause(child, step)
                child.kill()
                assert child.wait(timeout=10) == -signal.SIGKILL
            installed = sum(p.stat().st_ino != ino for p, ino in old.items())
            assert installed == min(len(NAMES), (step + 2) // 4), step
            assert image(store) == (LOG if step < total - 2 else MAGIC), step
            staged = store / ".compact.0"
            assert staged.exists() == (step % 4 < 2), step
            if staged.exists():
                saved = staged.read_bytes()
            tables(store, expected)
            compact(store)
            verify_images(store, expected)
            if step % 4 < 2:
                assert staged.read_bytes() == saved
    print(f"recovery: {total} interrupted table and log replacements passed")


def resume_write(work, tool):
    # Kill the compactor just after the log rename, then make a real
    # conditional undo the first operation after restart.
    setup = MAGIC + record(COMMITS[0])
    store = fixture(work, "resume", setup)
    steps = 4 * (len({op.table for op in COMMITS[0]}) + 1)
    with process(tool, store, "compact") as child:
        pause(child, steps - 2)
        child.kill()
        assert child.wait(timeout=10) == -signal.SIGKILL
    assert image(store) == MAGIC
    p = run(store, "undo", "2", "2")
    assert (p.returncode, p.stdout, p.stderr) == (0, b"", b"")
    expected = apply(BASE, COMMITS[:2], KEYS)
    tables(store, expected)
    compact(store)
    verify_images(store, expected)


def blocked(child):
    # A reader that bypassed the lock could fill its output pipe and
    # block there. Check for output as well as early termination.
    ready, _, _ = select.select([child.stdout, child.stderr], [], [], 0.1)
    assert not ready and child.poll() is None, child.args


def concurrent(work, tool):
    setup = MAGIC + record(COMMITS[0])
    store = fixture(work, "concurrent", setup)
    before = apply(BASE, COMMITS[:1], KEYS)
    after = apply(BASE, COMMITS[:2], KEYS)
    # Hold the exclusive lock across the first table rename.
    with process(tool, store, "compact") as child:
        pause(child, 2)
        with process(STORE, store, "table", "messages", "1") as reader, \
                process(STORE, store, "undo", "2", "2") as writer:
            blocked(reader)
            blocked(writer)
            remaining = 4 * (len({op.table for op in COMMITS[0]}) + 1) - 3
            assert child.communicate(b"+" * (remaining + 1), timeout=10) == (b"." * remaining, b"")
            assert child.returncode == 0
            answer, err = reader.communicate(timeout=10)
            assert reader.returncode == 0 and not err
            assert answer in [render(t["messages"]).encode() for t in (before, after)]
            assert writer.communicate(timeout=10) == (b"", b"") and writer.returncode == 0
    tables(store, after)
    compact(store)
    verify_images(store, after)

    # A waiting compactor must load the log after the preceding writer.
    waiting = fixture(work, "waiting", setup)
    with (waiting / "lock").open("a+b") as gate:
        fcntl.flock(gate, fcntl.LOCK_EX)
        with process(STORE, waiting, "compact") as child:
            blocked(child)
            (waiting / "log.ktl").write_bytes(setup + record(COMMITS[1]))
            fcntl.flock(gate, fcntl.LOCK_UN)
            assert child.communicate(timeout=10) == (b"", b"") and child.returncode == 0
    verify_images(waiting, after)


if __name__ == "__main__":
    with tempfile.TemporaryDirectory(dir=os.environ["STORE_TMP"]) as directory:
        work = Path(directory)
        damaged(work)
        stale(work)
        tool = instrument(work)
        interrupted(work, tool)
        resume_write(work, tool)
        concurrent(work, tool)
    print("recovery: damage, unsupported changes, stale files and concurrent access passed")
