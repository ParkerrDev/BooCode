"""Drive real pane transactions through an isolated keyboard and pointer."""
from pathlib import Path
import shutil
import struct
import sys
import tempfile

from private_window_test import session, window
from project_window_test import contents, REF
from wayland_test import expect, message
from workspace_window_test import projects


def setup(root, name):
    db = shutil.copytree(REF/"store", root/name)
    return db, ["--workspace", db, "--recovery", root/(name+"-edits"), "--slot", "1"]


def layout(program, db, *ids):
    got = projects(program, db, "layout").split()
    assert got == [b"id", *(str(i).encode() for i in ids)], got


def private_layout(program, db, args, focused, *expected, slot=1):
    identity = (db/"sync-id").read_bytes().hex()
    revision = int(session(program, args[3], b"list\n", identity, slot).splitlines()[0].split()[2])
    request = f"read-view {revision}\n".encode()
    _, header, data = session(program, args[3], request, identity, slot).split(b"\n", 2)
    assert header == f"editors {revision} {len(data)}".encode(), header
    focus, _, _, _, _, count, primary, last = struct.unpack_from("<QIIIIIIQ", data)
    assert len(data) == 40+80*count and primary == int(slot == 1) and last > 0
    assert focus == focused, (focus, focused)
    panes = []
    for project, thread, parent, size, number, provider in struct.iter_unpack("<QQQII48s", data[40:]):
        assert size <= 48 and not any(provider[size:]) and (thread == 0 or size == 0)
        panes.append((project, thread, parent, number))
    assert tuple(panes) == expected, (panes, expected)


def pointer(w, x, y):
    w.peer.sendall(message(3, 0, 3))
    expect(w.peer, message(3, 0, 7))
    w.peer.sendall(message(7, 0, 9, 8, x*256, y*256) + message(7, 3, 10, 11, 272, 1)
                   + message(7, 3, 12, 13, 272, 0))
    return w.frame()


def keyboard(program, root):
    db, args = setup(root, "actions")
    with window(program, root, None, args=args) as w:
        w.key(3, 4)
        w.key(30)
        selected = w.key(105, 1)
        blocked = w.key(17, 4)
        assert blocked != selected and blocked[26*4480:] == selected[26*4480:]
        layout(program, db, 2, 11)
        w.key(20, 4)
        layout(program, db, 2, 11)
        w.key(3, 4)
        w.key(20, 5)
        layout(program, db, 2, 11)
        w.key(20, 4)
        layout(program, db, 2, 11)
        w.key(2, 4)
        w.key(17, 4)
        layout(program, db, 11)
        w.key(48)
        w.key(19, 4)
        w.ping()
        w.close()
    identity = (db/"sync-id").read_bytes().hex()
    rows = session(program, args[3], b"list\n", identity)
    assert b"1 11 0 2 1 1 1\nb" in rows, rows
    private_layout(program, db, args, 2, (1, 11, 0, 2), (1, 0, 0, 3), (1, 0, 11, 4))
    print("PASS focus, unsent guard, split, delegate, full guard, close, selection handover and reload")


def clicks(program, root):
    for name, x, y, expected in (("sidebar", 114, 286, (59, 11)), ("split", 999, 26, (2, 11)),
                                 ("close", 664, 83, (11,)), ("fork", 338, 321, (2, 11, 61))):
        db, args = setup(root, name)
        with window(program, root, None, args=args) as w:
            changed = pointer(w, x, y)
            assert changed != w.initial, name
            layout(program, db, *expected)
            w.ping()
            w.close()
        if name == "split":
            private_layout(program, db, args, 3, (1, 2, 0, 1), (1, 11, 0, 2), (1, 0, 0, 3))
    print("PASS pointer selects an existing thread, splits, closes and forks a message")


def stale(program, root):
    db, args = setup(root, "stale")
    with window(program, root, None, args=args) as w:
        projects(program, db, "save-layout", "11", "2")
        before = contents(db)
        refused = w.key(49, 4)
        assert refused != w.initial and refused[26*4480:] == w.initial[26*4480:]
        assert contents(db) == before
        w.key(19, 4)
        w.key(49, 4)
        layout(program, db, 11)
        w.peer.sendall(message(10, 1))
        out, err = w.child.communicate(timeout=10)
        assert not w.child.returncode and not out and b"Stale shared pane layout." in err, err
    private_layout(program, db, args, 2, (1, 11, 0, 1), (1, 0, 0, 2))
    print("PASS stale order leaves original view and files intact until reload")


def identity(program, root):
    db, args = setup(root, "identity")
    with window(program, root, None, args=args) as w:
        raw = (db/"sync-id").read_bytes()
        (db/"sync-id").write_bytes(bytes(b ^ 255 for b in raw))
        before = contents(db)
        for key in (20, 19):
            refused = w.key(key, 4)
            assert refused[26*4480:] == w.initial[26*4480:] and contents(db) == before
        w.peer.sendall(message(10, 1))
        out, err = w.child.communicate(timeout=10)
        assert not w.child.returncode and not out and err.count(b"Workspace identity changed") == 2, err
    print("PASS replacement workspace with identical pane IDs rejects edit and reload")


def relocated(program, root):
    folder = root/"relocated"
    folder.mkdir()
    for item in program.parent.iterdir():
        if item.name in (program.name, "store", "projects", "session") or item.name.startswith(program.name+"."):
            shutil.copy2(item, folder/item.name)
    return folder


def uncertain(program, root):
    db, args = setup(root, "uncertain")
    folder = relocated(program, root)
    # Keep the actual transaction and its pipes, but report a failed exit
    # to the window after the real store successfully writes its log.
    worker = folder/"store"
    worker.rename(folder/"real-store")
    worker.write_text('#!/bin/sh\n"${0%/*}/real-store" "$@" || exit 2\nexit 75\n')
    worker.chmod(0o700)
    with window(folder/program.name, root, None, args=args) as w:
        warning = w.key(17, 4)
        assert warning != w.initial and warning[26*4480:] == w.initial[26*4480:]
        layout(program, db, 11)
        (folder/"real-store").replace(worker)
        # Restore the original order to prove the uncertainty guard is
        # independent of the store's stale pane check.
        projects(program, db, "save-layout", "2", "11")
        assert w.key(17, 4) == warning
        layout(program, db, 2, 11)
        w.key(19, 4)
        w.key(17, 4)
        layout(program, db, 11)
        w.close()
    print("PASS ambiguous exit after real commit prevents retries until verified reload")


def cancelled(program, root):
    db, args = setup(root, "refused")
    folder = relocated(program, root)
    with window(folder/program.name, root, None, args=args) as w:
        before = contents(db)
        w.ping()
        (folder/program.name).unlink()
        refused = w.key(17, 4)
        assert refused[26*4480:] == w.initial[26*4480:] and before == contents(db)
        shutil.copy2(program, folder/program.name)
        w.key(17, 4)
        layout(program, db, 11)
        w.peer.sendall(message(10, 1))
        out, err = w.child.communicate(timeout=10)
        assert not w.child.returncode and not out and b"cancelled" in err, err
    print("PASS failed replacement renderer cancels staged write, retry succeeds")


def refresh(program, root):
    db, args = setup(root, "refresh")
    with window(program, root, None, args=args) as w:
        w.key(20, 4)
        w.key(30)
        w.key(2, 4)
        projects(program, db, "save-layout", "11", "2")
        before = contents(db)
        w.key(49, 4)
        assert contents(db) == before
        w.key(19, 4)
        assert contents(db) == before
        w.key(49, 4)
        layout(program, db, 11)
        w.peer.sendall(message(10, 1))
        out, err = w.child.communicate(timeout=10)
        assert not w.child.returncode and not out and err == b"Stale shared pane layout.\n", err
    private_layout(program, db, args, 2, (1, 11, 0, 1), (1, 0, 0, 2), (1, 0, 0, 3))
    identity = (db/"sync-id").read_bytes().hex()
    assert b"1 0 0 3 1 1 1\na" in session(program, args[3], b"list\n", identity)
    print("PASS primary refresh follows the moved thread and keeps the other blank draft")


def refreshed_fork(program, root):
    db, args = setup(root, "fork")
    with window(program, root, None, args=args) as w:
        w.key(20, 4)
        w.key(17, 4)
        layout(program, db, 2, 11)
        pointer(w, 338, 321)
        layout(program, db, 2, 11, 61)
        w.close()
    private_layout(program, db, args, 3, (1, 2, 0, 1), (1, 11, 0, 2), (1, 61, 0, 3))
    print("PASS fork still creates a concrete thread after the last blank closes")


def occupied_refresh(program, root, files):
    import subprocess
    from send_window_test import fixture
    db, args = fixture(program, root, ids=(61,))
    with window(program, root, None, args=args) as w:
        w.key(49, 4)
        layout(program, db)
        if not files:
            w.key(30)
        w.close()
    identity = (db/"sync-id").read_bytes().hex()
    if files:
        note = root/"file.txt"
        note.write_bytes(b"sole attachment")
        cmd = [program.with_name("store"), db, "desktop-blank-local", "0", "3", "1", identity, args[3], "1"]
        metadata = subprocess.run(cmd, input=bytes(68)+bytes(note), check=True, capture_output=True, timeout=10).stdout
        assert metadata[:4] == struct.pack("<I", 1)
        note.unlink()
        image, = args[3].glob("*.desktop.1.blank.*")
        original = image.read_bytes()
    with window(program, root, None, args=args) as w:
        projects(program, db, "save-layout", "61")
        before = contents(db)
        refused = w.key(19, 4)
        assert refused != w.initial and contents(db) == before
        w.peer.sendall(message(10, 1))
        out, err = w.child.communicate(timeout=10)
        assert not w.child.returncode and not out and err == b"A private draft occupies a changed pane.\n", err
    private_layout(program, db, args, 1, (3, 0, 0, 1))
    if files:
        assert image.read_bytes() == original and b"sole attachment" in original
        assert subprocess.run(cmd, input=bytes(68), check=True, capture_output=True, timeout=10).stdout == metadata
    else:
        assert b"3 0 0 1 1 1 1\na" in session(program, args[3], b"list\n", identity)
    print("PASS primary refresh refused a collision with", "a file-only selection" if files else "unsent text")


if __name__ == "__main__":
    program = Path(sys.argv[1]).absolute()
    for test in (keyboard, clicks, stale, identity, cancelled, uncertain, refresh, refreshed_fork):
        with tempfile.TemporaryDirectory(dir="/tmp") as folder:
            test(program, Path(folder))
    for files in (False, True):
        with tempfile.TemporaryDirectory(dir="/tmp") as folder:
            occupied_refresh(program, Path(folder), files)
