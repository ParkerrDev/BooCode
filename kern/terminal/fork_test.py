"""Compare terminal forks to Rust and exercise the real private store and PTYs."""
import fcntl
import json
from pathlib import Path
from statistics import median
from struct import pack, unpack
from time import perf_counter_ns
import subprocess
import sys

import delivery_test as d
from catalog_test import visible
from compare import B, END, HERE, HOME, ORACLE, PAGE_DOWN, QUIT, TAB
from editor_test import BEGIN, CLEAR, END as FINISH, SHIFT_LEFT, editor, image, saved, terminal
from forms.log import Put, read
from forms.storage import decode, encode
from forms.table import Table
from launch_test import fresh_history, ENTER, replace
from providers_test import competing_writer, expect, no_tickets, setup_cli
from pty_test import window
from revision_test import OPEN, leave

TEXT = {201: "first prompt", 202: "first reply", 203: "stopped", 204: "continued",
        205: "later edited", 206: "last reply"}
RETRY = d.SEND


def fixture(root, name, model=True):
    store, private = fresh_history(root, name)
    original = dict(TEXT)
    original[205] = "old"
    replace(store, "messages", [
        (i, 62, "error" if i == 203 else ("user" if i % 2 else "assistant"), body, None)
        for i, body in original.items()])
    replace(store, "prompts", [(1, TEXT[201]), (2, "old")])
    replace(store, "thread_models", [(62, "chosen")] if model else [])
    for name in ("revisions", "message_versions", "redo_edits", "context_versions",
                 "conversation_branches", "attachments", "message_citations"):
        replace(store, name, [])
    d.command(store, "edit", 205, 0, data=TEXT[205].encode())
    return store, private


def choose(send, message=206, body=None):
    page = visible(send(OPEN + TEXT[message].encode()))
    assert "1 of 1 " in page, page[-200:]
    current = visible(send(ENTER))
    assert f"Message {message} " in current and "Edit message" in current
    if body is not None:
        send(CLEAR + BEGIN + body.encode() + FINISH)


def messages(store, thread):
    rows = d.parse(d.command(store, "messages", thread).decode()).rows
    keys = ("id", "role", "body", "edited", "can_redo", "version")
    return [dict(zip(keys, row[:6])) for row in rows]


def verify(store, original, family, transcript, history, prompts, binding):
    source, branch = family
    assert messages(store, 62) == original
    assert messages(store, 63) == transcript
    assert source["thread"] == 62
    assert branch["thread"] == 63 and branch["origin"] == 62
    assert d.rows(store, "conversation_branches") == ((
        63, 62, 62, branch["message"], branch["version"], branch["action"]),)
    assert d.rows(store, "threads")[-1] == (63, 3, None, branch["title"], "Claude", "idle", None)
    assert d.rows(store, "thread_models") == ((62, binding), (63, binding))
    assert d.command(store, "layout") == b"id\n61\n62\n63\n"
    revs = d.rows(store, "revisions")
    assert [[r[2] for r in reversed(revs) if r[1] == m["id"]] for m in transcript] == history
    assert [r[1] for r in reversed(d.rows(store, "prompts"))] == prompts
    assert not d.rows(store, "live_turns")
    no_tickets(store)


def captures(root):
    cases = [json.loads(line) for line in (ORACLE / "fork.out").read_text().splitlines()]
    assert len(cases) == 10
    for number, (message, retry, body, prompt, *expected) in enumerate(cases):
        store, private = fixture(root, f"rust-{number}")
        initial = messages(store, 62)
        with editor(private, store) as send:
            send("mine π".encode() + SHIFT_LEFT, selected=("π",))
            original = saved(private, store)[62]
            choose(send, message, body)
            before = (store / "log.ktl").read_bytes()
            panel = visible(send(RETRY if retry else B))
            assert "Thread 62 to 63" in panel, panel
            if retry:
                assert prompt in panel.replace("\n| ", "\n"), (prompt, panel)
            assert (store / "log.ktl").read_bytes() == before
            result = visible(send(ENTER, selected=("π",)))
            assert ("Retry draft saved" if retry else "Branch created") in result, result[-170:]
            drafts = saved(private, store)
            assert drafts[62] == original
            if retry:
                assert drafts[63][-1] == prompt
            else:
                assert 63 not in drafts
            send(TAB, selected=("π",))
            assert "mine " in visible(send(TAB, selected=("π",)))
        verify(store, initial, *expected)
        with editor(private, store) as send:
            assert "63 " in visible(send(selected=("π",)))
            if retry:
                assert saved(private, store)[63][-1] == prompt
    print("terminal branches: ten Rust forks, titles, versions, histories, catalogs and retry prompts")


def protocol(root):
    store, private = fixture(root, "handshake")
    private.mkdir(mode=0o700)
    wid = d.command(store, "workspace-id").decode().strip()
    original = (store / "log.ktl").read_bytes()
    before = TEXT[205].encode()
    proposed = b"unpublished prompt"

    def request(text=proposed):
        header = pack("<12Q", 3, 1, 205, 1, len(before), 6, len(text), 2, 61, 62, 0, 0)
        return header + text + before + b"Claude" + text

    def args(mode):
        return [d.BIN / "rewind", store, "fork-" + mode, "2", "205", "1", "3",
                str(len(proposed)), "61", "62", private, wid]

    def run(cmd, packet, ok=False):
        p = subprocess.run(cmd, input=packet, capture_output=True, timeout=5)
        assert (p.returncode == 0) == ok, (cmd, p.stderr[:160])
        return p.stdout

    review = run(args("view"), request(), True)
    assert len(review) == 104 and unpack("<5Q", review[:40]) == (63, 62, 61, 62, 63)
    stamp = review[-64:]
    assert set(stamp) <= set(b"abcdef0123456789")
    confirm = args("confirm")
    packet = request() + stamp
    rejected = set()
    for tail in (b"", b"0", b"\x00"):
        staged = run(confirm, packet + tail)
        assert staged[:-32] == review and set(staged[-32:]) <= set(b"0123456789abcdef")
        rejected.add(staged[-32:])
    assert len(rejected) == 3 and not (store / "retry_receipts.ktb").exists()
    for n in (0, 95, 96, len(request())-1, len(packet)-1):
        assert not run(confirm, packet[:n])
    # A replacement of equal size would produce identical public log rows.
    altered = request(b"U" + proposed[1:])
    assert not run(confirm, altered + stamp + b"\1")
    assert not run(confirm, packet[:-1] + b"z\1")
    for index in range(12):
        pos = index * 8
        changed = bytearray(packet)
        changed[pos] ^= 1
        assert not run(confirm, changed + b"\1")
    for index, value in ((3, "1"), (4, "201"), (5, "0"), (6, "4"), (8, "62"), (-1, "0"*32)):
        altered = confirm.copy()
        altered[index] = value
        assert not run(altered, packet + b"\1")
    for text in (before, b"Claude"):
        assert not run(confirm, packet.replace(text, text.upper()) + b"\1")
    with subprocess.Popen(confirm, stdin=subprocess.PIPE, stdout=subprocess.PIPE) as task:
        task.stdin.write(packet)
        task.stdin.flush()
        expect(task.stdout.fileno(), review)
        competing_writer(store, True)
        task.kill()
        task.wait(timeout=5)
    competing_writer(store, False)
    with (private / f"send.{wid}.desktop.2.lock").open("ab") as lock:
        fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
        assert not run(confirm, packet + b"\1")
    assert (store / "log.ktl").read_bytes() == original
    committed = run(confirm, packet + b"\1", True)
    assert committed[:-33] == review and committed[-1:] == b"\1"
    receipt = committed[-33:-1]
    assert receipt not in rejected and len(receipt) == 32
    assert d.rows(store, "retry_receipts") == ((63, "Claude", 210, receipt.decode()),)
    assert not run(confirm, packet + b"\1")
    assert proposed not in (store / "log.ktl").read_bytes()
    assert len(d.rows(store, "conversation_branches")) == 1
    print("branch handshake: exact prompt, changed proof, lock, lost writer and duplicate confirmation")


def conflicts(root):
    store, private = fixture(root, "competing")
    with editor(private, store) as first, editor(root / "peer", store) as second:
        for send in (first, second):
            choose(send, 205, "changed")
            assert "Enter open draft" in visible(send(RETRY))
        assert "Retry draft saved" in visible(first(ENTER))
        for _ in range(2):
            assert "Branch cancelled" in visible(second(ENTER))
    assert len(d.rows(store, "conversation_branches")) == 1
    assert messages(store, 62)[-2]["body"] == TEXT[205]
    for change in ("earlier", "model", "layout", "file"):
        store, private = fixture(root, "competing-" + change)
        with editor(private, store) as send:
            choose(send, 206, "another ending")
            assert "Enter create branch" in visible(send(B))
            if change == "earlier":
                d.command(store, "edit", 201, 0, data=b"changed prefix")
            elif change == "model":
                replace(store, "thread_models", [(62, "other")])
            elif change == "file":
                replace(store, "attachments", [(1, 205, "source", "f", "binary", 1, b"x")])
            else:
                d.command(store, "save-layout", 62, 61)
            before = (store / "log.ktl").read_bytes()
            for _ in range(2):
                panel = visible(send(ENTER))
                assert "Branch cancelled" in panel and "another ending" in panel, panel[-200:]
            assert (store / "log.ktl").read_bytes() == before
            assert not d.rows(store, "conversation_branches")
            no_tickets(store)
    print("branches: competing terminals, changed prefix, model, file, panes and repeated Enter")


def layouts(root):
    store, private = fixture(root, "layouts")
    replace(store, "attachments", [(1, 205, "source", "f", "binary", 3, b"\0A\xff")])
    replace(store, "message_citations", [(201, '["quote"]')])
    with editor(private, store, 62) as send:
        choose(send)
        assert "Retry needs files" in visible(send(RETRY))
        assert "Saves this pane layout" in visible(send(B))
        assert "Branch created" in visible(send(ENTER))
        assert d.command(store, "layout") == b"id\n62\n63\n"
        assert d.command(store, "table", "attachments", 1).count(b"0x0041ff") == 2
        assert d.rows(store, "message_citations") == ((201, '["quote"]'), (207, '["quote"]'))
        for thread in (63, 64, 65):
            send(OPEN + b"last reply")
            assert f"Thread {thread}" in visible(send(ENTER))
            review = visible(send(B))
            if thread == 65:
                assert "Close a pane" in review
                break
            assert "Enter create branch" in review
            assert "Branch created" in visible(send(ENTER))
    branches = d.rows(store, "conversation_branches")
    assert [row[:3] for row in branches] == [(63, 62, 62), (64, 62, 63), (65, 62, 64)], branches
    assert d.command(store, "layout") == b"id\n62\n63\n64\n65\n"
    assert d.command(store, "table", "attachments", 1).count(b"0x0041ff") == 4
    no_tickets(store)
    print("branches: local layout, nested family, pane limit, binary attachments and citations")


def controls(root):
    store, private = fixture(root, "shortcuts")
    initial = (store / "log.ktl").read_bytes()
    with editor(private, store) as send:
        choose(send, 206, "edited reply")
        for key in (RETRY, ENTER):
            assert "Branch the edited reply" in visible(send(key))
        assert "Enter create branch" in visible(send(B))
        assert "edited reply" in leave(send)
        leave(send)
        leave(send)
        choose(send, 205, "review")
        assert "Edit message" in visible(send(RETRY + ENTER))
        assert "Edit message" in visible(send(B + ENTER))
        send(BEGIN + RETRY + ENTER + B + FINISH)
        assert "Edit message" in visible(send())
        send(CLEAR + b"   ")
        assert "Enter a message" in visible(send(RETRY))
        for name in (b"/github publish", b"/brain move"):
            send(CLEAR + name)
            assert "Branch unavailable" in visible(send(RETRY))
        send(CLEAR + BEGIN + b"l1\nl2\nl3\nl4\nl5\nl6\nl7\nl8" + FINISH)
        send(w=55)
        assert "Resize to 56x9" in visible(send(RETRY, w=55))
        send()
        assert "Enter open draft" in visible(send(RETRY))
        assert "PgDn or End" in visible(send(ENTER, w=56, h=9))
        assert "PgDn or End" in visible(send(PAGE_DOWN, w=56, h=9))
        assert "Enter open draft" in visible(send(END, w=56, h=9))
        assert "PgDn or End" in visible(send(HOME, w=56, h=9))
        assert "PgDn or End" in visible(send(ENTER, w=56, h=9))
        assert "Edit message" in leave(send)
    assert initial == (store / "log.ktl").read_bytes()

    store, private = d.fixture(root, "no-user")
    d.command(store, "message", 62, "new", "assistant", data=b"alone")
    with editor(private, store) as send:
        send(OPEN)
        send(ENTER)
        assert "No earlier prompt" in visible(send(RETRY))

    store, private = fixture(root, "escaped")
    text = "first\x1b[2J\u202esecond\t\\end"
    with editor(private, store) as send:
        choose(send, 205, text)
        page = visible(send(RETRY))
        assert r"first\u{1b}[2J\u{202e}second\u{9}\\end" in page, page[-200:]
        assert "Retry draft saved" in visible(send(ENTER))
        assert saved(private, store)[63][-1] == text
    no_tickets(store)
    print("branch controls: selection, grouped input, paste, resize, refusal, escape and exact bytes")


def maximum(root):
    for message, limit, key in ((205, 131072, RETRY), (206, 2097152, B)):
        store, private = fixture(root, f"full-{limit}")
        with editor(private, store) as send:
            choose(send, message)
            send(CLEAR + BEGIN)
            for _ in range(limit // 4096):
                send(b"x" * 4096)
            send(FINISH)
            assert "PgDn or End" in visible(send(key))
            assert "PgDn or End" in visible(send(ENTER))
            assert "Enter " in visible(send(END))
            result = visible(send(ENTER))
            if key == RETRY:
                assert "Retry draft saved" in result, result[-160:]
                assert saved(private, store)[63][-1] == "x" * limit
            else:
                assert "Branch created" in result, result[-160:]
                tx = read((store / "log.ktl").read_bytes()).transactions[-1]
                bodies = [op.row[3] for op in tx if isinstance(op, Put) and op.table == "messages"]
                assert bodies[-1] == "x" * limit
            no_tickets(store)
    print("branches: full 128 KiB private prompt and 2 MiB copied reply, review and End")


def delivery(root):
    store, private = fixture(root, "delivery", False)
    original = messages(store, 62)
    child = HERE.parent / "provider/fixture.py"
    with window(d.CLI, *d.args(store, private, child=child)) as w:
        w.screen()
        w.screen(b"mine" + OPEN + TEXT[201].encode(), marker=b"^Y redo")
        w.screen(ENTER, marker=b"Enter save")
        w.screen(CLEAR + d.paste(d.PROMPT), marker=b"Enter save")
        w.screen(RETRY, marker=b"Enter open draft")
        w.screen(ENTER, marker=b"Retry draft saved")
        no_tickets(store)
        assert saved(private, store)[63][-1] == d.PROMPT.decode()
        w.screen(d.SEND, marker=b"Sending in")
        w.screen(d.STOP, marker=b"Cancelled")
        w.finish(0, QUIT)
    no_tickets(store)
    assert d.PROMPT.decode() not in [x[1] for x in d.rows(store, "prompts")]
    with window(d.CLI, *d.args(store, private, child=child)) as w:
        w.screen()
        w.screen(d.SEND, marker=b"Sending in")
        d.wait(w, b"Completed")
        w.finish(0, QUIT)
    ticket, = d.rows(store, "send_tickets")
    turn, = d.rows(store, "reply_turns")
    assert ticket[11:] == (d.PROMPT.decode(), turn[1]) and turn[2] == 63
    assert messages(store, 62) == original
    assert saved(private, store)[62][-1] == "mine" and 63 not in saved(private, store)
    assert [x[1] for x in d.rows(store, "prompts")].count(d.PROMPT.decode()) == 1
    print("branch delivery: private draft first, undo, restart and one explicit synthetic turn")


def lost_reply(root):
    store, private = fixture(root, "missing", False)
    install = root / "broken"
    install.mkdir()
    setup_cli(install)
    directory = d.CLI / ".build"
    directory.unlink()
    directory.mkdir()
    for file in d.BIN.iterdir():
        (directory / ("original" if file.name == "rewind" else file.name)).symlink_to(file)
    proxy = directory / "rewind"
    proxy.write_text("""#!/usr/bin/env python3
from pathlib import Path
from struct import unpack
import os, subprocess, sys
real = Path(__file__).with_name("original")
args = [real, *sys.argv[1:]]
if sys.argv[2] != "fork-confirm":
    os.execv(real, args)
with subprocess.Popen(args, stdin=subprocess.PIPE, stdout=subprocess.PIPE) as task:
    header = sys.stdin.buffer.read(96)
    count = int(sys.argv[7]) + sum(unpack("<12Q", header)[4:7]) + 64
    task.stdin.write(header + sys.stdin.buffer.read(count))
    task.stdin.flush()
    sys.stdout.buffer.write(task.stdout.read(120 + 8 * (len(args)-10)))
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
        w.screen(RETRY, marker=b"Enter open draft")
        for key in (ENTER, OPEN, d.SEND, ENTER, CLEAR + b"overwrite"):
            page = visible(w.screen(key, marker=b"Branch unconfirmed"))
            assert "Sending in" not in page and "Copy text" in page and TEXT[205] in page
        w.finish(0, QUIT)
    assert saved(private, store)[62][-1] == "keep"
    assert len(d.rows(store, "conversation_branches")) == 1
    assert d.command(store, "layout") == b"id\n61\n62\n63\n"
    pending, = private.glob("*.retry.ktb")
    assert pending.stat().st_mode & 0o777 == 0o600
    assert 63 not in saved(private, store)
    d.command(store, "compact")
    with editor(private, store) as send:
        display = visible(send())
        assert "Recovered retry draft" in display and TEXT[205] in display, display[-190:]
    assert not pending.exists()
    assert saved(private, store)[63][-1] == TEXT[205]
    assert saved(private, store)[62][-1] == "keep"
    no_tickets(store)
    print("branches: lost reply, compacted receipt, original and recovered draft, no delivery")


def measure(root):
    preview, commit = [], []
    for index in range(13):
        store, private = fixture(root, f"sample-{index}")
        with editor(private, store) as send:
            choose(send)
            start = perf_counter_ns()
            review = send(RETRY)
            middle = perf_counter_ns()
            result = send(ENTER)
            end = perf_counter_ns()
            assert "Enter open draft" in visible(review) and "Retry draft saved" in visible(result)
            if index >= 3:
                preview.append((middle-start)/1e6)
                commit.append((end-middle)/1e6)
        assert saved(private, store)[63][-1] == TEXT[205]
    print(f"regenerate six rows, median of ten after three warmups, "
          f"preview {median(preview):.3f} ms, commit and checkpoint {median(commit):.3f} ms")


def occupied(root):
    store, private = fixture(root, "reserved")
    with editor(private, store) as send:
        send()
        send(b"recovered")
    path = image(private, store)
    data = decode(path.read_bytes())
    header, row = data.rows
    path.write_bytes(encode(Table(data.columns, (header, (*row[:6], 63, *row[7:])))))
    with editor(private, store) as send:
        send(b"keep")
        choose(send)
        before = (store / "log.ktl").read_bytes()
        for key in (B, RETRY):
            assert "A private draft already" in visible(send(key))
        assert before == (store / "log.ktl").read_bytes()
    drafts = saved(private, store)
    assert drafts[62][-1] == "keep" and drafts[63][-1] == "recovered"
    print("branches: conflicting private draft refused without shared changes")


def reopen(root):
    store, private = fixture(root, "return")
    with editor(private, store) as send:
        send(b"source draft")
        choose(send, 205, "separate draft")
        send(RETRY)
        assert "Retry draft saved" in visible(send(ENTER))
        before = (store / "log.ktl").read_bytes()
        assert "separate draft" not in visible(send(b"\x17"))
        assert "Claude  /  63" in visible(send(b"\x0f63"))
        assert "separate draft" in visible(send(ENTER))
        send(OPEN + b"later edited")
        assert "No matching messages" in visible(send())
        leave(send)
        send(TAB)
        assert "source draft" in visible(send(TAB))
        assert "later edited" in visible(send(OPEN + b"later edited"))
    assert (store / "log.ktl").read_bytes() == before
    assert saved(private, store)[62][-1] == "source draft"
    assert saved(private, store)[63][-1] == "separate draft"
    print("branches: close and reopen by thread ID, independent context and draft recovery")


def saved_deliveries(root):
    store, private = fixture(root, "saved-delivery")
    private.mkdir(mode=0o700)
    wid = d.command(store, "workspace-id").decode().strip()
    columns = tuple("format workspace client window serial pane thread kind position route "
                    "predecessor ticket follow waiting text".split())
    for client, slot in (("desktop", 2), ("terminal", 15)):
        path = private / f"send.{wid}.{client}.{slot}.ktb"
        path.touch(mode=0o600)
        base = (2, wid, client, slot, 1)
        header = base + (0, 0, 0, 0, "", "", "", 0, 0, "")
        draft = base + (1, 62, 1, 0, "", "", "", 0, 0, "unrelated text")
        path.write_bytes(encode(Table(columns, (header, draft))))
    with editor(private, store) as send:
        choose(send, 205, "recovered retry")
        review = visible(send(RETRY))
        assert "Enter open draft" in review, review[-180:]
        waiting = base + (1, 62, 3, 1, "", "", "", 0, 0, "queued")
        path.write_bytes(encode(Table(columns, (header, draft, waiting))))
        assert "Branch cancelled" in visible(send(ENTER))
        assert not d.rows(store, "conversation_branches")
        path.write_bytes(encode(Table(columns, (header, draft))))
        assert "Enter open draft" in visible(send(RETRY))
        assert "Retry draft saved" in visible(send(ENTER))
    assert saved(private, store)[63][-1] == "recovered retry"
    assert not any(text in (store / "log.ktl").read_bytes()
                   for text in (b"recovered retry", b"unrelated text"))
    print("branches: two idle delivery snapshots allowed, newly queued work cancels publication")


def main(root):
    d.BIN = root / ".build"
    terminal.TASK = d.BIN / "terminal"
    root = root / "fork-cases"
    root.mkdir()
    if sys.argv[2:] == ["--measure"]:
        measure(root)
        return
    setup_cli(root)
    captures(root)
    protocol(root)
    conflicts(root)
    layouts(root)
    reopen(root)
    occupied(root)
    saved_deliveries(root)
    controls(root)
    maximum(root)
    delivery(root)
    lost_reply(root)


if __name__ == "__main__":
    main(Path(sys.argv[1]).absolute())
