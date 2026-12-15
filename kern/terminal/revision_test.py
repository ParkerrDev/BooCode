"""Exercise the real terminal revision picker and its locked store helper."""
import fcntl
import json
from pathlib import Path
import re
import signal
from statistics import median
from struct import pack
from time import perf_counter_ns
import subprocess
import sys

import delivery_test as d
from catalog_test import visible
from compare import DOWN, END, HERE, HOME, LEFT, ORACLE, PAGE_DOWN, PAGE_UP, QUIT, RIGHT
from editor_test import BACK, BEGIN, CLEAR, END as FINISH, SHIFT_LEFT, editor, image, saved, terminal
from forms.log import Put, read, record
from launch_test import fresh_history, ENTER, ESC, RELOAD, replace
from providers_test import MENU, competing_writer, expect, no_tickets, profiles, setup_cli
from pty_test import window

OPEN, UNDO, REDO, RESET = b"\x05", CLEAR, b"\x19", b"\x07"


def fixture(root, name):
    store, private = fresh_history(root, "change-" + name)
    bodies = ("Élan 猫", "élan", "99%_case", "alpha")
    rows = []
    for i in range(2001, 2524):
        role = "error" if i % 71 == 0 else ("user" if i % 2 == 0 else "assistant")
        rows.append((i, 62, role, f"row {i} {bodies[i % 4]}", None))
    replace(store, "messages", rows)
    for key in ("revisions", "redo_edits", "message_versions"):
        replace(store, key, [])
    # Mirror the user prompt insertion trigger from catalog.sql.
    replace(store, "prompts", enumerate((r[3] for r in rows if r[2] == "user"), 1))
    return store, private


def leave(send, selected=()):
    send(ESC)
    return visible(send(None, selected=selected))


def search(send, pages):
    send(OPEN)
    hits = 0
    last = None
    for _, query, ids, more in pages:
        keys = PAGE_DOWN if query == last else RESET + query.encode()
        page = visible(send(keys, 110, 256))
        got = [int(i) for i in re.findall(r"row (\d+)", page)]
        assert got == ids, (query, len(got), len(ids), got[:3], ids[:3])
        assert ("PgDn older" in page) == (more is not None)
        if not ids:
            assert "No matching messages" in page
        last = query
        hits += len(got)
    assert "Page 2" in visible(send(RESET + PAGE_DOWN))
    assert "Page 1" in visible(send(PAGE_UP))
    assert "Page 1" in visible(send(PAGE_DOWN + HOME))
    assert "250 of 250" in visible(send(END))
    leave(send, ("π",))
    return hits


def verify_change(store, message, history, prompts):
    rows = d.parse(d.command(store, "messages", 62).decode()).rows
    row = next(r for r in rows if r[0] == message["id"])
    keys = ("id", "role", "body", "edited", "can_redo", "version")
    assert row[:6] == tuple(message[k] for k in keys), (row, message)
    previous = [r[2] for r in reversed(d.rows(store, "revisions")) if r[1] == row[0]]
    assert previous == [entry["body"] for entry in history]
    assert [r[1] for r in reversed(d.rows(store, "prompts"))] == prompts


def change(send, message, history):
    query = b"You" if message["role"] == "user" else b"Claude"
    send(OPEN + query)
    version = message["version"]
    key = {3: UNDO, 4: REDO, 5: UNDO}.get(version, ENTER)
    preview = visible(send(key))
    assert f'Message {message["id"]}   Version {version - 1}' in preview
    if key == ENTER:
        send(CLEAR + BEGIN + message["body"].encode() + FINISH)
    else:
        assert "Enter confirm" in preview and message["body"] in preview
    notice = visible(send(ENTER, selected=("π",)))
    assert "No tools rerun" in notice, notice[-180:]
    panel = visible(send(OPEN + query))
    speaker = "You" if query == b"You" else "Claude"
    assert f"› {speaker} · edited" in panel
    assert ("· redo" in panel) == message["can_redo"]
    send(ENTER)
    send(CLEAR + b"uncommitted")
    for entry in history:
        earlier = visible(send(RELOAD if entry["depth"] == 1 else LEFT))
        assert f'Earlier {entry["depth"]} of {entry["total"]}' in earlier
        assert entry["body"] in earlier, (entry, earlier)
    if len(history) > 1:
        assert "Earlier 1" in visible(send(RIGHT))
    assert "uncommitted" in leave(send)
    leave(send)
    leave(send, ("π",))


def captures(root):
    cases = [json.loads(line) for line in (ORACLE / "revision.out").read_text().splitlines()]
    pages = [r for r in cases if r[0] == "page"]
    edits = [r for r in cases if r[0] == "edit"]
    assert len(pages) == 13 and len(edits) == 12
    store, private = fixture(root, "rust")
    with editor(private, store) as send:
        send("keep π".encode() + SHIFT_LEFT, selected=("π",))
        original = image(private, store).read_bytes()
        hits = search(send, pages)
        for _, message, history, prompts in edits:
            change(send, message, history)
            verify_change(store, message, history, prompts)
            assert image(private, store).read_bytes() == original
    with editor(private, store) as send:
        assert "keep" in visible(send(selected=("π",)))
        assert "new path" in visible(send(OPEN))
        assert "Nothing to redo" in visible(send(REDO))
        assert "new path" in visible(send(b"\x12"))
    no_tickets(store)
    print(f"messages: {len(pages)} Rust pages, {hits} hits, {len(edits)} Rust changes and catalogs")


def standalone(root):
    store, private = fixture(root, "locked")
    private.mkdir(mode=0o700)
    wid = d.command(store, "workspace-id").decode().strip()
    previous = b"row 2522 99%_case"
    proposal = b"new body"
    log = store / "log.ktl"
    initial = log.read_bytes()

    def command(*, body=proposal, old=previous, thread=62, project=3, target=2522,
                version=0, action=0, role=1, workspace=wid):
        args = ("message-change", thread, project, target, version, action, len(body),
                len(old), role, private, workspace)
        return [d.BIN / "picker", store, *map(str, args)], body + old

    def refuse(**options):
        args, packet = command(**options)
        result = subprocess.run(args, input=packet + b"\x01", capture_output=True, timeout=5)
        assert result.returncode and not result.stdout, options

    for option in (dict(thread=61), dict(project=4), dict(role=2), dict(role=0),
                   dict(old=previous.upper()), dict(version=1), dict(target=2521),
                   dict(action=1), dict(workspace="0" * 32), dict(body=b"\x00"),
                   dict(body=b"\xff"), dict(body=b" ")):
        refuse(**option)
    args, packet = command()
    for reply in (None, b"", b"\x00"):
        with subprocess.Popen(args, stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                              stderr=subprocess.PIPE) as proc:
            proc.stdin.write(packet)
            proc.stdin.flush()
            expect(proc.stdout.fileno(), pack("<QQ", 2522, 0))
            competing_writer(store, True)
            if reply is None:
                proc.kill()
            else:
                proc.stdin.write(reply)
            proc.stdin.close()
            assert proc.wait(timeout=5) != 0 and not proc.stdout.read()
        competing_writer(store, False)
        assert log.read_bytes() == initial
    assert profiles(store, *args[2:], data=packet + b"\x01") == pack("<QQB", 2522, 0, 1)
    edited = log.read_bytes()
    assert edited != initial
    refuse()
    refuse(action=1, version=1, old=proposal, body=previous.upper())
    assert log.read_bytes() == edited
    args, packet = command(action=1, version=1, old=proposal, body=previous)
    assert profiles(store, *args[2:], data=packet + b"\x01") == pack("<QQB", 2522, 1, 1)
    restored = log.read_bytes()
    refuse()  # Original text is back, but the version has advanced.
    refuse(action=2, version=2, body=proposal.upper())
    assert log.read_bytes() == restored and restored != edited
    print("messages: identity, role, old and restore bodies, version, lock, cancellation and lost writer")


def controls(root):
    store, private = fixture(root, "input")
    log = store / "log.ktl"
    before = log.read_bytes()
    with editor(private, store) as send:
        assert "Edit a message" in visible(send(b"keep" + MENU))
        assert "Messages" in visible(send(DOWN * 8 + ENTER))
        assert "No earlier revision" in visible(send(UNDO))
        assert "Nothing to redo" in visible(send(REDO))
        assert "Search exceeds" in visible(send(BEGIN + b"x" * 513 + FINISH))
        assert "Invalid search" in visible(send(RESET + BEGIN + b"\xff" + FINISH))
        assert "Messages" in visible(send(RESET + ENTER))
        assert "Resize" in visible(send(ENTER, 30, 7))
        assert "Messages" in visible(send(ENTER))
        assert "Edit message" in visible(send(ENTER))
        assert "Message unchanged" in visible(send(ENTER))
        send(CLEAR + " \u2003\t".encode())
        assert "Enter a message" in visible(send(ENTER))
        send(CLEAR + b"seed")
        for raw in (b"\xc0", b"leading\x00", b"\xff"):
            assert "Invalid text" in visible(send(BEGIN + raw + FINISH))
            assert "Invalid text" in visible(send(ENTER))
        send(CLEAR + "joined 👨‍👩‍👧‍👦".encode() + BACK + b"one\n")
        send(BEGIN + "two e\u0301".encode() + FINISH + ENTER)
        assert "Edit message" in visible(send(ENTER, 42, 9))
        assert "Edit message" in visible(send(ENTER))
        assert log.read_bytes() == before
        assert "Message saved" in visible(send(ENTER))
        assert "keep" in visible(send())
        assert d.rows(store, "messages")[-1][3] == "joined one\ntwo e\u0301"
        send(OPEN)
        assert "Undo edit" in visible(send(UNDO))
        leave(send)
        assert "keep" in visible(send(b"\x03junk" + d.SEND + BEGIN))
        send(b"hidden" + FINISH)
        assert saved(private, store)[62][-1] == "keep"
        send(OPEN)
        assert "Nothing to redo" in visible(send(REDO))
    d.command(store, "compact")
    with editor(private, store) as send:
        send(OPEN)
        assert "row 2523 alpha" in visible(send(UNDO))
        assert "Edit undone" in visible(send(ENTER))
        send(OPEN)
        assert "joined one" in visible(send(REDO))
        assert "Edit redone" in visible(send(ENTER))
    no_tickets(store)
    print("messages: keyboard, menu, resize, graphemes, paste, cancellation and compaction")


def competing(root):
    store, private = fixture(root, "competing")
    other = root / "second-editor"
    with editor(private, store) as first, editor(other, store) as second:
        for send in (first, second):
            send(b"draft" + OPEN)
            send(ENTER)
        first(CLEAR + b"first")
        second(CLEAR + b"second")
        assert "Message saved" in visible(first(ENTER))
        log = store / "log.ktl"
        accepted = log.read_bytes()
        panel = visible(second(ENTER))
        assert "second" in panel and "Not saved" in panel
        assert accepted == log.read_bytes()
        leave(second)
        assert "first" in visible(second(RELOAD))
        for send in (first, second):
            send(OPEN if send == first else b"")
            assert "Undo edit" in visible(send(UNDO))
        assert "Edit undone" in visible(second(ENTER))
        assert "Not saved" in visible(first(ENTER))
        assert d.rows(store, "messages")[-1][3] == "row 2523 alpha"
        assert d.rows(store, "message_versions") == ((2523, 2),)
        assert saved(private, store)[62][-1] == saved(other, store)[62][-1] == "draft"
    print("messages: two terminals, concurrent edits, stale restore and private text isolation")


def maximum(root):
    for role, limit in (("user", 131072), ("assistant", 2097152)):
        store, private = d.fixture(root, "full-" + role)
        d.command(store, "message", 62, "new", role, data=b"short")
        with editor(private, store) as send:
            send(OPEN)
            send(ENTER)
            send(CLEAR + BEGIN)
            for _ in range(limit // 4096):
                send(b"x" * 4096)
            send(FINISH)
            assert "Text too long" in visible(send(b"x"))
            assert "Text too long" in visible(send(ENTER))
            send(BACK + b"y")
            assert "Message saved" in visible(send(ENTER))
            send(OPEN)
            send(UNDO)
            assert "Edit undone" in visible(send(ENTER))
            send(OPEN)
            send(REDO)
            assert "Edit redone" in visible(send(ENTER))
        txs = read((store / "log.ktl").read_bytes()).transactions
        bodies = [op.row[3] for tx in txs for op in tx if isinstance(op, Put) and op.table == "messages"]
        large = "x" * (limit - 1) + "y"
        assert bodies == ["short", large, "short", large]
    print("messages: full user and assistant edit, one byte over, undo and redo")


def sessions(root):
    store, private = fixture(root, "sessions")
    with window(d.CLI, store) as view:
        view.screen()
        assert "Messages" not in visible(view.screen(OPEN))
        view.finish(0, QUIT)
    log = store / "log.ktl"
    before = log.read_bytes()
    with window(d.CLI, "--edit", private, store) as w:
        w.screen()
        w.screen(b"private")
        w.screen(OPEN, marker=b"^Y redo")
        w.screen(ENTER, marker=b"Enter save")
        w.screen(CLEAR + b"never public", marker=b"Enter save")
        w.finish(128 + signal.SIGTERM, sig=signal.SIGTERM)
    assert before == log.read_bytes() and saved(private, store)[62][-1] == "private"
    assert b"never public" not in image(private, store).read_bytes()
    child = HERE.parent / "provider/fixture.py"
    with window(d.CLI, *d.args(store, private, child=child)) as w:
        assert "private" in visible(w.screen())
        w.screen(d.SEND, marker=b"Sending in")
        w.screen(OPEN, marker=b"Finish sends")
        w.screen(d.STOP, marker=b"Cancelled")
        assert before == log.read_bytes()
        w.screen(OPEN, marker=b"^Y redo")
        w.screen(ENTER, marker=b"Enter save")
        w.screen(CLEAR + b"stored", marker=b"Enter save")
        w.screen(ENTER, marker=b"Message saved")
        w.finish(0, QUIT)
    assert saved(private, store)[62][-1] == "private"
    assert d.rows(store, "messages")[-1][3] == "stored"
    no_tickets(store)
    print("messages: read-only viewer, signal, private recovery, held send and editor with delivery")


def lost_reply(root):
    # Override the helper in a disposable installation. Only drop the final
    # byte after the actual helper confirms publication and exits cleanly.
    store, private = fixture(root, "missing")
    install = root / "broken"
    install.mkdir()
    setup_cli(install)
    directory = d.CLI / ".build"
    directory.unlink()
    directory.mkdir()
    for file in d.BIN.iterdir():
        (directory / ("original" if file.name == "picker" else file.name)).symlink_to(file)
    proxy = directory / "picker"
    proxy.write_text("""#!/usr/bin/env python3
from pathlib import Path
import os, subprocess, sys
real = Path(__file__).with_name('original')
args = [real, *sys.argv[1:]]
if sys.argv[2] != "message-change":
    os.execv(real, args)
with subprocess.Popen(args, stdin=subprocess.PIPE, stdout=subprocess.PIPE) as task:
    task.stdin.write(sys.stdin.buffer.read(int(sys.argv[8]) + int(sys.argv[9])))
    task.stdin.flush()
    sys.stdout.buffer.write(task.stdout.read(16))
    sys.stdout.flush()
    task.stdin.write(sys.stdin.buffer.read(1))
    task.stdin.close()
    assert task.stdout.read() == bytes([1]) and task.wait() == 0
""")
    proxy.chmod(0o700)
    child = HERE.parent / "provider/fixture.py"
    with window(d.CLI, *d.args(store, private, child=child)) as w:
        w.screen()
        w.screen(b"keep" + OPEN, marker=b"^Y redo")
        w.screen(ENTER, marker=b"Enter save")
        w.screen(CLEAR + b"once", marker=b"Enter save")
        for key in (ENTER, OPEN, d.SEND):
            panel = visible(w.screen(key, marker=b"Edit unconfirmed"))
            assert "Sending in" not in panel
        w.finish(0, QUIT)
    assert saved(private, store)[62][-1] == "keep"
    assert d.rows(store, "message_versions") == ((2523, 1),)
    with editor(private, store) as send:
        assert "Claude · edited   once" in visible(send(OPEN))
    no_tickets(store)
    print("messages: lost acknowledgement, one durable edit, no automatic retry or delivery")


def measure(root):
    store, private = fixture(root, "timing")
    samples = []
    with editor(private, store) as send:
        send()
        for version in range(23):
            start = perf_counter_ns()
            page = send(OPEN)
            opened = perf_counter_ns()
            empty = send(b"missing")
            searched = perf_counter_ns()
            assert "1 of 250" in visible(page) and "No matching" in visible(empty)
            send(RESET)
            send(ENTER)
            send(CLEAR + f"saved reply {version}".encode())
            changing = perf_counter_ns()
            panel = send(ENTER)
            changed = perf_counter_ns()
            assert "Message saved" in visible(panel)
            if version >= 3:
                samples.append((opened - start, searched - opened, changed - changing))
    assert d.rows(store, "message_versions") == ((2523, 23),)
    print("523 messages, terminal median ms to open, miss, edit",
          *(f"{median(part)/1e6:.3f}" for part in zip(*samples)))
    large, private = fresh_history(root, "timing-long")
    body = "a" * 2097152
    replace(large, "messages", [(2001, 62, "assistant", body, None)])
    samples.clear()
    with editor(private, large) as send:
        send(OPEN)
        for version in range(13):
            start = perf_counter_ns()
            panel = send(ENTER)
            opened = perf_counter_ns()
            tail = send(BACK + b"z")
            typed = perf_counter_ns()
            assert "aaaa▏" in visible(panel) and "aaaz▏" in visible(tail)
            if version >= 3:
                samples.append((opened - start, typed - opened))
            leave(send)
    print("2 MiB ASCII reply, terminal median ms to edit and replace last byte",
          *(f"{median(part)/1e6:.3f}" for part in zip(*samples)))


def page_limit(root):
    store, private = fresh_history(root, "page-limit")
    body = "z" * 2097152
    replace(store, "messages", [(2000, 62, "user", "older", None)])
    # The Python table writer caps expanded snapshots at 8 MiB. Exercise
    # the real replay path with a sequence of full assistant replies.
    with (store / "log.ktl").open("ab") as log:
        for i in range(2001, 2017):
            log.write(record([Put("messages", 1, (i, 62, "assistant", body, None))]))
    with editor(private, store) as send:
        page = visible(send(OPEN))
        assert "1 of 16" in page and "PgDn older" in page
        page = visible(send(PAGE_DOWN))
        assert "1 of 1 " in page and "You   older" in page
        assert "1 of 16" in visible(send(PAGE_UP))
        assert "You   older" in visible(send(b"older"))
        send(ENTER)
        send(CLEAR + b"older edited")
        assert "Message saved" in visible(send(ENTER))
        send(OPEN + b"older")
        assert "You · edited   older edited" in visible(send())
    print("messages: exact 32 MiB search page, older match, edit and refreshed search")


def reserved(root):
    store, private = fixture(root, "locked-slots")
    with editor(private, store) as send:
        send(b"draft" + OPEN)
        send(ENTER)
        send(CLEAR + b"pending")
        before = (store / "log.ktl").read_bytes()
        for slot in ("desktop.2", "terminal.16"):
            path = private / f"send.{(store / 'sync-id').read_bytes().hex()}.{slot}.lock"
            with path.open("ab") as file:
                path.chmod(0o600)
                fcntl.flock(file, fcntl.LOCK_EX)
                panel = visible(send(ENTER))
                assert "pending" in panel and "Not saved" in panel
                assert (store / "log.ktl").read_bytes() == before
        assert "Message saved" in visible(send(ENTER))
    assert saved(private, store)[62][-1] == "draft"
    no_tickets(store)
    print("messages: busy desktop and terminal slots, exact retry after release")


def main(root):
    d.BIN = root / ".build"
    terminal.TASK = d.BIN / "terminal"
    root = root / "changes"
    root.mkdir()
    if sys.argv[2:] == ["--measure"]:
        return measure(root)
    setup_cli(root)
    captures(root)
    reserved(root)
    page_limit(root)
    standalone(root)
    controls(root)
    competing(root)
    maximum(root)
    sessions(root)
    lost_reply(root)


if __name__ == "__main__":
    main(Path(sys.argv[1]).absolute())
