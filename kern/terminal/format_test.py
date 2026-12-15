"""Check native terminal startup against disposable current and future workspaces."""
import fcntl
import os
from pathlib import Path
import select
import subprocess
import sys

from compare import QUIT, synthetic
import delivery_test as d
from editor_test import RELOAD, saved
from providers_test import setup_cli
from pty_test import LEAVE, read_until, window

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
    for name, width in (("provider_profiles", 8), ("provider_choices", 2),
                        ("provider_args", 2), ("send_tickets", 13)):
        extra = db / (name + ".ktb")
        paths.append(extra)
        extra.write_bytes(b"KTB1" + bytes([width]))
    native(db, b"", "--check-format")
    for path in paths:
        data = path.read_bytes()
        path.write_bytes(b"KTB9" + data[4:])
        native(db, FUTURE)
        path.write_bytes(data[:4] + bytes([data[4]+1]) + data[5:])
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
    print("opening: 91 newer tables, 91 changed widths, log prefixes, FIFO and missing threads")


def refused(args, reason=FUTURE):
    with window(d.CLI, *args) as w:
        assert w.child.wait(timeout=6) == 2
        assert w.child.stderr.read() == b"P3 Code: " + reason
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
    assert not child.with_suffix(".ran").exists()
    print("opening: viewer, editor and configured delivery stopped before PTY, identity and private slot")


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


if __name__ == "__main__":
    parent = Path(sys.argv[1]).resolve()
    d.BIN = parent / ".build"
    root = parent / "workspace-versions"
    root.mkdir()
    setup_cli(root)
    headers(root)
    modes(root)
    recheck(root)
