"""Drive the standalone viewer in private PTYs with no installed adapter."""
from functools import partial
from pathlib import Path
from tempfile import TemporaryDirectory
from unittest.mock import patch
import os
import shutil
import signal
import subprocess
import sys

import delivery_test as d
import opencode_test as oc
import pty_test
import queue_test as q
from compare import HERE, QUIT
from editor_test import saved
from picked_test import OPEN, ESC, REVIEW, attach, copies
from providers_test import no_tickets
from launch_test import replace


def local(root):
    store, private = d.fixture(root, "local")
    peer = d.BIN / "loopback"
    text = 'line "one" \\ 👩🏽‍💻\nsecond line'
    with d.window(d.CLI, *d.args(store, private, 61, child=peer)) as w:
        w.screen()
        w.screen(d.paste(text.encode()) + d.SEND, marker=b"Sending in")
        result = d.wait(w, b"Completed")
        assert "Local echo" in oc.text(result)
        w.finish(0, QUIT)
    assert d.rows(store, "messages")[-1][1:4] == (61, "assistant", "Local echo: " + text)
    assert len(d.rows(store, "send_tickets")) == len(d.rows(store, "reply_turns")) == 1
    print("native local echo preserved multiline Unicode, quotes and backslashes")


def attachment(root):
    store, private = d.fixture(root, "files")
    source = root / "files-project/keep.txt"
    source.write_text("private file")
    with d.window(d.CLI, *d.args(store, private, 62)) as w:
        w.screen()
        w.screen(b"draft" + OPEN, marker=b"Attach file")
        attach(w, str(source))
        w.screen(ESC, marker=b"^F Attached")
        copy = copies(store, private)
        before = copy.read_bytes()
        w.screen(d.SEND, marker=REVIEW)
        w.screen(ESC, marker=b"^F Attached")
        w.finish(0, QUIT)
    assert copy.read_bytes() == before and saved(private, store)[62][-1] == "draft"
    no_tickets(store)
    assert not d.rows(store, "reply_turns")
    print("native file review cancelled without losing the draft or its private copy")


def opencode(root):
    for case, marker in (("usage", b"Completed"), ("exit", b"Failed")):
        store, private = d.fixture(root, "native-oc-" + case, "OpenCode")
        prompt = case + ' "π"\n'
        with oc.client(store, private, preview=False) as w:
            w.screen()
            address = oc.target(store)
            w.screen(d.paste(prompt.encode()) + d.SEND, marker=b"Sending in")
            result = d.wait(w, marker)
            w.finish(0, QUIT)
        d.command(store, "compact")
        assert oc.compare_receipt(store, case, address, prompt) in oc.text(result)
        print("native OpenCode matched the pinned Rust receipt for", case)


def four_panes(root):
    store, private = d.fixture(root, "four")
    threads = d.decode((store / "threads.ktb").read_bytes()).rows
    replace(store, "threads", [*threads, *((n, 3, None, "New thread", "Claude", "idle", None)
                                          for n in (63, 64))])
    ids = (61, 62, 63, 64)
    with d.window(d.CLI, *d.args(store, private, *ids)) as w:
        w.screen()
        w.screen((d.paste('stopmeta "π"\n'.encode()) + d.SEND + d.TAB) * 4, marker=b"Sending in")
        for _ in range(16):
            screen = d.wait(w, b"Accepted")
            if sum("Accepted" in text for _, text in screen.values()) == 4:
                break
        else:
            raise AssertionError("Expected four concurrent accepted turns")
        assert sorted(row[0] for row in d.rows(store, "live_turns")) == list(ids)
        w.screen(resize=(32, 150), marker=b"Accepted")
        w.screen(d.STOP, marker=b"Stopping")
        screen = d.wait(w, b"Stopped")
        assert sum("Accepted" in text for _, text in screen.values()) == 3
        assert len(d.rows(store, "live_turns")) == 3
        w.finish(128 + signal.SIGTERM, sig=signal.SIGTERM)
    assert not d.rows(store, "live_turns")
    assert len(d.rows(store, "reply_turns")) == len(d.rows(store, "send_tickets")) == 4
    with d.window(d.CLI, *d.args(store, private, *ids)) as w:
        w.screen()
        w.finish(0, QUIT)
    assert len(d.rows(store, "send_tickets")) == 4
    print("native four panes, resize, isolated cancellation, signal cleanup and restart without replay")


def invalid(root):
    store = root / "missing"
    private = root / "unused"
    for args in (("--send", "Claude", d.CLIENT, store),
                 ("--edit", private, "--send", "Claude", "relative", store),
                 d.args(store, private, profile="unknown"),
                 d.args(store, private, child=private),
                 d.args(store, private, child=root),
                 d.args(store, private, slot=17),
                 d.args("--new-workspace", private, store)):
        with d.window(d.CLI, *args) as w:
            assert w.child.wait(timeout=5) == 64
    assert not store.exists() and not private.exists()
    print("native invalid delivery arguments refused before opening a workspace")


def main(work):
    with TemporaryDirectory(dir=work) as folder:
        root = Path(folder)
        d.CLI = root
        d.BIN = shutil.copytree(work / ".build", root / ".build")
        d.CLIENT = HERE.parent / "provider/fixture.py"
        subprocess.run([os.environ["KERN"], "--json", "build", HERE / "loopback.kn",
                        "--io", "-o", d.BIN / "loopback"], check=True)
        native = partial(pty_test.window, native=True)
        with patch.object(d, "window", native), patch.object(q, "window", native), patch.object(oc, "window", native):
            for case in (invalid, local, attachment, d.success, d.cancel, d.stale,
                         d.slot_handoff, d.competing, d.absent, d.profiles, opencode, four_panes,
                         q.flow, q.restart, q.stop, q.hidden_and_absent):
                case(root)


if __name__ == "__main__":
    main(Path(sys.argv[1]).absolute())
