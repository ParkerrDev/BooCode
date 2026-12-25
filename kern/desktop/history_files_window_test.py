"""Drive archived file actions through the standalone window on a private bus."""
from contextlib import contextmanager
from pathlib import Path
import sys
import tempfile

from attachment_window_test import choose, click, mock_portal, mouse, opening, staged
from send_window_test import completed, drain, fixture, messages, send_key, window
from wayland_test import message


@contextmanager
def history(program, root, args, destination):
    paths = None if destination is None else [destination]
    with mock_portal(paths, save=True) as env:
        with window(program, root, None, args=args, bus=env["DBUS_SESSION_BUS_ADDRESS"]) as w:
            mouse(w)
            assert click(w, 641, 180) != w.initial
            yield w
            w.close()


def save(w):
    click(w, 614, 249)
    children = Path(f"/proc/{w.child.pid}/task/{w.child.pid}/children")
    drain(w, lambda: len(children.read_text().split()) == 1)


def run(program, root):
    db, args = fixture(program, root)
    first = root/"draft.txt"
    second = root/"another sample.txt"
    first.write_bytes(b"original")
    second.write_bytes(b"second archived body")
    with opening(program, root, args, [first, second]) as w:
        choose(w)
        send_key(w, 28)
        completed(w)
    rows = messages(program, db)
    assert len(rows) == 2 and not staged(args)
    first.write_bytes(b"edited")
    second.unlink()
    dest = root/"saved #1 录.txt"
    with history(program, root, args, dest) as w:
        # A release outside the button cannot start the chooser.
        w.peer.sendall(message(7, 0, 9, 8, 614*256, 249*256)
                       + message(7, 3, 10, 11, 272, 1)
                       + message(7, 2, 12, 610*256, 285*256)
                       + message(7, 3, 13, 14, 272, 0))
        drain(w, lambda: True)
        assert not dest.exists()
        save(w)
        assert dest.read_bytes() == b"original" and dest.stat().st_mode & 0o777 == 0o600
        assert not staged(args)
    print("PASS archived copy uses original bytes, UTF-8 destination and owner-only mode")
    dest.write_bytes(b"keep")
    with history(program, root, args, dest) as w:
        save(w)
        assert dest.read_bytes() == b"keep" and not staged(args)
    assert not list(root.glob(".p3-copy-*"))
    print("PASS occupied destination preserved with no temporary copy")
    with history(program, root, args, None) as w:
        save(w)
        assert not staged(args)
        click(w, 645, 215)
        click(w, 520, 246)
        path, = staged(args)
        saved = path.read_bytes()
        assert b"second archived body" in saved and b"original" not in saved
        assert not staged(args, 62)
    print("PASS cancelled save, second selection reused after source was removed")
    other = root/"second copy.txt"
    with history(program, root, args, other) as w:
        click(w, 645, 215)
        save(w)
        assert other.read_bytes() == b"second archived body" and path.read_bytes() == saved
        click(w, 641, 180)
        click(w, 641, 180)
        click(w, 520, 246)
        assert b"original" in path.read_bytes() and b"second archived body" in path.read_bytes()
    assert messages(program, db) == rows
    print("PASS save preserved existing draft, reopened selection and history")


if __name__ == "__main__":
    with tempfile.TemporaryDirectory() as tmp:
        run(Path(sys.argv[1]).resolve(), Path(tmp))
