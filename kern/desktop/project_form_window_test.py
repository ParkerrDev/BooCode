"""Exercise the native project form over isolated Wayland and portal sockets."""

import errno
import os
import select
import socket
import sys
import tempfile
import time
from contextlib import contextmanager
from pathlib import Path

from attachment_window_test import click, fixture, mouse, staged, window
from clipboard_window_test import bind, closed, offer, receive, transfer
from forms.log import apply, read
from forms.storage import decode
from pane_window_test import layout, projects
from park_window_test import saved
from pixel_test import image
from project_window_test import contents
from rune.file_dialog.test_open import mock_portal, portal_service, private_bus
from wayland_test import expect, message

# Coordinates in the private 1120 by 740 fixture.
ICON = (233, 201)
BROWSE = (354, 544)
CANCEL = (269, 544)
OPEN = (819, 544)


def read_tables(db):
    names = ("projects", "threads", "panes", "folder_identities")
    tables = {n: decode((db / (n + ".ktb")).read_bytes()) for n in names}
    log = read((db / "log.ktl").read_bytes())
    assert not log.torn
    return apply(tables, log.transactions, dict.fromkeys(names, 1))


def created(db, name, roots, prior=(61, 62), slot=1):
    tables = read_tables(db)
    assert tables["projects"].rows[-1] == (4, name, "folder_identities", None), tables["projects"].rows
    found = tuple((r[2], r[3]) for r in tables["folder_identities"].rows if r[1] == 4)
    assert found == tuple((str(f), f"{f.stat().st_dev}:{f.stat().st_ino}") for f in roots), found
    assert tables["threads"].rows[-1][0] == max(prior)
    expected = tuple((i, thread) for i,thread in enumerate(prior) if i+1 != slot)
    assert tables["panes"].rows == expected, tables["panes"].rows
    assert all(not list(f.iterdir()) for f in roots)


def close(w, allowed=()):
    w.peer.sendall(message(10, 1))
    out, err = w.child.communicate(timeout=15)
    assert not out and not w.child.returncode, (out, err, w.child.returncode)
    for line in err.splitlines():
        assert any(expected in line for expected in allowed), line


def settle(w, frame, workers=1):
    # Wait for the picker to exit, then drain any last frame before the pong.
    children = Path(f"/proc/{w.child.pid}/task/{w.child.pid}/children")
    end = time.monotonic() + 20
    while time.monotonic() < end:
        if select.select([w.peer], [], [], 0.15)[0]:
            frame = image(w.peer, *w.size, None, slots=w.slots)
        elif len(children.read_text().split()) == workers:
            w.peer.sendall(message(6, 0, 123))
            pong = message(6, 3, 123)
            if w.peer.recv(1, socket.MSG_PEEK) == b"\x05":
                frame = image(w.peer, *w.size, None, before_release=pong, slots=w.slots)
                continue
            expect(w.peer, pong)
            return frame
    raise TimeoutError("folder helper did not settle")


def gate(path):
    # The fake portal blocks on a FIFO until the test releases its reply.
    end = time.monotonic() + 12
    while time.monotonic() < end:
        try:
            return os.open(path, os.O_WRONLY | os.O_NONBLOCK)
        except OSError as e:
            if e.errno != errno.ENXIO:
                raise
        time.sleep(0.02)
    raise TimeoutError("folder request did not reach the portal")


def paste(w, data):
    transfer(w, data if isinstance(data, bytes) else str(data).encode())
    return w.frame()


def open_form(w):
    return w.key(24, 4)


def submit(w):
    return w.key(28, 4)


@contextmanager
def scene(root, ids=(61, 62), bus=None, offline=False):
    db, args = fixture(program, root, ids=ids)
    if offline:
        args = args[:4]
    with window(program, root, None, args=args, bus=bus) as w:
        bind(w)
        offer(w)
        mouse(w)
        yield db, args, w
    assert not any(staged(args, i) for i in ids)


def verify_draft(db, args, *parts):
    rows = saved(program, db, args)
    assert all(part in rows for part in parts), rows
    assert b"project-only" not in rows and b"folder-only" not in rows, rows
    return rows


def isolation(root):
    with scene(root) as (db, args, w):
        before = contents(db)
        paste(w, "alpha")
        w.key(3, 4)
        paste(w, "beta")
        prior = paste(w, "!")
        page = open_form(w)
        assert page != prior
        paste(w, "project-only")
        w.key(15)
        paste(w, "/folder-only")
        w.key(15)
        w.key(30)
        w.key(1)
        assert contents(db) == before
        w.key(44, 4)
        w.key(48)
        close(w)
    rows = verify_draft(db, args, b"3 61 0 1 5 5 5\nalpha", b"3 62 0 2 5 5 5\nbetab")
    assert b"!" not in rows, rows


def controls(root):
    with scene(root, offline=True) as (db, args, w):
        first = click(w, *ICON)
        assert first != w.initial
        paste(w, "project-only")
        click(w, *CANCEL)
        reopened = open_form(w)
        assert reopened == first
        w.key(1)
        w.key(30)
        close(w)
    assert verify_draft(db, args).endswith(b"3 61 0 1 1 1 1\na")


def create(root):
    one = root / "space one"
    two = root / "雪"
    one.mkdir()
    two.mkdir()
    with scene(root) as (db, args, w):
        paste(w, "stay")
        paste(w, "!")
        open_form(w)
        paste(w, "  New 雪  ")
        w.key(15)
        paste(w, f"{one}\n{two}")
        submit(w)
        created(db, "New 雪", [one, two])
        w.key(48)
        close(w)
    rows = verify_draft(db, args, b"3 61 0 1 5 5 5\nstay!", b"4 0 0 1 1 1 1\nb")
    assert os.fsencode(one) not in rows and b"New" not in rows


def browse(root, action):
    chosen = root / "selected 雪"
    chosen.mkdir()
    start = root / "old"
    start.mkdir()
    choices = {
        "cancel": None,
        "invalid": [b"/tmp/\xff"],
        "injection": [os.fsencode(start) + b"\n" + os.fsencode(chosen)],
        "nul": [b"/tmp/foo\x00wrong"],
        "overflow": [b"/" + b"x" * 4095],
    }
    with (
        mock_portal(choices.get(action, [chosen]), folder=True) as env,
        scene(root, bus=env["DBUS_SESSION_BUS_ADDRESS"], offline=True) as (db, args, w),
    ):
        before = contents(db)
        open_form(w)
        w.key(15)
        paste(w, start)
        settle(w, click(w, *BROWSE))
        assert contents(db) == before
        if action == "undo":
            w.key(44, 4)
        expected = chosen if action == "browse" else start
        if action == "browse":
            click(w, *OPEN)
        else:
            submit(w)
        created(db, expected.name, [expected])
        close(w, (b"folder", b"portal", b"NUL", b"payload"))
    assert os.fsencode(root) not in verify_draft(db, args)


@contextmanager
def delayed_portal(root):
    with private_bus() as (base, address):
        fifo = base / "pick"
        os.mkfifo(fifo)
        with (
            portal_service(address, "folder_list=" + str(fifo)) as env,
            scene(root, bus=env["DBUS_SESSION_BUS_ADDRESS"]) as (db, args, w),
        ):
            yield db, args, w, fifo


def stale_picker(root):
    chosen = root / "late"
    chosen.mkdir()
    with delayed_portal(root) as (db, args, w, fifo):
        before = contents(db)
        paste(w, "alpha")
        open_form(w)
        click(w, *BROWSE)
        with os.fdopen(gate(fifo), "wb") as pipe:
            returned = w.key(1)
            pipe.write((chosen.as_uri() + "\n").encode())
        settle(w, returned)
        w.key(48)
        assert before == contents(db)
        close(w)
    assert verify_draft(db, args).endswith(b"3 61 0 1 6 6 6\nalphab")


def stale_store(root):
    chosen = root / "selected"
    chosen.mkdir()
    with scene(root) as (db, args, w):
        paste(w, "safe")
        open_form(w)
        w.key(15)
        paste(w, chosen)
        projects(program, db, "save-layout", "62", "61")
        before = contents(db)
        submit(w)
        assert contents(db) == before
        layout(program, db, 62, 61)
        w.key(1)
        close(w, (b"Workspace changed", b"workspace changed", b"Stale shared pane layout"))
    assert verify_draft(db, args).endswith(b"3 61 0 1 4 4 4\nsafe")


def occupied(root):
    with scene(root, (61, 62, 63, 64)) as (db, args, w):
        before = contents(db)
        w.key(30)
        open_form(w)
        w.key(48)
        w.key(1)
        w.key(46)
        assert before == contents(db)
        folder = root / "fourth"
        folder.mkdir()
        w.key(5,4)
        open_form(w)
        w.key(15)
        paste(w,folder)
        submit(w)
        created(db, "fourth", [folder], (61,62,63,64), 4)
        w.key(48)
        close(w)
    verify_draft(db,args,b"3 61 0 1 2 2 2\nac",b"4 0 0 4 1 1 1\nb")


def invalid(root):
    folder = root / "works"
    folder.mkdir()
    with scene(root) as (db, _args, w):
        before = contents(db)
        open_form(w)
        w.key(15)
        for path in ["relative", root / "absent", db, f"{folder}\n{folder}", folder]:
            w.key(30, 4)
            paste(w, path)
            submit(w)
            if path != folder:
                assert contents(db) == before, path
        created(db, "works", [folder])
        close(w, (b"absolute", b"No such", b"outside", b"already part"))


def stale_identity(root):
    chosen = root / "selected"
    chosen.mkdir()
    with scene(root) as (db, args, w):
        paste(w, "safe")
        open_form(w)
        w.key(15)
        paste(w, chosen)
        sync = db / "sync-id"
        original = sync.read_bytes()
        sync.write_bytes(bytes(b ^ 255 for b in original))
        before = contents(db)
        submit(w)
        assert contents(db) == before
        sync.write_bytes(original)
        submit(w)
        created(db, chosen.name, [chosen])
        close(w, (b"identity changed", b"Workspace changed"))
    verify_draft(db, args, b"3 61 0 1 4 4 4\nsafe")


def picker_gate(root):
    chosen = root / "selected"
    chosen.mkdir()
    with delayed_portal(root) as (db, args, w, fifo):
        before = contents(db)
        open_form(w)
        paste(w, "project-only")
        click(w, *BROWSE)
        with os.fdopen(gate(fifo), "wb") as pipe:
            submit(w)
            frame = w.key(30)
            assert before == contents(db)
            pipe.write((chosen.as_uri() + "\n").encode())
        settle(w, frame)
        assert before == contents(db)
        submit(w)
        created(db, "project-only", [chosen])
        close(w)
    verify_draft(db, args)


def limits(root):
    first = root / "one"
    second = root / "two"
    first.mkdir()
    second.mkdir()
    with scene(root, ids=(61, 62, 63), offline=True) as (db, args, w):
        before = contents(db)
        open_form(w)
        paste(w, "é" * 65)
        w.key(15)
        paste(w, first)
        submit(w)
        assert contents(db) == before
        w.key(15)
        w.key(30, 4)
        paste(w, "é" * 64)
        w.key(15)
        w.key(30, 4)
        paste(w, "\n".join(str(first) for _ in range(33)))
        submit(w)
        assert contents(db) == before
        w.key(30, 4)
        paste(w, second)
        submit(w)
        created(db, "é" * 64, [second], prior=(61, 62, 63))
        close(w, (b"32 folders", b"already part"))
    verify_draft(db, args)


def cancel_on_window_close(root):
    with scene(root) as (db, args, w):
        before = contents(db)
        paste(w, "keep")
        open_form(w)
        paste(w, "project-only")
        w.key(15)
        paste(w, "/folder-only")
        close(w)
        assert contents(db) == before
    assert verify_draft(db, args).endswith(b"3 61 0 1 4 4 4\nkeep")


def selection(root):
    with scene(root, ids=(61, 62, 63)) as (db, args, w):
        for i, word in enumerate(("alpha", "beta", "gamma")):
            if i:
                w.key(2 + i, 4)
            paste(w, word)
            w.key(105, 1)
        open_form(w)
        paste(w, "project-only")
        w.key(15)
        paste(w, "/folder-only")
        w.key(1)
        for i in (2, 1, 0):
            if i != 2:
                w.key(2 + i, 4)
            w.key(45)
        close(w)
    verify_draft(db, args, b"3 61 0 1 5 5 5\nalphx", b"3 62 0 2 4 4 4\nbetx", b"3 63 0 3 5 5 5\ngammx")


def retry(root):
    target = root / "accepted"
    target.mkdir()
    with scene(root) as (db, args, w):
        paste(w, "safe")
        open_form(w)
        paste(w, "Name")
        w.key(15)
        paste(w, target)
        paste(w, "/invalid")
        before = contents(db)
        submit(w)
        assert before == contents(db)
        w.key(44, 4)
        submit(w)
        created(db, "Name", [target])
        close(w, (b"No such",))
    verify_draft(db, args, b"3 61 0 1 4 4 4\nsafe")


def cancelled_clipboard(root):
    with scene(root) as (db, args, w):
        paste(w, "keep")
        with os.fdopen(receive(w), "wb", buffering=0) as incoming:
            incoming.write(b"delayed")
            open_form(w)
            closed(incoming.fileno())
        with os.fdopen(receive(w), "wb", buffering=0) as incoming:
            incoming.write(b"project-only")
            w.key(1)
            closed(incoming.fileno())
        w.key(48)
        close(w)
    assert verify_draft(db, args).endswith(b"3 61 0 1 5 5 5\nkeepb")


def successful_history(root, sparse=False):
    chosen = root / "accepted"
    chosen.mkdir()
    # Put a redo step on the first pane and undo steps on the later panes.
    # The replaced draft stays parked and the visible panes keep their history.
    with scene(root, ids=(61, 62, 63)) as (db, args, w):
        if sparse:
            w.key(3, 4)
            w.key(17, 4)
            layout(program, db, 61, 63)
        for i, word in enumerate(("alpha", "beta", "gamma")):
            if sparse and i == 1:
                continue
            w.key(i + 2, 4)
            paste(w, word)
            paste(w, "!")
            if i == 0:
                w.key(44, 4)
        open_form(w)
        w.key(15)
        paste(w, chosen)
        submit(w)
        if sparse:
            assert read_tables(db)["panes"].rows == ((0, 61),)
        else:
            created(db, chosen.name, [chosen], prior=(61, 62, 63), slot=3)
        w.key(44, 4)
        w.key(48)
        if not sparse:
            w.key(3, 4)
            w.key(44, 4)
        w.key(2, 4)
        w.key(44, 5)
        close(w)
    rows = verify_draft(db, args, b"3 61 0 1 6 6 6\nalpha!", b"3 63 0 3 6 6 6\ngamma!", b"4 0 0 3 1 1 1\nb")
    if not sparse:
        assert b"3 62 0 2 4 4 4\nbeta" in rows, rows


def delayed_reply(root):
    stale = root / "old"
    replacement = root / "replacement"
    stale.mkdir()
    replacement.mkdir()
    with delayed_portal(root) as (db, _args, w, fifo):
        before = contents(db)
        open_form(w)
        click(w, *BROWSE)
        with os.fdopen(gate(fifo), "wb") as pipe:
            w.key(1)
            open_form(w)
            w.key(15)
            current = paste(w, replacement)
            pipe.write((stale.as_uri() + "\n").encode())
        settle(w, current)
        assert contents(db) == before
        submit(w)
        created(db, replacement.name, [replacement])
        close(w)


def main(tests):
    cases = {
        "isolation": isolation,
        "controls": controls,
        "create": create,
        "stale-picker": stale_picker,
        "stale-store": stale_store,
        "occupied": occupied,
        "invalid-fields": invalid,
        "stale-id": stale_identity,
        "gate": picker_gate,
        "limits": limits,
        "close": cancel_on_window_close,
        "selection": selection,
        "retry": retry,
        "clipboard": cancelled_clipboard,
        "history": successful_history,
        "sparse": lambda root: successful_history(root, True),
        "late": delayed_reply,
    }
    chooser = ("browse", "cancel", "undo", "invalid", "injection", "nul", "overflow")
    for action in tests or (*cases, *chooser):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            if action in chooser:
                browse(root, action)
            else:
                cases[action](root)
        print("PASS native project form", action, flush=True)


if __name__ == "__main__":
    program = Path(sys.argv[1]).resolve()
    main(sys.argv[2:])
