"""Test first delivery in blank panes using private Wayland and local echo."""
from pathlib import Path
import sys
import tempfile

from attachment_window_test import choose, opening, staged
from clipboard_window_test import bind, offer, transfer
from forms.log import apply, read
from forms.storage import decode
from park_window_test import saved
from send_window_test import completed, fixture, next_frame, projects, send_key, window


def tables(db):
    names = ("threads", "panes", "messages", "projects")
    base = {name: decode((db / (name + ".ktb")).read_bytes()) for name in names}
    log = read((db / "log.ktl").read_bytes())
    assert not log.torn
    changes = [[row for row in transaction if row.table in names] for transaction in log.transactions]
    return apply(base, changes, dict.fromkeys(names, 1))


def register(w, root):
    folder = root / "local project 雪"
    folder.mkdir()
    bind(w)
    offer(w)
    w.key(24, 4)
    w.key(28)
    transfer(w, bytes(folder))
    w.frame()
    w.key(28)
    assert not list(folder.iterdir())


def first_send(program, root, mode):
    slot = 2 if mode == "secondary" else 1
    db, args = fixture(program, root, ids=(61,))
    before = tables(db)
    with window(program, root, None, args=args) as w:
        w.key(30)
        w.close()
    args.extend(["--slot", str(slot)])
    with window(program, root, None, args=args[:4] if mode == "offline" else args, slot=slot) as w:
        if mode in ("child", "split"):
            w.key(20, 5 if mode == "child" else 4)
        else:
            register(w, root)
        w.key(57)
        if mode != "offline":
            w.key(28)
        w.key(48)
        w.close()
    empty = tables(db)
    expected = 0 if mode in ("child", "split") else 1
    assert len(empty["projects"].rows) == len(before["projects"].rows) + expected
    assert empty["threads"] == before["threads"] and empty["messages"] == before["messages"]
    if slot == 2:
        assert empty["panes"] == before["panes"]
    else:
        assert b"3 61 0 1 1 1 1\na" in saved(program, db, args)
    with window(program, root, None, args=args, slot=slot) as w:
        if mode == "offline":
            w.key(38, 4)
            w.key(28)
            assert tables(db)["threads"] == before["threads"]
        send_key(w, 28)
        next_frame(w)
        send_key(w, 1)
        completed(w)
        w.close()
    held = tables(db)
    assert len(held["threads"].rows) == len(before["threads"].rows) + 1
    assert held["messages"] == before["messages"]
    assert held["threads"].rows[-1][2] == (61 if mode == "child" else None)
    with window(program, root, None, args=args, slot=slot) as w:
        send_key(w, 28)
        completed(w)
        w.close()
    result = tables(db)
    assert len(result["threads"].rows) == len(held["threads"].rows)
    assert len(result["messages"].rows) == len(before["messages"].rows) + 2
    assert b"Local echo: " in projects(program, db, "messages", "62")
    if slot == 2:
        assert result["panes"] == before["panes"]
    print("PASS blank first send, cancel, restart, retry", mode)


def file_only(program, root):
    db, args = fixture(program, root)
    with window(program, root, None, args=args) as w:
        register(w, root)
        w.close()
    sample = root / "sample.txt"
    sample.write_bytes(b"private sample")
    with opening(program, root, args, [sample]) as w:
        choose(w)
        origin, = args[3].glob("*.blank.*")
        assert b"private sample" in origin.read_bytes()
    sample.unlink()
    with window(program, root, None, args=args) as w:
        send_key(w, 28)
        next_frame(w)
        send_key(w, 1)
        completed(w)
        w.close()
    target, = staged(args, 63)
    assert b"private sample" in target.read_bytes() and not origin.exists()
    with window(program, root, None, args=args) as w:
        send_key(w, 28)
        completed(w)
        w.close()
    assert not target.exists()
    assert b"Review the attached files." in projects(program, db, "messages", "63")
    print("PASS blank file-only send from retained bytes")


if __name__ == "__main__":
    executable = Path(sys.argv[1]).resolve()
    for case in ("secondary", "child", "split", "offline"):
        with tempfile.TemporaryDirectory() as directory:
            first_send(executable, Path(directory), case)
    with tempfile.TemporaryDirectory() as directory:
        file_only(executable, Path(directory))
