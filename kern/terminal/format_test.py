"""Check native terminal startup against disposable current and future workspaces."""
from contextlib import ExitStack
import fcntl
import os
from pathlib import Path
import select
import shutil
import subprocess
import sys

from compare import QUIT, synthetic
import delivery_test as d
from editor_test import RELOAD, saved, terminal
from providers_test import competing_writer, setup_cli
from pty_test import LEAVE, read_until, window
sys.path.append(str(Path(__file__).resolve().parents[1] / "store"))
from forms.log import Delete, MAGIC, Put, record
from schema_cases import OPTIONAL, future_files, optional, renamed, retyped, typed_tables, wrong_last

FUTURE = b"This workspace uses a newer format. Update P3 Code before opening it.\n"


def contents(folder):
    if not folder.exists():
        return None
    def item(p):
        meta = p.lstat()
        return (meta.st_ino, meta.st_size, meta.st_mtime_ns, meta.st_ctime_ns,
                p.read_bytes() if p.is_file() else None)
    return (item(folder), {p.name: item(p) for p in folder.iterdir()})


def native(store, reason, *args):
    before = contents(store)
    call = subprocess.run([d.BIN / "terminal", store, *args], input=b"", capture_output=True, timeout=5)
    assert call.returncode == (2 if reason else 0) and not call.stdout, call
    assert reason in call.stderr and len(call.stderr.splitlines()) == bool(reason), call
    assert contents(store) == before


def headers(root):
    db = synthetic(root, "formats")
    paths = list(db.glob("*.ktb"))
    assert len(paths) == 87 and not (db / "lock").exists()
    for name in OPTIONAL:
        extra = db / (name + ".ktb")
        paths.append(extra)
        extra.write_bytes(optional(name))
    native(db, b"", "--check-format")
    fields = dict(typed_tables())
    for path in paths:
        data = path.read_bytes()
        path.write_bytes(b"KTB9" + data[4:])
        native(db, FUTURE)
        path.write_bytes(data[:4] + bytes([data[4]+1]) + data[5:])
        native(db, b"Incompatible", "--check-format")
        path.write_bytes(renamed(data))
        native(db, b"Incompatible", "--check-format")
        path.write_bytes(wrong_last(data, fields[path.stem]))
        native(db, b"Incompatible", "--check-format")
        path.write_bytes(data)
    log = db / "log.ktl"
    for n in range(5):
        log.write_bytes(b"KTL1"[:n])
        native(db, b"", "--check-format")
    log.write_bytes(b"KTL2")
    native(db, FUTURE)
    log.unlink()
    os.mkfifo(log)
    native(db, b"regular workspace file")
    log.unlink()
    (db / "threads.ktb").unlink()
    native(db, b"No thread table")
    print("opening: 92 newer tables, 92 changed widths, 92 renamed columns, 92 changed types, log prefixes, FIFO and missing threads")


def refused(args, reason=FUTURE):
    with window(d.CLI, *args) as w:
        assert w.child.wait(timeout=6) == 2
        err = w.child.stderr.read()
        assert err == b"P3 Code: " + reason, (args, err, reason)
        assert not select.select([w.master], [], [], 0)[0]  # No raw mode or alternate screen.


def modes(root):
    store = synthetic(root, "future")
    private = root / "private"
    child = root / "child"
    child.write_text('#!/bin/sh\ntouch "$0.ran"\nexit 1\n')
    child.chmod(0o700)
    args = ([store], ["--edit", private, store], d.args(store, private, 2, child=child))
    for name, replaced in (("reply_usage.ktb", b"KTB2"), ("log.ktl", b"KTL2"),
                           ("provider_profiles.ktb", b"KTB4"), ("send_tickets.ktb", b"KTB9")):
        path = store / name
        old = path.read_bytes() if path.exists() else None
        path.write_bytes(replaced)
        before = contents(store)
        for command in args:
            refused(command)
            assert contents(store) == before and not private.exists()
        if old is None:
            path.unlink()
        else:
            path.write_bytes(old)
    for path, data in future_files(store):
        assert not path.exists()
        path.write_bytes(data)
        before = contents(store)
        for command in args:
            refused(command, b"Incompatible workspace format. Check your P3 Code version before opening it.\n")
            assert contents(store) == before and not private.exists()
        path.unlink()
    usage = store / "reply_usage.ktb"
    usage.write_bytes(retyped(usage.read_bytes()))
    before = contents(store)
    for command in args:
        refused(command, b"Incompatible workspace format. Check your P3 Code version before opening it.\n")
        assert contents(store) == before and not private.exists()
    assert not child.with_suffix(".ran").exists()
    print("opening: viewer, editor and configured delivery stopped before PTY, identity and private slot")


def invalid_rows(root):
    store = synthetic(root, "bad-rows")
    (store / "lock").touch(mode=0o600)
    private = root / "bad-rows-private"
    child = root / "unreachable"
    child.write_text('#!/bin/sh\ntouch "$0.ran"\nexit 1\n')
    child.chmod(0o700)
    commands = ([store], ["--edit", private, store], d.args(store, private, 2, child=child))
    for table, bad, good, reason in (
        ("threads", (2, 1, None, "bad", "Codex", "gone", None),
         (2, 1, None, "ok", "Codex", "idle", None), b"invalid stored value"),
        ("messages", (1, 2, "unknown", "bad", None),
         (1, 2, "assistant", "ok", None), b"invalid stored value"),
        ("reply_context", (1, -1, 0), (1, 0, 0), b"invalid reply context"),
        ("panes", (4, 2), None, b"invalid pane position"),
    ):
        reset = Put(table, 1, good) if good else Delete(table, (bad[0],))
        log = store / "log.ktl"
        log.write_bytes(MAGIC + record([Put(table, 1, bad)]) + record([reset]))
        before = contents(store)
        for command in commands:
            refused(command, b"store: " + reason + b"\n")
            assert contents(store) == before and not private.exists()
        log.unlink()
    assert not child.with_suffix(".ran").exists()
    assert not (store / "sync-id").exists()
    with window(d.CLI, store) as w:
        w.screen()
        w.finish(0, QUIT)
    print("opening: hidden invalid rows stopped all three modes before raw mode or private allocation")


def long_reload(root):
    # Two copies would exceed the 262,144 decoded change limit.
    store = synthetic(root, "long-history")
    log = store / "log.ktl"
    log.write_bytes(MAGIC + record([Delete("analysis_cache", (1,))]*2048)*65)
    (store / "lock").touch(mode=0o600)
    before = contents(store)
    with window(d.CLI, store) as w:
        w.screen()
        w.screen(RELOAD, marker=b"Reloaded")
        w.finish(0, QUIT)
    assert contents(store) == before
    print("opening: 133120 committed changes on first load and refresh without a second decoded image")


def recheck(root):
    store = synthetic(root, "previous")
    private = root / "drafts"
    args = ["--edit", private, store, "2"]
    with window(d.CLI, *args) as w:
        w.screen()
        w.screen(b"retained")
        w.finish(0, QUIT)
    assert saved(private, store)[2][-1] == "retained"
    before = contents(private)
    log = store / "log.ktl"
    with (store / "lock").open("rb") as lock:
        fcntl.flock(lock, fcntl.LOCK_EX)
        with window(d.CLI, *args) as w:
            try:
                w.child.wait(timeout=.2)
                raise AssertionError("ignored exclusive writer")
            except subprocess.TimeoutExpired:
                pass
            log.write_bytes(b"KTL3")
            previous = contents(store)
            fcntl.flock(lock, fcntl.LOCK_UN)
            assert w.child.wait(timeout=5) == 2 and w.child.stderr.read() == b"P3 Code: " + FUTURE
            assert not select.select([w.master], [], [], 0)[0]
    assert contents(private) == before and contents(store) == previous
    log.unlink()
    with window(d.CLI, store) as w:
        w.screen()
        log.write_bytes(b"KTL2")
        previous = contents(store)
        os.write(w.master, RELOAD)
        assert read_until(w.master, LEAVE) == LEAVE
        assert w.child.wait(timeout=5) == 2 and w.child.stderr.read() == b"P3 Code: " + FUTURE
    assert contents(store) == previous and contents(private) == before
    print("opening: competing writer, private recovery unchanged, future version on reload restored PTY")


def first_editors(root):
    store = synthetic(root, "first")
    private = root / "concurrent"
    args = ["--edit", private, "--slot"]
    lock = store / "lock"
    lock.touch()
    with lock.open("rb") as gate:
        fcntl.flock(gate, fcntl.LOCK_EX)
        with window(d.CLI, *args, "1", store, "2") as first, \
                window(d.CLI, *args, "2", store, "2") as second:
            assert not select.select([first.master, second.master], [], [], .2)[0]
            assert not (store / "sync-id").exists() and not private.exists()
            fcntl.flock(gate, fcntl.LOCK_UN)
            for w in (first, second):
                w.screen()
            competing_writer(store, False)
            identity = (store / "sync-id").read_bytes()
            assert len(identity) == 16
            assert d.command(store, "workspace-id") == identity.hex().encode()+b"\n"
            first.screen(b"first")
            second.screen(b"second")
            first.finish(0, QUIT)
            second.finish(0, QUIT)
    assert saved(private, store, 1)[2][-1] == "first"
    assert saved(private, store, 2)[2][-1] == "second"
    assert (store / "sync-id").read_bytes() == identity
    assert not list(store.glob(".compact.*"))
    print("opening: racing first editors shared one store identity and retained distinct drafts")


def pipe(stack):
    reader, writer = os.pipe()
    return (stack.enter_context(os.fdopen(reader, "rb", buffering=0)),
            stack.enter_context(os.fdopen(writer, "wb", buffering=0)))


def locked_slot(root):
    # Feed the real renderer a slot greeting slowly or incorrectly. It
    # must retain the workspace lock while reserving and release on error.
    store = synthetic(root, "locked")
    identity = d.command(store, "workspace-id")
    before = contents(store)
    for data in (b"ready 1 0 0\n", b"reserved 17\n", b"r"*64, b"reser"):
        with ExitStack() as stack:
            source, tx = pipe(stack)
            rx, sink = pipe(stack)
            task = stack.enter_context(subprocess.Popen(
                [d.BIN/"terminal", store, "--edit", str(tx.fileno()), str(rx.fileno()), "--open"],
                stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.PIPE,
                pass_fds=(tx.fileno(), rx.fileno())))
            try:
                tx.close()
                rx.close()
                assert select.select([task.stdout], [], [], 3)[0]
                assert task.stdout.read(33) == identity
                competing_writer(store, True)
                assert sink.write(data) == len(data)
                if data == b"reser":
                    try:
                        task.wait(timeout=.2)
                        raise AssertionError("did not wait for the rest of the greeting")
                    except subprocess.TimeoutExpired:
                        competing_writer(store, True)
                assert task.wait(timeout=7) == 2
                assert not task.stdout.read() and b"session" in task.stderr.read()
            finally:
                if task.poll() is None:
                    task.kill()
        competing_writer(store, False)
        assert contents(store) == before
    print("opening: bad slot, stale greeting, oversized and stalled replies all released the store")


def faults(root):
    store = synthetic(root, "faults")
    private = root / "unallocated"
    path = store / "sync-id"
    (store / "lock").touch()
    for bad in (b"", b"0"*15, b"0"*17):
        path.write_bytes(bad)
        before = contents(store)
        refused(["--edit", private, store], b"store: invalid workspace identity\n")
        assert contents(store) == before and not private.exists()
    path.unlink()
    os.mkfifo(path)
    refused(["--edit", private, store], b"Expected a regular workspace file.\n")
    path.unlink()
    # A stale staging file belongs to the store. The opener must skip it.
    spare = store / ".compact.0"
    spare.write_bytes(b"earlier")
    with window(d.CLI, "--edit", private, store, "2") as w:
        w.screen()
        w.screen(b"untouched")
        before = contents(private)
        path.unlink()
        os.mkfifo(path)
        os.write(w.master, RELOAD)
        assert read_until(w.master, LEAVE) == LEAVE
        assert w.child.wait(timeout=4) == 2
    assert spare.read_bytes() == b"earlier"
    assert contents(private) == before
    print("opening: bad identities, stale publication files and identity replacement on reload")


def no_helpers(root):
    # Start from a new lock-less fixture, with no store CLI available.
    tools = root / "minimal"
    binary = tools / ".build"
    binary.mkdir(parents=True)
    shutil.copyfile(d.CLI / "terminal.py", tools / "terminal.py")
    for name in ("terminal", "session"):
        (binary / name).symlink_to(d.BIN / name)
    store = synthetic(root, "minimal-store")
    private = root / "minimal-session"
    with window(tools, store) as w:
        w.screen()
        w.finish(0, QUIT)
    assert not (store / "sync-id").exists()
    with window(tools, "--edit", private, store, "2") as w:
        w.screen()
        w.screen(b"text")
        w.finish(0, QUIT)
    assert saved(private, store)[2][-1] == "text"
    print("opening: viewer and first edit succeeded with only the renderer and the slot worker")


if __name__ == "__main__":
    parent = Path(sys.argv[1]).resolve()
    d.BIN = parent / ".build"
    root = parent / "workspace-versions"
    root.mkdir()
    setup_cli(root)
    headers(root)
    modes(root)
    invalid_rows(root)
    long_reload(root)
    recheck(root)
    no_helpers(root)
    first_editors(root)
    faults(root)
    locked_slot(root)
