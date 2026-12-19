"""Exercise desktop layout recovery on an isolated Wayland socket."""
from pathlib import Path
import sys
import tempfile

from park_window_test import bind, click, layout, message, mouse, offer, saved, transfer, window
from send_window_test import fixture
from pane_window_test import private_layout

SIZE = (1420, 900)


def drag(w, x, y, dx, dy):
    w.peer.sendall(message(7, 0, 19, 8, x*256, y*256)
                   + message(7, 3, 20, 1000, 272, 1))
    w.frame()
    w.peer.sendall(message(7, 2, 1100, (x+dx)*256, (y+dy)*256))
    w.frame()
    w.peer.sendall(message(7, 3, 21, 1200, 272, 0))
    return w.frame()


def bars(frame):
    # Locate the 2x30 and 30x2 grey divider handles in the BGRA image.
    def grey(x, y):
        start = (y*SIZE[0]+x)*4
        return frame[start:start+4] == bytes((179, 179, 179, 255))

    rows = [y for y in range(410, 620) if all(grey(x, y) for x in range(829, 857))]
    assert len(rows) == 2, rows
    center = (rows[0]+56)//2
    cols = [x for x in range(790, 1050) if all(grey(x, y) for y in range(center-10, center+10))]
    assert len(cols) == 2, cols
    return cols[1], rows[1]


def reference(program, root):
    # desktop/src/tests.rs resizing_retains_slot_gaps_and_unsent_drafts_after_restart
    db, args = fixture(program, root, ids=(61,))
    with window(program, root, None, args=args, size=SIZE) as w:
        bind(w)
        offer(w)
        mouse(w)
        for _ in range(3):
            click(w, 1299, 26)
        layout(program, db, 61)
        click(w, 1384, 83)
        layout(program, db, 61)
        click(w, 510, 816)
        transfer(w, b"Unsent")
        before, above = bars(w.frame())
        drag(w, before, 266, 100, 0)
        moved = drag(w, 843, above, 0, 65)
        w.ping()
        w.close()
    with window(program, root, None, args=args, size=SIZE) as w:
        bind(w)
        offer(w)
        after, below = bars(w.initial)
        assert after > before+90 and below > above+55, (before, after, above, below)
        assert w.initial == moved
        transfer(w, b" after reopen")
        expected = w.frame()
        assert w.key(5, 4) == expected
        assert w.key(3, 4) != expected
        w.key(4, 4)
        w.key(47)
        w.close()
    rows = saved(program, db, args)
    assert b"3 0 0 4 19 19 19\nUnsent after reopen" in rows, rows
    assert b"3 0 0 3 1 1 1\nv" in rows, rows
    private_layout(program, db, args, 3, (3, 61, 0, 1), (3, 0, 0, 3), (3, 0, 0, 4))
    print(f"PASS pane 2 absent, 3 and 4 restored, column {before} to {after}, row {above} to {below}, draft resumed")


def refill(program, root):
    db, args = fixture(program, root)
    with window(program, root, None, args=args) as w:
        w.key(17, 4)
        layout(program, db, 62)
        w.key(30)
        w.close()
    assert b"3 62 0 2 1 1 1\na" in saved(program, db, args)
    with window(program, root, None, args=args) as w:
        w.key(20, 4)
        layout(program, db, 62)
        w.key(48)
        w.close()
    rows = saved(program, db, args)
    assert b"3 62 0 2 1 1 1\na" in rows and b"3 0 0 1 1 1 1\nb" in rows, rows
    private_layout(program, db, args, 1, (3, 0, 0, 1), (3, 62, 0, 2))
    print("PASS first gap refilled in slot order, existing draft kept in slot 2")


def sparse_send(program, root):
    from send_window_test import completed, send_key, projects
    db, args = fixture(program, root)
    with window(program, root, None, args=args) as w:
        w.key(17, 4)
        w.key(30)
        send_key(w, 28)
        completed(w)
        w.close()
    rows = projects(program, db, "messages", "62").splitlines()[1:]
    assert len(rows) == 2 and b'"user" "a"' in rows[0] and b'"assistant" "Local echo: a"' in rows[1], rows
    assert not projects(program, db, "messages", "61").splitlines()[1:]
    print("PASS sparse delivery reached only thread 62 in slot 2")


def stale(program, root):
    from workspace_window_test import projects
    db, args = fixture(program, root)
    with window(program, root, None, args=args) as w:
        w.key(17, 4)
        layout(program, db, 62)
        # Same thread and row, different physical slot.
        projects(program, db, "save-layout", "62")
        w.key(20, 4)
        layout(program, db, 62)
        w.key(19, 4)
        w.key(20, 4)
        layout(program, db, 62)
        w.peer.sendall(message(10, 1))
        out, err = w.child.communicate(timeout=10)
        assert not w.child.returncode and not out and err == b"Stale shared pane layout.\n", err
    private_layout(program, db, args, 2, (3, 62, 0, 1), (3, 0, 0, 2))
    print("PASS stale slot refused until reload even when all thread IDs matched")


def legacy(program, root):
    import subprocess
    from private_window_test import session
    db, args = fixture(program, root)
    with window(program, root, None, args=args) as w:
        w.close()
    identity = (db/"sync-id").read_bytes().hex()
    assert b"ok 1 1" in session(program, args[3], b"put 0 3 61 0 1 1 1 1\na", identity)
    with window(program, root, None, args=args) as w:
        w.key(48)
        w.close()
    assert b"3 61 0 1 2 2 2\nab" in saved(program, db, args)
    view = session(program, args[3], b"read-view 2\n", identity)
    assert b"editors 2 24\n" in view
    invalid = b"checkpoint-view 2 61 0 1056964608 266000 0 1\n3 61 0 1 0 0 0\n"
    run = subprocess.run([program.with_name("session"), args[3], identity, "desktop", "1"],
                         input=invalid, capture_output=True, env={}, timeout=10)
    assert run.returncode == 2 and b"invalid desktop layout" in run.stderr, run
    assert session(program, args[3], b"read-view 2\n", identity) == view
    assert b"3 61 0 1 2 2 2\nab" in saved(program, db, args)
    print("PASS legacy draft migrated, malformed split refused with revision and draft intact")


if __name__ == "__main__":
    program = Path(sys.argv[1]).resolve()
    for test in (reference, refill, stale, legacy, sparse_send):
        with tempfile.TemporaryDirectory() as folder:
            test(program, Path(folder))
