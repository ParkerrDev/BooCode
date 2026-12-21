"""Exercise recovery and proof-gated retirement in the real viewer on temporary PTYs."""

import shutil
import sys
from functools import partial
from pathlib import Path
from tempfile import TemporaryDirectory
from unittest.mock import patch

import delivery_test as d
import pty_test
import queue_test as q
import queued_files_test as files
from test_host import terminal


def check(root):
    store, private, folder, client = files.fixture(root, "recover")
    with client() as w:
        q.launch(w)
        files.queue(w, folder, "later", files.FILES[:1], b"Queued 1/1")
        queued = files.queued(private, store, q.pending(private)[0])
        image = queued.read_bytes()
        draft = files.copies(store, private)
        assert not draft.exists()
        w.screen(q.EDIT, marker=b"Save edit")
        w.screen(d.SEND, marker=b"Paused 1/1")
        q.finish(store, 1)
        d.wait(w, b"Completed")
        w.finish(0, files.QUIT)

    def write(path, data):
        assert not path.exists()
        path.write_bytes(data)
        path.chmod(0o600)

    write(draft, image)
    with client() as w:
        w.screen(marker=b"Paused 1/1")
        assert queued.read_bytes() == image and not draft.exists()
        print("PASS recovered duplicate names with one verified queue owner")
        q.finish(store, 2)
        w.screen(q.TOGGLE, marker=b"Sending soon")
        d.wait(w, b"Completed")
        w.finish(0, files.QUIT)
    assert (
        not draft.exists()
        and not queued.exists()
        and len(d.rows(store, "send_tickets")) == 2
    )
    print("PASS accepted queue retired private copy and retained exactly two tickets")
    write(queued, image)
    unrelated = queued.with_name("unrelated.ktb")
    write(unrelated, b"unrelated")
    with client() as w:
        w.screen()
        w.finish(0, files.QUIT)
    assert not queued.exists() and unrelated.read_bytes() == b"unrelated"
    print("PASS restart scan retired verified orphan only")
    damaged = image[:-1] + bytes([image[-1] ^ 1])
    write(queued, damaged)
    with client() as w:
        w.screen()
        w.finish(0, files.QUIT)
    assert queued.read_bytes() == damaged and len(d.rows(store, "send_tickets")) == 2
    print("PASS invalid orphan preserved without fresh acceptance")


with TemporaryDirectory(dir=Path(sys.argv[1]).resolve()) as tmp:
    root = Path(tmp)
    d.CLI = root
    d.BIN = shutil.copytree(Path(sys.argv[1]) / ".build", root / ".build")
    terminal.TASK = d.BIN / "terminal"
    native = partial(pty_test.window, native=True)
    with (
        patch.object(files, "window", native),
        patch.object(d, "window", native),
        patch.object(q, "window", native),
    ):
        check(root)
