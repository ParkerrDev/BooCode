"""Private Wayland checks for parked editors and sidebar navigation."""
from pathlib import Path
import os
import subprocess
import sys
import tempfile

from clipboard_window_test import bind, offer, transfer
from pane_window_test import setup, layout, contents, projects, private_layout
from private_window_test import session, window, message, expect, close_prompt, confirm_discard


def mouse(w):
    w.peer.sendall(message(3, 0, 3))
    expect(w.peer, message(3, 0, 7))


def click(w, x, y):
    w.peer.sendall(message(7, 0, 9, 8, x*256, y*256)
                   + message(7, 3, 10, 11, 272, 1)
                   + message(7, 3, 12, 13, 272, 0))
    return w.frame()


def wheel(w, delta):
    w.peer.sendall(message(7, 0, 9, 8, 114*256, 310*256)
                   + message(7, 4, 11, 0, delta % (2**32)))
    return w.frame()


def saved(program, db, args):
    return session(program, args[3], b"list\n", (db/"sync-id").read_bytes().hex())


def reference(program, root):
    # desktop/src/tests.rs switching_threads_and_reopening_keeps_both_parked_and_new_drafts
    from send_window_test import fixture
    db, args = fixture(program, root, ids=(61,))
    first, second = b"Unsent follow-up", b"Unsent task"
    with window(program, root, None, args=args, size=(1420, 900)) as w:
        bind(w)
        offer(w)
        mouse(w)
        transfer(w, first)
        w.frame()
        click(w, 72, 112)
        layout(program, db)
        transfer(w, second)
        w.frame()
        w.close()
    with window(program, root, None, args=args, size=(1100, 800)) as w:
        bind(w)
        offer(w)
        mouse(w)
        # Compare each restored frame with the same field explicitly
        # filled with the expected bytes, including its caret position.
        for i, (expected, thread) in enumerate(((second, 0), (first, 61), (second, 0))):
            if i == 0:
                restored = w.initial
            else:
                restored = click(w, 114, 286) if i == 1 else click(w, 72, 112)
            layout(program, db, *([thread] if thread else []))
            w.key(30, 4)
            transfer(w, expected)
            assert w.frame() == restored, (thread, expected)
        w.close()
    rows = saved(program, db, args)
    assert b"3 61 0 1 16 16 16\nUnsent follow-up" in rows, rows
    assert b"3 0 0 1 11 11 11\nUnsent task" in rows, rows
    print("PASS pinned single-pane restart at 1100x800, sidebar and New restore exact draft frames")


def switch(program, root):
    db, args = setup(root, "park")
    with window(program, root, None, args=args) as w:
        bind(w)
        offer(w)
        mouse(w)
        transfer(w, b"Unsent follow-up")
        w.frame()
        click(w, 72, 112)
        layout(program, db, 11)
        transfer(w, b"Unsent task")
        second = w.frame()
        w.close()
    with window(program, root, None, args=args) as w:
        assert w.initial == second
        mouse(w)
        first = click(w, 114, 286)
        layout(program, db, 2, 11)
        assert first != second
        assert click(w, 72, 112) == second
        layout(program, db, 11)
        w.key(45)
        click(w, 114, 286)
        layout(program, db, 2, 11)
        w.key(21)
        w.close()
    rows = saved(program, db, args)
    assert b"Unsent follow-upy" in rows and b"Unsent taskx" in rows, rows
    for data in contents(db).values():
        assert b"Unsent task" not in data and b"Unsent follow-up" not in data
    print("PASS New and sidebar round trip across restart, both drafts private and editable")


def selection(program, root):
    db, args = setup(root, "selection")
    with window(program, root, None, args=args) as w:
        bind(w)
        offer(w)
        mouse(w)
        transfer(w, "aπ".encode())
        w.frame()
        w.key(105, 1)
        w.key(49, 4)
        layout(program, db, 11)
        transfer(w, b"draft")
        w.frame()
        w.key(105, 1)
        click(w, 114, 286)
        w.key(48)
        w.key(49, 4)
        w.key(46)
        w.close()
    rows = saved(program, db, args)
    assert b"1 2 0 1 2 2 2\nab" in rows and b"1 0 0 1 5 5 5\ndrafc" in rows, rows
    print("PASS reversed Unicode selections follow the original editor through keyboard and pointer swaps")


def scrolling(program, root):
    db, args = setup(root, "wheel")
    with window(program, root, None, args=args) as w:
        mouse(w)
        down = wheel(w, 256)
        assert down != w.initial
        assert wheel(w, -256) == w.initial
        assert wheel(w, 256) == down
        click(w, 114, 291)
        layout(program, db, 58, 11)
        w.close()
    print("PASS sidebar scrolling, reversal and click on the newly visible thread")


def capacity(program, root):
    db, args = setup(root, "limit")
    with window(program, root, None, args=args) as w:
        w.close()
    identity = (db/"sync-id").read_bytes().hex()
    batch = b"replace 0 64\n"+b"".join(f"1 {i} 0 1 1 1 1\nx".encode() for i in range(101,165))
    assert b"ok 1 64" in session(program, args[3], batch, identity)
    with window(program, root, None, args=args) as w:
        w.key(30)
        before = contents(db)
        warning = w.key(49, 4)
        assert warning[:4] == bytes.fromhex("011288ff")
        assert contents(db) == before
        w.key(48)
        w.close()
    assert b"1 2 0 1 2 2 2\nab" in saved(program, db, args)
    print("PASS 64 parked drafts block another replacement without committing or disabling saves")


def history(program, root):
    db, args = setup(root, "history")
    with window(program, root, None, args=args) as w:
        mouse(w)
        w.key(30)
        w.key(49, 4)
        w.key(48)
        click(w, 114, 286)
        layout(program, db, 2, 11)
        subprocess.run([program.with_name("store"), db, "message", "2", "fixture", "assistant"],
                       input=b"saved answer", env={}, capture_output=True, timeout=10, check=True)
        w.key(49, 4)
        layout(program, db, 11)
        w.key(46)
        w.close()
    rows = saved(program, db, args)
    assert b"1 2 0 1 1 1 1\na" in rows and b"1 0 0 1 2 2 2\nbc" in rows, rows
    assert b"saved answer" in projects(program, db, "messages", "2")
    print("PASS a new message on the original thread leaves its draft and parked blank independent")


def conflict(program, root):
    db, args = setup(root, "conflict")
    other = root/"replacement"
    with window(program, root, None, args=args) as w:
        identity = (db/"sync-id").read_bytes().hex()
        assert b"ok 1 1" in session(program, other, b"put 0 1 2 0 1 4 4 4\nsafe", identity)
        name = f"{identity}.desktop.1.ktb"
        os.replace(other/name, args[3]/name)
        before = contents(db)
        w.key(30)
        w.key(49, 4)
        assert contents(db) == before
        mouse(w)
        panel = close_prompt(w)
        assert close_prompt(w) == panel
        assert w.key(1) != panel
        assert close_prompt(w) == panel
        w.ping()
        assert b"save unconfirmed" in confirm_discard(w)
    assert saved(program, db, args).endswith(b"\nsafe")
    print("PASS a conflicting private checkpoint blocks replacement without overwriting the saved draft")


def isolated(program, root):
    db, args = setup(root, "isolated")
    with window(program, root, None, args=args) as w:
        w.key(30)
        w.key(49, 4)
        w.key(48)
        w.close()
    identity = (db/"sync-id").read_bytes().hex()
    with window(program, root, None, args=[*args[:-1], "2"], slot=2) as w:
        w.key(49, 4)
        w.key(46)
        w.close()
    assert session(program, args[3], b"list\n", identity, slot=2).endswith(b"1 0 0 2 1 1 1\nc")
    rows = saved(program, db, args)
    assert b"1 2 0 1 1 1 1\na" in rows and b"1 0 0 1 1 1 1\nb" in rows
    layout(program, db, 11)
    private_layout(program, db, args, 1, (1, 0, 0, 1), (1, 11, 0, 2))
    private_layout(program, db, args, 2, (1, 0, 0, 2), slot=2)
    print("PASS a second private slot cannot read or replace the first slot's drafts")


if __name__ == "__main__":
    for run in (reference, switch, selection, scrolling, capacity, history, conflict, isolated):
        with tempfile.TemporaryDirectory(dir="/tmp") as directory:
            run(Path(sys.argv[1]).resolve(), Path(directory))
