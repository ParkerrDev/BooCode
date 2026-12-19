"""Test first workspace creation with private Wayland and portal peers."""
from pathlib import Path
import sys
import tempfile

from blank_window_test import tables
from clipboard_window_test import bind, offer, transfer
from park_window_test import mouse, click
from private_window_test import window
from project_form_window_test import BROWSE, settle
from rune.file_dialog.test_open import mock_portal
from send_window_test import send_key, completed, projects
from wayland_test import expect, message, string


def submit(w, key=28):
    w.peer.sendall(message(11, 4, 2, 0, 0, 0, 0) + message(11, 3, 4, 5, key, 1)
                   + message(11, 3, 6, 7, key, 0))


def fresh(root):
    return ["--new-workspace", root / "db", "--recovery", root / "drafts"]


def abandon(program, root, mode):
    args = fresh(root)
    folder = root / "sample"
    folder.mkdir()
    if mode == "inside":
        args[3] = folder / "drafts"
    if mode == "nested":
        args[3] = args[1] / "drafts"
    if mode == "occupied":
        args[1].mkdir()
        (args[1] / "keep").write_bytes(b"original")
    with window(program, root, None, args=args) as w:
        bind(w)
        offer(w)
        w.key(28)
        transfer(w, bytes(folder))
        w.frame()
        if mode == "escape":
            submit(w, 1)
            out, err = w.child.communicate(timeout=15)
            assert not w.child.returncode and not out and not err
        elif mode in ("occupied", "inside", "nested"):
            w.key(28)
            if mode == "occupied":
                assert b"original" == (args[1] / "keep").read_bytes()
                assert list(args[1].iterdir()) == [args[1] / "keep"]
            w.peer.sendall(message(10, 1))
            out, err = w.child.communicate(timeout=15)
            assert not w.child.returncode and not out and err
        else:
            w.close()
    assert not args[3].exists() and not list(folder.iterdir())
    if mode != "occupied":
        assert not args[1].exists()
    print("PASS new workspace", mode)


def open_created(w, slot=1):
    submit(w)
    title = f"P3 Code (local workspace, private session {slot})".encode()
    expect(w.peer, message(10, 2, string(title)))
    w.frame()


def browse(program, root):
    folder = root / "chosen"
    folder.mkdir()
    args = fresh(root) + ["--slot", "3"]
    with mock_portal([folder], folder=True) as bus:
        with window(program, root, None, args=args, bus=bus["DBUS_SESSION_BUS_ADDRESS"]) as w:
            mouse(w)
            w.key(30)
            w.key(28)
            settle(w, click(w, *BROWSE), workers=0)
            assert not args[1].exists() and not args[3].exists()
            open_created(w, 3)
            w.key(48)
            w.close()
    assert tables(args[1])["projects"].rows[0][1] == "a"
    args[0] = "--workspace"
    with window(program, root, None, args=args, slot=3) as w:
        w.close()
    assert not list(folder.iterdir())
    print("PASS new workspace Browse, offline secondary slot and restart")


def create(program, root):
    db = root / "db"
    folder = root / "new 雪"
    folder.mkdir()
    args = fresh(root) + ["--delivery", f"Claude={program.with_name('local-echo')}"]
    with window(program, root, None, args=args) as w:
        bind(w)
        offer(w)
        w.key(28)
        transfer(w, bytes(folder))
        w.frame()
        assert not db.exists() and not args[3].exists()
        open_created(w)
        assert db.is_dir() and not list(folder.iterdir())
        current = tables(db)
        assert len(current["projects"].rows) == 1
        assert current["projects"].rows[0][1] == folder.name
        for name in ("threads", "messages", "panes"):
            assert not current[name].rows
        w.key(48)
        w.close()
    args[0] = "--workspace"
    with window(program, root, None, args=args) as w:
        send_key(w, 28)
        completed(w)
        w.close()
    assert b"Local echo: b" in projects(program, db, "messages", "1")
    print("PASS fresh workspace, no eager thread, saved draft, first local send")


if __name__ == "__main__":
    program = Path(sys.argv[1]).resolve()
    for case in ("escape", "close", "occupied", "inside", "nested", "browse", "create"):
        with tempfile.TemporaryDirectory() as d:
            if case == "browse":
                browse(program, Path(d))
            elif case == "create":
                create(program, Path(d))
            else:
                abandon(program, Path(d), case)
