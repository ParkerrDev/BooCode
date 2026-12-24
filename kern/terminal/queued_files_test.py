"""Deliver queued attachments through disposable terminal sessions and offline children."""
import dataclasses
import fcntl
import json
import os
from pathlib import Path
import signal
from statistics import median
import subprocess
import sys
from time import perf_counter_ns
from types import SimpleNamespace
from unittest.mock import patch

import delivery_test as d
import queue_test as q
import transport
from catalog_test import visible
from compare import B, DOWN, END, HOME, LEFT, ORACLE, PAGE_DOWN, QUIT, RIGHT, TAB
from editor_test import ALL, identity, saved, terminal
from files_test import FILES, child
from forms.storage import decode, encode
from forms.table import Table
from launch_test import ENTER, ESC, replace
from picked_test import OPEN, attach, copies
from providers_test import setup_cli
from pty_test import read_until, window

REVIEW = b"Enter queue with files"


def fixture(root, name, profile="Claude"):
    store, private = d.fixture(root, name, profile, folder=name + "-project")
    replace(store, "attachments", [])
    folder = root / (name + "-project")
    script = child(root)
    code = script.read_text()
    wait = """import time
number = len(Path('seen').read_text().splitlines())
for _ in range(3000):
    if Path('finish-' + str(number)).exists():
        break
    time.sleep(.01)
else:
    raise AssertionError("Unreleased child")"""
    script.write_text(code.replace('if Path("stall").exists():\n    import time\n    time.sleep(60)', wait))
    def client(*ids):
        return window(d.CLI, *d.args(store, private, *(ids or (62,)), child=script, profile=profile))
    return store, private, folder, client


def queue(w, folder, prompt, files, marker):
    w.screen(prompt.encode() + OPEN, marker=b"Attach file")
    for name, _, data, _ in files:
        path = folder / name
        path.write_bytes(data)
        attach(w, name)
        path.unlink()
    w.screen(ESC, marker=b"^F Attached")
    frame = visible(w.screen(d.SEND, marker=REVIEW))
    assert "Review follow-up files" in frame and "Enter send with files" not in frame
    return visible(w.screen(ENTER, marker=marker))


def queued(private, store, row):
    route = row[9]
    assert len(route) == 131
    return private / f"{identity(store)}.terminal.1.queued.62.{route[64:128]}.ktb"


def compare(page, store, private, expected):
    label, items, draft, selected = expected
    assert label in page, (label, page[-350:])
    assert saved(private, store).get(62, ("",))[-1] == draft
    def names(path):
        assert path.stat().st_mode & 0o777 == 0o600
        return [r[3] for r in decode(path.read_bytes()).rows]
    image = copies(store, private)
    assert (names(image) if image.exists() else []) == selected
    actual = [[r[-1], names(queued(private, store, r))] for r in q.pending(private)]
    assert actual == items, actual


def flow(root):
    store, private, folder, client = fixture(root, "flow")
    cases = [json.loads(line) for line in (ORACLE / "queued-files.out").read_text().splitlines()]
    def check(page, index):
        compare(page, store, private, cases[index])
    with client() as w:
        q.launch(w)
        check(queue(w, folder, "same", FILES[:1], b"Queued 1/1"), 0)
        check(queue(w, folder, "same", FILES[1:3], b"Queued 2/2"), 1)
        check(visible(w.screen(q.EARLIER, marker=b"Queued 1/2")), 2)
        w.screen(q.EDIT, marker=b"Save edit")
        check(visible(w.screen(ALL + "edited π".encode() + d.SEND, marker=b"Paused 1/2")), 3)
        q.finish(store, 1)
        d.wait(w, b"Completed")
        w.finish(0, QUIT)
    with client(61, 62) as w:
        check(visible(w.screen(marker=b"Paused 1/2")), 4)
        w.screen(DOWN, marker=b"Paused 2/2")
        check(visible(w.screen(ESC, marker=b"Draft recovered")), 5)
        w.screen(q.TOGGLE, marker=b"Sending soon")
        d.wait(w, b"Accepted")
        assert len(list(private.glob("*.queued.*"))) == 0
        assert copies(store, private).exists()
        q.finish(store, 2)
        d.wait(w, b"Completed")
        w.screen(d.SEND, marker=b"Enter send with files")
        w.screen(ENTER, marker=b"Sending in")
        d.wait(w, b"Accepted")
        q.finish(store, 3)
        d.wait(w, b"Completed")
        w.finish(0, QUIT)
    assert not copies(store, private).exists()
    d.command(store, "compact")
    assert [r[11] for r in d.rows(store, "send_tickets")] == ["first", "edited π", "same"]
    assert [(r[3], r[6]) for r in decode((store / "attachments.ktb").read_bytes()).rows] == [
        (f[0], f[2]) for f in (FILES[1], FILES[2], FILES[0])]
    print("queued files: six Rust states, identical prompts, reorder, amend, restart, withdraw and deliver")


def missing(root):
    store, private, folder, client = fixture(root, "dispute")
    with client() as w:
        q.launch(w)
        queue(w, folder, "later", FILES[:1], b"Queued 1/1")
        w.screen(q.TOGGLE, marker=b"Paused 1/1")
        q.finish(store, 1)
        d.wait(w, b"Completed")
        row, = q.pending(private)
        path = queued(private, store, row)
        before = path.read_bytes()
        w.screen(OPEN, marker=b"Attach file")
        (folder / "private").write_bytes(b"my other draft")
        attach(w, "private")
        w.screen(ESC, marker=b"^F Attached")
        w.screen(ESC, marker=b"Keep or clear")
        assert [r[5:] for r in q.pending(private)] == [row[5:]]
        w.screen(q.TOGGLE, marker=b"Sending soon")
        path.write_bytes(before.replace(b"original", b"modified"))
        d.wait(w, b"Blocked by change")
        assert [r[5:] for r in q.pending(private)] == [row[5:]]
        assert len(d.rows(store, "send_tickets")) == 1
        w.screen(OPEN, marker=b"Attach file")
        w.screen(b"\x04", marker=b"Enter remove")
        w.screen(ENTER, marker=b"Attachment removed")
        w.screen(ESC, marker=b"Paused 1/1")
        w.screen(ESC, marker=b"Queued files unavailable")
        path.write_bytes(before)
        path.chmod(0o644)
        w.screen(ESC, marker=b"Queued files unavailable")
        path.unlink()
        w.screen(ESC, marker=b"Queued files unavailable")
        assert [r[5:] for r in q.pending(private)] == [row[5:]] and not copies(store, private).exists()
        path.write_bytes(before)
        path.chmod(0o600)
        w.screen(ESC, marker=b"Draft recovered")
        assert copies(store, private).read_bytes() == before and not path.exists()
        w.finish(0, QUIT)
    print("queued files: independent draft, changed bytes, bad modes, missing data and explicit withdrawal")


def late(root):
    store, private, folder, client = fixture(root, "late")
    with client() as w:
        q.launch(w)
        w.screen(b"later" + OPEN, marker=b"Attach file")
        (folder / "file").write_bytes(b"review")
        attach(w, "file")
        w.screen(ESC, marker=b"^F Attached")
        w.screen(d.SEND, marker=REVIEW)
        w.screen(d.paste(ENTER), marker=REVIEW)
        w.screen(ENTER * 2, marker=REVIEW)
        q.finish(store, 1)
        for _ in range(35):
            if not d.rows(store, "live_turns"):
                break
            d.wait(w, REVIEW)
        else:
            raise AssertionError("child did not complete")
        for _ in range(3):
            w.screen(END, marker=REVIEW)
        w.screen(ENTER, marker=b"Delivery changed")
        w.screen(d.SEND, marker=b"Enter send with files")
        w.screen(ESC, marker=b"^F Attached")
        assert not q.pending(private) and len(d.rows(store, "send_tickets")) == 1
        assert saved(private, store)[62][-1] == "later" and copies(store, private).exists()
        w.finish(0, QUIT)
    print("queued files: completed parent during review never turns queue confirmation into a direct send")


def lost(root):
    lost_start(root, True)
    lost_start(root, False)


def lost_start(root, restart):
    store, private, folder, client = fixture(root, "ack" if restart else "lost-start")
    module = d.CLI / "transport.py"
    original = module.read_text()
    module.write_text(original + """
class Hidden(wire.Watch):
    def __init__(self, *args, **kwargs):
        super().__init__(*args, **kwargs)
        self.hide = kwargs.get("picked")
    def poll(self):
        if self.hide and drop_start and self.task.poll() is not None:
            raise ValueError("lost start")
        return "waiting" if self.hide else super().poll()
wire.Watch = Hidden
""" + f"drop_start = {not restart}\n")
    try:
        with client() as w:
            q.launch(w)
            queue(w, folder, "second", FILES[4:6], b"Queued 1/1")
            path = queued(private, store, q.pending(private)[0])
            w.screen(b"plain" + d.SEND + b"new", marker=b"Queued 2/2")
            q.finish(store, 1)
            d.wait(w, b"Sending soon")
            d.wait(w, b"Starting")
            q.finish(store, 2)
            if not restart:
                d.wait(w, b"Accepted, check history")
                assert not path.exists() and q.prompts(private) == ["plain"]
                assert len(d.rows(store, "send_tickets")) == 2
                w.finish(0, QUIT)
            else:
                for _ in range(35):
                    if len(d.rows(store, "reply_turns")) == 2 and not d.rows(store, "live_turns"):
                        break
                    d.wait(w, b"Starting")
                else:
                    raise AssertionError("second child did not complete")
                assert path.exists()
                w.finish(128 + signal.SIGTERM, sig=signal.SIGTERM)
    finally:
        module.write_text(original)
    d.command(store, "compact")
    with client() as w:
        if restart:
            w.screen(marker=b"Unconfirmed")
            w.screen(q.TOGGLE + d.SEND, marker=b"Unconfirmed")
            w.screen(d.CHECK, marker=b"Accepted, check history")
        else:
            w.screen(marker=b"Paused 1/1")
        assert not path.exists() and q.prompts(private) == ["plain"]
        q.finish(store, 3)
        w.screen(q.TOGGLE, marker=b"Sending soon")
        d.wait(w, b"Completed")
        w.finish(0, QUIT)
    assert saved(private, store)[62][-1] == "new"
    assert [r[11] for r in d.rows(store, "send_tickets")] == ["first", "second", "plain"]
    assert [len(json.loads(x)[1]) for x in (folder / "seen").read_text().splitlines()] == [0, 2, 0]
    print("queued files: lost start, paused successor and explicit resume", "after restart" if restart else "after pipe loss")


def absent(root):
    store, private, folder, client = fixture(root, "absent")
    module = d.CLI / "transport.py"
    original = module.read_text()
    module.write_text(original + """
class Missing(wire.Watch):
    def __init__(self, *args, **kwargs):
        if kwargs.get("picked"):
            raise OSError("offline")
        super().__init__(*args, **kwargs)
wire.Watch = Missing
""")
    try:
        with client() as w:
            q.launch(w)
            queue(w, folder, "recover", FILES[:1], b"Queued 1/1")
            row, = q.pending(private)
            path = queued(private, store, row)
            q.finish(store, 1)
            d.wait(w, b"Sending soon")
            d.wait(w, b"Unsent text saved for review")
            assert q.prompts(private) == ["recover"] and path.exists()
            w.finish(0, QUIT)
    finally:
        module.write_text(original)
    with client() as w:
        w.screen(marker=b"Paused 1/1  +1 file")
        assert not copies(store, private).exists()
        q.finish(store, 2)
        w.screen(q.TOGGLE, marker=b"Sending soon")
        d.wait(w, b"Completed")
        w.finish(0, QUIT)
    assert not path.exists() and len((folder / "seen").read_text().splitlines()) == 2
    print("queued files: sealed absence restores the same paused prompt and bytes before explicit retry")


def providers(root):
    for profile in ("Codex", "Grok", "OpenCode"):
        store, private, folder, client = fixture(root, "follow-" + profile, profile)
        with client() as w:
            q.launch(w)
            queue(w, folder, "next", FILES[3:6], b"Queued 1/1")
            q.finish(store, 2)
            q.finish(store, 1)
            d.wait(w, b"Sending soon")
            d.wait(w, b"Completed")
            assert not q.pending(private) and not list(private.glob("*.queued.*"))
            w.finish(0, QUIT)
        first, second = map(json.loads, (folder / "seen").read_text().splitlines())
        assert not first[1]
        assert [(f["name"], f["hex"]) for f in second[1]] == [(n, b.hex()) for n, _, b, _ in FILES[3:6]]
        assert [r[11] for r in d.rows(store, "send_tickets")] == ["first", "next"]
        print(f"queued files: offline {profile} next turn used the reviewed bytes")


def host(root, name, size):
    store, private = d.fixture(root, name)
    private.mkdir(mode=0o700)
    workspace = d.command(store, "workspace-id").decode().strip()
    adapter = transport.Transport(store, private, workspace, "Claude", d.BIN / "terminal")
    adapter.slot, adapter.thread, adapter.project = 1, 62, 3
    adapter.picks = terminal.Picks(private, store, workspace)
    source = root / (name + "-project") / "example"
    source.write_bytes(b"q" * size)
    image = adapter.picks.change(1, 62, 3, 0, bytes(64), b"example")
    source.unlink()
    reopen(adapter)
    # An older unbound prompt keeps this queue paused, with no watcher.
    for body in (b"older", b"same"):
        pane = adapter.panes[62]
        assert adapter.event(pane, "edit", key=pane.revision, data=body) == "edited"
        if body == b"older":
            pane = adapter.panes[62]
            assert adapter.event(pane, "shelve", key=pane.revision, arg=pane.version) == "paused"
    return adapter, image[12:76] + b"\x01"


def reopen(adapter):
    if adapter.controller:
        adapter.controller.close()
    adapter.controller = transport.wire.Controller(SimpleNamespace(args=adapter.args, slot=1),
                                                   transport.wire.now_ms)
    adapter.panes.clear()
    assert adapter.request("bind", 0, 0, 0, b"") == "view"
    assert adapter.request("inspect", 0, 0, 0, b"") == "view"
    return adapter.panes[62]


def interrupt(adapter, verb, after, data):
    event = adapter.event
    def fail(pane, op, **args):
        assert op == verb
        if after:
            assert event(pane, op, **args) in ("queued", "withdrawn")
        raise InterruptedError("lost reply")
    adapter.event = fail
    try:
        pane = adapter.panes[62]
        if verb == "withdraw":
            adapter.withdraw_files(pane, pane.selected, pane.version)
        else:
            adapter.enqueue_files(pane, data)
        raise AssertionError("missed transfer interruption")
    except InterruptedError:
        pass
    finally:
        adapter.event = event
    return reopen(adapter)


def transfers(root):
    a, data = host(root, "transfers", 17)
    source = a.picks.path(1, 62)
    target = a.picks.queued(1, 62, data[:64])
    before = source.read_bytes()
    try:
        for op, after, queued_owner in (("queue-files", False, False), ("queue-files", True, True),
                                        ("withdraw", False, True), ("withdraw", True, False)):
            if op == "withdraw":
                p = a.panes[62]
                assert a.event(p, "select", key=p.version, arg=1) == "moved"
            pane = interrupt(a, op, after, data)
            assert not pane.running and pane.count == 1 + int(queued_owner)
            assert source.exists() != queued_owner and target.exists() == queued_owner
            assert (target if queued_owner else source).read_bytes() == before
            if queued_owner:
                assert pane.queue[1].text == "same" and pane.queue[1].selection == data[:64]
                assert not pane.draft.text
            else:
                assert pane.draft.text == "same"
    finally:
        a.close()
    print("queued files: lost responses on both sides of enqueue and withdrawal, one owner after restart")


def malformed(root):
    a, data = host(root, "malformed", 13)
    try:
        p = a.panes[62]
        destination = a.destination(data[:64])
        for body in (b"", data[:-1], data+b"x", b"g"+data[1:], data[:64]+b"\0", data[:64]+b"e"):
            answer = a.event(p, "queue-files", key=p.token, arg=p.revision, data=body, destination=destination)
            assert answer == "invalid" and a.panes[62].count == 1, answer
        project = a.project
        a.project = project + 1
        assert a.enqueue_files(p, data) == "target"
        a.project = project
        assert a.enqueue_files(p, data[:64] + b"\x02") == "target"
        assert not list(a.picks.private.glob("*.queued.*"))
        assert a.enqueue_files(p, data) == "queued"
        p = a.panes[62]
        assert a.event(p, "discard", key=p.version, arg=1) == "invalid"
        assert a.event(p, "queue-files", key=p.token, arg=p.revision, data=data, destination=destination) == "duplicate"
    finally:
        a.close()
    private, workspace, mode = a.args
    path = private / f"send.{workspace}.terminal.1.ktb"
    original = path.read_bytes()
    table = decode(original)
    last = list(table.rows[-1])
    route = last[9]
    rows = []
    for value in (route[:-1], route+"1", route[:64]+"!"+route[65:], route[:-3]+"101",
                  route[:-3]+"000", route[:-3]+"1x1", "!"+route[1:]):
        row = list(last)
        row[9] = value
        rows.append((*table.rows[:-1], tuple(row)))
    last[8] += 1
    rows.append((*table.rows, tuple(last)))
    for changed in rows:
        image = encode(Table(table.columns, changed))
        path.write_bytes(image)
        task = subprocess.run([d.BIN/"durable", private, workspace, mode, "1", "bound"], input=b"",
                              capture_output=True, timeout=5)
        assert task.returncode == 2 and not task.stdout and path.read_bytes() == image, task
    path.write_bytes(original)
    assert reopen(a).queue[1].selection == data[:64]
    a.close()
    print("queued files: invalid count, digest, duplicate, discard and eight damaged recovery records refused")


def volume(root):
    # Twice the total size of a normal send frame must still fit a
    # single queue. Only per-entry references belong in the checkpoint.
    size = 10 * 1024 * 1024
    a, data = host(root, "volume", size)
    source = a.picks.path(1, 62)
    checkpoint = a.picks.private / f"send.{a.picks.workspace}.terminal.1.ktb"
    try:
        refs, originals = [], []
        for n in range(8):
            pane = a.panes[62]
            if n:
                name = f"sample-{n}"
                path = root / "volume-project" / name
                path.write_bytes(b"z" * (size if n == 1 else 4096))
                view = a.picks.change(1, 62, 3, 0, bytes(64), name.encode())
                path.unlink()
                data = view[12:76] + b"\x01"
                assert a.event(pane, "edit", key=pane.revision, data=b"same") == "edited"
            if n < 2:
                originals.append(source.read_bytes())
            result = a.enqueue_files(a.panes[62], data)
            if n == 7:
                assert result == "invalid" and source.is_file()
            else:
                assert result == "queued" and not source.exists()
                refs.append(data[:64])
        before = source.read_bytes()
        pane = reopen(a)
        assert pane.count == 8 and checkpoint.stat().st_size < 8192
        assert [r.selection for r in pane.queue[1:]] == refs
        assert a.withdraw_files(pane, 1, pane.version) == "stale"
        assert not pane.running and pane.draft.text == "same"
        assert source.read_bytes() == before and len(list(source.parent.glob("*.queued.*"))) == 7
        # Use the native reader for large tables, then compare all bytes.
        for item, original in zip(pane.queue[1:3], originals, strict=True):
            _, image = a.queued_image(item)
            assert len(image) > size and image == original
        print("queued files: two 10 MiB sets, full queue, rejected overflow and retained draft,",
              checkpoint.stat().st_size, "checkpoint bytes")
    finally:
        a.close()


INSPECT = B + b"q"


def selected(w, keys, marker):
    # The ordinary snapshot parser intentionally disallows reverse video.
    if keys:
        assert os.write(w.master, keys) == len(keys)
    data = read_until(w.master, marker)
    assert b"draf" in data and b"\x1b[7mt\x1b[27m" in data


def inspect_queue(root):
    store, private, folder, client = fixture(root, "review")
    cases = [json.loads(line) for line in (ORACLE / "queued-files.out").read_text().splitlines()]
    with client() as w:
        q.launch(w)
        queue(w, folder, "same", FILES[:1], b"Queued 1/1")
        queue(w, folder, "same", FILES[1:3], b"Queued 2/2")
        compare(visible(w.screen(q.EARLIER, marker=b"Queued 1/2")), store, private, cases[2])
        w.screen(OPEN, marker=b"Attach file")
        (folder / "unsent").write_bytes(b"other")
        attach(w, "unsent")
        w.screen(ESC, marker=b"^F Attached")
        selected(w, b"draft" + q.SHIFT_LEFT, b"^F Attached")
        before = saved(private, store)[62]
        assert before[-3:] == (5, 4, "draft"), before
        draft = copies(store, private).read_bytes()
        original = {p: p.read_bytes() for p in private.glob("*.queued.*")}
        page = visible(w.screen(INSPECT, marker=b"Queue review 1/2"))
        assert "Paused" in page and "Thread 62" in page and "Files 2" in page, page
        assert "1. archive   application/octet-stream   3 bytes" in page, page
        assert "2. empty   text/plain   0 bytes" in page and "notes" not in page
        assert "unsent" not in page and "draft" not in page and "Enter" not in page
        page = visible(w.screen(TAB, marker=b"Prompt"))
        assert "| same" in page and "archive" not in page
        page = visible(w.screen(RIGHT, marker=b"Queue review 2/2"))
        assert r'1. notes \"\u{3c0}\".txt' in page and "8 bytes" in page, page
        assert "archive" not in page
        inert = ENTER + d.SEND + q.TOGGLE + q.EDIT + OPEN + b"\x04" + d.paste(ESC + d.SEND + b"other")
        page = visible(w.screen(inert, marker=b"Queue review 2/2"))
        assert "other" not in page
        w.screen(LEFT, marker=b"Queue review 1/2")
        q.finish(store, 1)
        d.wait(w, b"Queue review 1/2")
        selected(w, ESC, b"Paused 1/2")
        assert saved(private, store)[62] == before and copies(store, private).read_bytes() == draft
        assert {p: p.read_bytes() for p in private.glob("*.queued.*")} == original
        assert q.prompts(private) == ["same", "same"]
        w.finish(0, QUIT)
    with client() as w:
        selected(w, b"", b"Paused 1/2")
        selected(w, q.TOGGLE, b"Sending soon")
        w.screen(INSPECT, marker=b"Queue review 1/2")
        selected(w, ESC, b"Paused 1/2")
        assert saved(private, store)[62][-3:] == before[-3:]
        w.finish(0, QUIT)
    assert len(d.rows(store, "send_tickets")) == 1
    print("queue review: Rust reorder, paused countdown, sibling copies, selection, inert keys and restart")


def inspect_descriptor(root):
    a, data = host(root, "descriptor", 4096)
    try:
        assert a.enqueue_files(a.panes[62], data) == "queued"
        item = a.panes[62].queue[1]
        path = a.picks.queued(1, 62, item.selection)
        image = path.read_bytes()
        expected = a.picks.verify(1, 62, 3, item.selection, 1, image)
        assert a.review_files(item) == expected and b"q" * 128 not in expected
        assert a.review_files(dataclasses.replace(item, files=2)) == b""
        a.project = 4
        assert a.review_files(item) == b""
        a.project = 3
        run = subprocess.run

        def swap(*args, **kwargs):
            assert args[0][2] == "pick-review" and "input" not in kwargs
            assert os.path.samefile(kwargs["stdin"].fileno(), path)
            result = run(*args, **kwargs)
            assert result.stdout == expected
            other = path.with_suffix(".swap")
            other.write_bytes(image)
            other.chmod(0o600)
            os.replace(other, path)
            return result

        with patch.object(subprocess, "run", swap):
            assert a.review_files(item) == b""
        assert a.review_files(item) == expected
        try:
            with a.picks.opened(path, True) as (source, size):
                assert size == len(image) and source.read(1) == image[:1]
        except ValueError as error:
            assert str(error) == "File changed"
        else:
            raise AssertionError("accepted a partial descriptor read")
    finally:
        a.close()
    print("queued review matched the native list and refused wrong scope, count, replacement and short reads")


def inspect_limits(root):
    a, data = host(root, "many", 17)
    store, private, slot = a.store, a.picks.private, 1
    head = "show \u202e π\\x\n".encode()
    prompt = head + b"x" * (131072 - len(head) - 8) + b"end-here"
    try:
        for i in range(2, 101):
            name = ("odd-\u202e-π" if i == 2 else f"part-{i}") + ".txt"
            path = root / "many-project" / name
            path.write_bytes(b"hidden bytes")
            result = a.picks.change(slot, 62, 3, 0, data[:64], name.encode())
            path.unlink()
            data = result[12:76] + bytes([i])
        p = a.panes[62]
        assert a.event(p, "edit", key=p.revision, data=prompt) == "edited"
        assert a.enqueue_files(a.panes[62], data) == "queued"
        p = reopen(a)
        entry = p.queue[1]
        view = a.review_files(entry)
        _, checked = a.queued_image(entry)
        assert view == a.picks.verify(slot, 62, 3, entry.selection, 100, checked)
        assert entry.files == 100 and 76 < len(view) <= 32768 and b"hidden bytes" not in view
        assert a.event(p, "begin", key=p.version - 1, arg=1) == "stale"
    finally:
        a.close()
    image = queued(private, store, q.pending(private)[1])
    old = image.read_bytes()
    with window(d.CLI, *d.args(store, private, 62, child=child(root))) as w:
        w.screen(marker=b"Paused 1/2")
        page = visible(w.screen(INSPECT, marker=b"Queue review 1/2"))
        assert "Prompt" in page and "| older" in page and "Tab files" not in page, page
        page = visible(w.screen(RIGHT, marker=b"Queue review 2/2"))
        assert "Files 100" in page and r"odd-\u{202e}-\u{3c0}.txt" in page and "hidden bytes" not in page
        assert "1. example" not in visible(w.screen(PAGE_DOWN, marker=b"Tab prompt"))
        assert "100. part-100.txt" in visible(w.screen(END, marker=b"Tab prompt"))
        w.screen(resize=(7, 43), marker=b"Resize to 44x8")
        page = visible(w.screen(resize=(8, 44), marker=b"Tab prompt"))
        assert "1. example" in page
        page = visible(w.screen(TAB, marker=b"Tab files"))
        assert r"show \u{202e} \u{3c0}\\x" in page and "end-here" not in page, page
        assert "end-here" in visible(w.screen(END, marker=b"Tab files"))
        assert "show " in visible(w.screen(HOME, marker=b"Tab files"))
        w.screen(resize=(22, 120), marker=b"Queue review 2/2")
        for fault in ("changed", "permissions", "missing"):
            if fault == "changed":
                image.write_bytes(old.replace(b"hidden bytes", b"altered data"))
            elif fault == "permissions":
                image.write_bytes(old)
                image.chmod(0o644)
            else:
                image.unlink()
            page = visible(w.screen(b"\x12", marker=b"Saved files unavailable"))
            assert "example" not in page and "part-" not in page and "Tab prompt" in page, page
            assert "show " in visible(w.screen(TAB, marker=b"Tab files"))
        image.write_bytes(old)
        image.chmod(0o600)
        page = visible(w.screen(b"\x12", marker=b"1. example"))
        assert "Files 100" in page
        w.screen(ESC, marker=b"Paused 2/2")
        w.finish(0, QUIT)
    assert q.prompts(private) == ["older", prompt.decode()] and image.read_bytes() == old
    assert not (root / "many-project/seen").exists()
    print("queue review: 100 files, 128 KiB, text-only row, resize, escaped labels and rejected stale copies")


def abandoned_copy(root):
    store, private, folder, client = fixture(root, "retired")
    module = d.CLI / "terminal.py"
    original = module.read_text()
    # Interrupt cleanup after successful settlement, just before unlink.
    # The previous queue snapshot no longer knows the filename.
    spot = "    def publish(self, path, old, new):\n"
    assert original.count(spot) == 1
    module.write_text(original.replace(spot, spot + """
        if ".queued." in path.name and not new:
            raise InterruptedError("stop before retiring accepted queue files")
"""))
    try:
        with client() as w:
            q.launch(w)
            queue(w, folder, "accepted", FILES[1:4], b"Queued 1/1")
            path = queued(private, store, q.pending(private)[0])
            before = path.read_bytes()
            q.finish(store, 2)
            q.finish(store, 1)
            d.wait(w, b"Sending soon")
            d.wait(w, b"Completed")
            assert path.read_bytes() == before and not q.pending(private)
            w.finish(0, QUIT)
    finally:
        module.write_text(original)
    d.command(store, "compact")
    assert len(d.rows(store, "send_tickets")) == 2
    return store, private, folder, client, path, before


def check_retirement_evidence(store, private, path, before):
    slot, project, thread = 1, 3, 62
    workspace = identity(store)
    claim = path.stem.rsplit(".", 1)[1].encode()
    args = ["pick-saved", thread, project, slot, workspace]
    def check(request, expected):
        result = subprocess.run([d.BIN/"store", store, *map(str, request)], input=before,
                                capture_output=True, timeout=8)
        if expected:
            assert result.returncode == 0 and result.stdout == claim and not result.stderr, result.stderr
        else:
            assert result.returncode and not result.stdout
    check(args, True)
    for i, bad in ((1, 61), (2, 4), (3, 2), (4, "f"*32)):
        request = args.copy()
        request[i] = bad
        check(request, False)
    tickets = store / "send_tickets.ktb"
    serialized = tickets.read_bytes()
    rows = list(decode(serialized).rows)
    for column, bad in ((3, 0), (4, 2), (5, 61), (6, 1), (7, "e"*64),
                        (8, "9"*64), (9, "0"*64), (10, 0), (11, "edited"), (12, "7"*32)):
        turn = list(rows[1])
        assert bad != turn[column]
        turn[column] = bad
        replace(store, "send_tickets", [rows[0], tuple(turn)])
        check(args, False)
    tickets.write_bytes(serialized)
    check(args, True)
    host = transport.Transport(store, private, workspace, "Claude", d.BIN / "terminal")
    host.slot, host.thread, host.project = slot, thread, project
    host.picks = terminal.Picks(private, store, workspace)
    ref, blank = SimpleNamespace(selection=claim), SimpleNamespace(selection=b"")
    for queued, job in ((ref, blank), (blank, ref)):
        host.retire_accepted(SimpleNamespace(queue=(queued,), job=job))
        assert path.read_bytes() == before
    # A confirmed copy is still private until this inspection verifies
    # the saved bytes. Hold the writer lock past the cleanup deadline.
    expired = []
    retire = host.picks.retire_copy

    def blocked(*args):
        try:
            return retire(*args)
        except subprocess.TimeoutExpired:
            expired.append(args[3])
            raise

    with (store / "lock").open("rb") as gate, patch.object(host.picks, "retire_copy", blocked):
        fcntl.flock(gate, fcntl.LOCK_EX | fcntl.LOCK_NB)
        host.retire_accepted(None)
    assert expired == [claim] and path.read_bytes() == before
    check(args, True)
    print("queue cleanup: 14 scope and ticket rejections, pending ownership and timed out evidence")


def retirement(root):
    store, private, folder, client, path, before = abandoned_copy(root)
    check_retirement_evidence(store, private, path, before)
    seen = (folder / "seen").read_bytes()
    wrong = path.with_name(path.name.replace(".queued.62.", ".queued.61."))
    wrong.write_bytes(before)
    wrong.chmod(0o600)
    altered = path.with_name(path.name[:-68] + "f" * 64 + ".ktb")
    altered.write_bytes(before)
    altered.chmod(0o600)
    foreign = path.with_name(path.name.replace(".terminal.1.", ".terminal.2."))
    foreign.write_bytes(before)
    foreign.chmod(0o600)

    def restart():
        with client() as w:
            w.screen()
            w.finish(0, QUIT)
        assert (folder / "seen").read_bytes() == seen
        assert wrong.read_bytes() == altered.read_bytes() == foreign.read_bytes() == before

    path.chmod(0o644)
    restart()
    assert path.exists()
    path.chmod(0o600)
    path.write_bytes(before.replace(b"GIF89a", b"GIF87a"))
    restart()
    assert path.read_bytes() != before
    path.write_bytes(before)
    ledger = store / "send-count"
    original = ledger.read_bytes()
    ledger.unlink()
    restart()
    assert path.exists() and not ledger.exists()
    ledger.write_bytes(original)
    ledger.chmod(0o600)
    archive = store / "attachments.ktb"
    public = archive.read_bytes()
    rows = decode(public).rows
    assert len(rows) == 3 and rows[-1][6] == b"GIF89a"
    for replacement in (rows[:1], [*rows[:2], (*rows[2][:6], b"GIF87a")]):
        replace(store, "attachments", replacement)
        restart()
        assert path.read_bytes() == before
    archive.write_bytes(public)
    restart()
    assert not path.exists()
    restart()
    assert len(d.rows(store, "send_tickets")) == 2 and archive.read_bytes() == public
    print("queued files: interrupted retirement after acceptance, exact archived bytes, scoped retry and compaction")


def measure_review_memory(root):
    # Measure one warmed host call at a time. Child allocations and
    # queue setup are deliberately outside the Python allocation trace.
    import tracemalloc
    if tracemalloc.is_tracing():
        raise RuntimeError("Run without an existing allocation trace")
    for size in (0, 4096, 1048576, 10485760):
        a, data = host(root, "review-memory-" + str(size), size)
        try:
            assert a.enqueue_files(a.panes[62], data) == "queued"
            row = a.panes[62].queue[1]
            expected = a.review_files(row)
            assert 76 < len(expected) <= 32768 and expected[12:76] == data[:64]
            peaks = []
            for _ in range(5):
                tracemalloc.start()
                try:
                    actual = a.review_files(row)
                    _, peak = tracemalloc.get_traced_memory()
                finally:
                    tracemalloc.stop()
                assert actual == expected
                peaks.append(peak)
            print(size, "host peak bytes", min(peaks), median(peaks), max(peaks))
        finally:
            a.close()


def measure_review(root):
    # Time the real Slop processes and protocol up to the completed ANSI
    # frame. The collector takes the place of the emulator's output fd.
    for size in (0, 4096, 1048576):
        a, data = host(root, "review-timing-" + str(size), size)
        try:
            assert a.enqueue_files(a.panes[62], data) == "queued"
            private, store = a.picks.private, a.store
        finally:
            a.close()
        delivery = ("Claude", d.BIN / "terminal", False, False)
        frames, samples = [], dict(open=[], review=[], switch=[])
        write = terminal.write
        terminal.write = frames.append
        try:
            for i in range(11):
                start = perf_counter_ns()
                with terminal.launch(private, "1", [store, "62"], delivery) as task:
                    def send(keys):
                        terminal.exchange(task, (120, 22), keys)
                        return frames.pop()
                    first = send(b"")
                    opened = perf_counter_ns()
                    assert b"Paused 1/2" in first
                    assert b"Paused 2/2" in send(DOWN)
                    ready = perf_counter_ns()
                    files = send(INSPECT)
                    shown = perf_counter_ns()
                    text = send(TAB)
                    end = perf_counter_ns()
                    assert b"Queue review 2/2" in files and b"1. example" in files
                    assert b"Prompt" in text and b"| same" in text
                    assert not send(QUIT)
                    assert task.wait(timeout=5) == 0
                if i >= 2:
                    samples["open"].append((opened-start)/1e6)
                    samples["review"].append((shown-ready)/1e6)
                    samples["switch"].append((end-shown)/1e6)
        finally:
            terminal.write = write
        assert not d.rows(store, "send_tickets")
        for key, values in samples.items():
            print(size, key, "ms", *(round(x, 3) for x in (min(values), median(values), max(values))))


def measure(root):
    for size in (0, 4096, 1048576):
        a, data = host(root, "timing-" + str(size), size)
        samples = dict(enqueue=[], reopen=[], withdraw=[])
        try:
            for index in range(11):
                start = perf_counter_ns()
                assert a.enqueue_files(a.panes[62], data) == "queued"
                published = perf_counter_ns()
                p = reopen(a)
                loaded = perf_counter_ns()
                assert p.queue[1].selection == data[:64] and not p.running
                assert a.event(p, "select", key=p.version, arg=1) == "moved"
                selected = a.panes[62]
                then = perf_counter_ns()
                assert a.withdraw_files(selected, 1, selected.version) == "withdrawn"
                end = perf_counter_ns()
                assert a.panes[62].draft.text == "same"
                if index >= 2:
                    samples["enqueue"].append((published - start) / 1e6)
                    samples["reopen"].append((loaded - published) / 1e6)
                    samples["withdraw"].append((end - then) / 1e6)
        finally:
            a.close()
        for key, values in samples.items():
            print(size, key, "ms", *(round(x, 3) for x in (min(values), median(values), max(values))))


def main(work):
    d.BIN = work / ".build"
    terminal.TASK = d.BIN / "terminal"
    root = work / "queued-files"
    root.mkdir()
    setup_cli(root)
    transport.wire.BIN = d.BIN
    if sys.argv[2:] == ["--measure-review-memory"]:
        return measure_review_memory(root)
    if sys.argv[2:] == ["--measure-review"]:
        return measure_review(root)
    if sys.argv[2:] == ["--measure"]:
        return measure(root)
    cases = (transfers, malformed, volume, inspect_queue, inspect_limits, inspect_descriptor,
             retirement, flow, missing, late, lost, absent, providers)
    unknown = set(sys.argv[2:]).difference(case.__name__ for case in cases)
    if unknown:
        raise SystemExit(f"Unknown queue checks: {sorted(unknown)}")
    for case in cases:
        if len(sys.argv) == 2 or case.__name__ in sys.argv[2:]:
            case(root)


if __name__ == "__main__":
    main(Path(sys.argv[1]).absolute())
