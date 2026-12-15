"""Exercise provider handoffs through the actual native terminal and on disk."""
from collections import defaultdict
from concurrent.futures import ThreadPoolExecutor
from contextlib import ExitStack
import fcntl
import os
import select
from pathlib import Path
from shutil import copyfile
from statistics import median
from struct import pack, unpack
import subprocess
import sys
import tempfile
from time import perf_counter_ns

import delivery_test as d
from compare import B, DOWN, HERE, HOME, END, PAGE_DOWN, QUIT, TAB, UP, client
from editor_test import BEGIN as PASTE, END as PASTE_END, CLEAR, SHIFT_LEFT, editor, first_frame, image, saved, terminal
from forms.log import read
from forms.storage import decode, encode
from forms.table import Table, parse
from launch_test import ENTER, ESC, RELOAD, replace
from preview_test import text
from pty_test import window

sys.path.insert(0, str(HERE.parent / "accounts"))
import transfer_cases as transfer
sys.path.append(str(HERE.parent / "store"))
from workspace_fixture import empty_conversations

OPEN, CONFIRM, MENU = B+b"p", b"\x10", b"\x0b"
CUSTOM = "Café 工作"
SOURCE = HERE.parent / "accounts/reference/selection.out"
TABLES = ("threads thread_models thread_effort thread_speed thread_folders messages "
          "message_versions context_versions conversation_branches provider_transfers "
          "transfer_details prompt_models message_citations attachments prompts").split()


def profiles(store, *args, data=b""):
    command = [d.BIN / "picker", store, *map(str, args)]
    return subprocess.run(command, input=data, capture_output=True, check=True, timeout=5).stdout


def definition(name, command="codex"):
    data = f"{len(name.encode())}:{name} {len(command.encode())}:{command} [4:exec] - - -\n"
    return b"=" + data.encode()


def reference():
    stages = {}
    for line in SOURCE.read_text().splitlines():
        if line.startswith("@"):
            current = stages[line[1:]] = defaultdict(list)
        elif not line.startswith("!"):
            table, row = line.split(" ", 1)
            assert table in TABLES
            current[table].append(row)
    return stages


def seed(root, stages):
    store, private = d.fixture(root, "oracle")
    empty_conversations(store)
    for table in TABLES:
        columns = decode((store / (table+".ktb")).read_bytes()).columns
        raw = stages["seed"][table]
        if table == "attachments":
            prefix, blob = raw[0].rsplit(" 0x", 1)
            row, = parse(" ".join(columns)+"\n"+prefix+" ~").rows
            values = [(*row[:-1], bytes.fromhex(blob))]
        else:
            values = parse("\n".join([" ".join(columns), *raw])).rows
        replace(store, table, values)
    profiles(store, "add", data=definition(CUSTOM))
    return store, private


def matches(store, stages, stage):
    for name in TABLES:
        actual = d.command(store, "table", name, 1).decode().splitlines()[1:]
        assert actual == stages[stage][name], (stage, name, actual, stages[stage][name])


def choose(send, target, hint, selection=()):
    panel = text(send(OPEN))
    assert hint in panel, panel
    for _ in range(64):
        if "› "+target+"\n" in panel:
            break
        panel = text(send(DOWN))
    assert "To    "+target+"\n" in text(send(ENTER))
    return text(send(CONFIRM, selected=selection))


def no_tickets(store):
    transactions = read((store / "log.ktl").read_bytes()).transactions
    assert all(op.table != "send_tickets" for tx in transactions for op in tx)


def rust(root):
    stages = reference()
    store, private = seed(root, stages)
    matches(store, stages, "seed")
    with editor(private, store) as send:
        send()
        send(TAB)
        send("first α".encode())
        assert "Provider changed" in choose(send, CUSTOM, "Reset model and effort")
        matches(store, stages, "custom")
        choose(send, "Codex", "Reset model and effort")
        matches(store, stages, "builtin")
        send(TAB)
        selection = ("猫",)
        send("private 猫".encode()+SHIFT_LEFT, selected=selection)
        before = saved(private, store)
        assert "Handoff ready" in choose(send, CUSTOM, "Branch   Messages 2   Files 1", selection)
        matches(store, stages, "fork")
        after = saved(private, store)
        assert before[61] == after[61] and before[62] == after[62]
        assert after[63][2:] == before[62][2:]
        assert d.command(store, "layout") == b"id\n61\n63\n"
        choose(send, "Codex", "Change the recipient", selection)
        matches(store, stages, "move")
        choose(send, "Claude", "Return to the sender", selection)
        matches(store, stages, "return")
        assert saved(private, store) == after
    assert b"private " not in (store / "log.ktl").read_bytes()
    no_tickets(store)
    d.command(store, "compact")
    matches(store, stages, "return")
    with editor(private, store) as send:
        assert "private" in text(send(selected=selection), 60)
        assert "first α" in text(send(TAB, selected=selection))
    print("terminal providers: five Rust transitions across 15 tables, files, quotes, drafts and restart")


def controls(root):
    store, private = d.fixture(root, "controls")
    profiles(store, "add", data=definition("Hidden"))
    profiles(store, "hide", "Hidden", 1)
    profiles(store, "add", data=definition(CUSTOM))
    baseline = (store / "log.ktl").read_bytes()
    with client(d.BIN / "terminal", store, 61) as send:
        send()
        assert "Open with --edit" in text(send(OPEN))
    with editor(private, store) as send:
        send()
        menu = send(MENU)
        assert any(s.strip() == "Providers" for _, s in menu.values())
        panel = text(send(DOWN*6+ENTER))
        assert "Providers   Thread 62" in panel and "Hidden" not in panel
        assert "Resize to" in text(send(ENTER, 53, 14))
        assert "› Codex" in text(send(CONFIRM, 54, 14))
        for key in (PASTE+CONFIRM+b"\r\x11"+PASTE_END, CONFIRM*2, b"x", RELOAD):
            assert "confirm without sending" in text(send(ENTER))
            send(key)
            assert "Providers   Thread 62" in text(send(CONFIRM))
        send(ENTER)
        assert "Enter review" in text(send(CONFIRM, 90, 18))
        send(ENTER+CONFIRM)
        send(ESC)
        send(None)
        assert (store / "log.ktl").read_bytes() == baseline
        assert "Save only" in text(send(OPEN+END))
        assert "Codex   d Default" in text(send(b"h"))
        send(b"l")
        assert "Saved for future turns" in text(send(ENTER))
        send(ESC)
        panel = text(send(None))
        assert "› "+CUSTOM in panel and "P3 Code lean" in panel
        assert "OpenCode" in text(send(HOME+DOWN))
        send(ENTER)
        assert "Provider changed" in text(send(CONFIRM))
    assert d.rows(store, "threads")[-1][4] == "OpenCode"
    assert dict(parse(d.command(store, "harness").decode()).rows)["codex"] == 1
    log = read((store/"log.ktl").read_bytes()).transactions
    assert {op.table for op in log[-2]} == {"harness_modes"}
    no_tickets(store)
    print("terminal providers: viewer, menu, profile settings, paste, resize and separate confirmation")


def setup_cli(root):
    d.CLI = root / "cli/terminal"
    d.CLI.mkdir(parents=True)
    (d.CLI.parent / "desktop").symlink_to(HERE.parent / "desktop")
    (d.CLI / ".build").symlink_to(d.BIN)
    for name in ("terminal.py", "transport.py"):
        copyfile(HERE / name, d.CLI / name)


def delivery(root):
    child = transfer.capture(root)
    draft = transfer.DRAFT.encode()
    for pick, result in ((HOME, b"Reopen with its executable"), (END, b"No terminal launcher")):
        store, private = d.fixture(root, f"unmapped-{len(result)}")
        profiles(store, "add", data=definition(CUSTOM))
        with window(d.CLI, *d.args(store, private, child=child)) as w:
            w.screen()
            w.screen(d.paste(draft))
            w.screen(OPEN+pick+ENTER, marker=b"confirm without sending")
            w.screen(CONFIRM, marker=result)
            w.screen(d.SEND, marker=b"Target unavailable")
            w.finish(0, QUIT)
        assert not (root / "received").exists()
        assert saved(private, store)[62][-1].encode() == draft
        no_tickets(store)
    for case, count, size, digest in transfer.reference():
        store, private = d.fixture(root, f"handoff-{case}", profile="Codex")
        transfer.seed(store, case)
        sample = root / "received"
        with window(d.CLI, *d.args(store, private, child=child)) as w:
            w.screen()
            w.screen(d.paste(draft))
            shown = text(w.screen(OPEN, marker=b"Providers   Thread"))
            assert "Branch   Messages 45   Files 1" in shown, shown
            assert f"Next send   Messages {count}   Bytes {size}   Files 0" in shown, shown
            w.screen(ENTER, marker=b"confirm without sending")
            w.screen(CONFIRM, marker=b"Handoff ready")
            assert not sample.exists() and draft not in (store/"log.ktl").read_bytes()
            assert d.command(store, "layout") == b"id\n61\n63\n"
            w.screen(d.SEND, marker=b"Sending in")
            w.screen(OPEN, marker=b"Finish sends")
            d.wait(w, b"Completed")
            w.finish(0, QUIT)
        transfer.verify(root, digest)
        detail, = d.rows(store, "transfer_details")
        assert detail[-3:] == (count, size, 0), detail
        turn, = d.rows(store, "reply_turns")
        assert turn[2] == 63 and d.rows(store, "messages")[-1][1:4] == (63, "assistant", "received")
        assert len(d.command(store, "table", "attachments", 1).splitlines()) == 3
        assert saved(private, store)[62][-1].encode() == draft
        print("terminal providers: offline Claude received", count, "messages,", size, "bytes and no files")


def conflicts(root):
    store, private = d.fixture(root, "race")
    d.command(store, "message", 62, "sent", "user", data=b"previous")
    with editor(private, store) as a, editor(private, store) as b:
        for send in (a, b):
            send()
            assert "confirm without sending" in text(send(OPEN+ENTER))
        with ThreadPoolExecutor(max_workers=2) as pool:
            answers = list(pool.map(lambda send: text(send(CONFIRM)), (a, b)))
        assert sum("Handoff ready" in msg for msg in answers) == 1, answers
        assert sum("Choice unavailable" in msg for msg in answers) == 1, answers
    assert len(d.rows(store, "provider_transfers")) == 1
    assert d.command(store, "layout") == b"id\n61\n63\n"
    for stale in ("layout", "profile", "body", "locked", "revision", "launch"):
        store, private = d.fixture(root, f"stale-{stale}")
        with editor(private, store) as send:
            send()
            send(b"keep")
            assert "To    Codex" in text(send(OPEN+ENTER))
            with (private / "test.lock").open("wb") as lock:
                if stale == "layout":
                    d.command(store, "save-layout", 62, 61)
                elif stale == "profile":
                    profiles(store, "hide", "Codex", 0)
                elif stale == "body":
                    d.command(store, "message", 62, "remote", "user", data=b"sent elsewhere")
                elif stale == "locked":
                    workspace = (store / "sync-id").read_bytes().hex()
                    name = private / f"send.{workspace}.desktop.2.lock"
                    (private / "test.lock").rename(name)
                    name.chmod(0o600)
                    fcntl.flock(lock, fcntl.LOCK_EX)
                elif stale == "revision":
                    profiles(store, "add", data=definition("another"))
                else:
                    d.command(store, "harness", "codex", "lean")
                before = (store / "log.ktl").read_bytes()
                result = text(send(CONFIRM))
                assert "Choice unavailable" in result, (stale, result)
                assert (store / "log.ktl").read_bytes() == before
            assert saved(private, store)[62][-1] == "keep"
            if stale == "locked":
                send(RELOAD+ENTER)
                assert "Provider changed" in text(send(CONFIRM))
    print("terminal providers: one competing handoff, six stale or busy destinations and retry")


def occupied(root):
    store, private = d.fixture(root, "occupied")
    d.command(store, "message", 62, "m1", "user", data=b"history")
    with editor(private, store) as send:
        send()
        send(b"reserved")
    path = image(private, store)
    data = decode(path.read_bytes())
    header, row = data.rows
    path.write_bytes(encode(Table(data.columns, (header, (*row[:6], 63, *row[7:])))))
    with editor(private, store) as send:
        send()
        send(b"pending")
        send(OPEN+ENTER)
        before = (store / "log.ktl").read_bytes()
        assert "Choice unavailable" in text(send(CONFIRM))
        assert before == (store / "log.ktl").read_bytes()
    drafts = saved(private, store)
    assert drafts[63][-1] == "reserved" and drafts[62][-1] == "pending"
    print("terminal providers: refused to overwrite a recovered successor draft")


def lost_reply(root):
    store, private = d.fixture(root, "unconfirmed")
    d.command(store, "message", 62, "sent", "user", data=b"previous")
    cli = root / "confirmation/terminal"
    directory = cli / ".build"
    directory.mkdir(parents=True)
    (cli.parent / "desktop").symlink_to(HERE.parent / "desktop")
    for name in ("terminal.py", "transport.py"):
        copyfile(HERE / name, cli / name)
    for name in ("terminal", "store", "session", "rewind", "durable", "watch", "provider", "receipt"):
        (directory / name).symlink_to(d.BIN / name)
    (directory / "real").symlink_to(d.BIN / "picker")
    proxy = directory / "picker"
    # Forward the staging step and the viewer's answer. Simulate a broken
    # reader only after the native helper has published the real transaction.
    proxy.write_text("""#!/usr/bin/env python3
from pathlib import Path
import os, subprocess, sys
real = Path(__file__).with_name('real')
cmd = [real, *sys.argv[1:]]
if sys.argv[2] != 'provider-apply':
    os.execv(real, cmd)
with subprocess.Popen(cmd, stdin=subprocess.PIPE, stdout=subprocess.PIPE) as proc:
    proc.stdin.write(sys.stdin.buffer.read(int(sys.argv[5])))
    proc.stdin.flush()
    staged = proc.stdout.read(8)
    assert len(staged) == 8
    sys.stdout.buffer.write(staged)
    sys.stdout.flush()
    proc.stdin.write(sys.stdin.buffer.read(1))
    proc.stdin.close()
    assert proc.stdout.read() == bytes([1]) and proc.wait() == 0
""")
    proxy.chmod(0o700)
    child = HERE.parent / "provider/fixture.py"
    with window(cli, *d.args(store, private, child=child)) as w:
        w.screen()
        w.screen(b"draft")
        w.screen(OPEN+ENTER, marker=b"confirm without sending")
        for key in (CONFIRM, OPEN, CONFIRM, d.SEND):
            panel = w.screen(key, marker=b"Provider change unconfirmed")
            assert "Sending in" not in text(panel, 60)
        w.finish(0, QUIT)
    assert d.command(store, "layout") == b"id\n61\n63\n"
    assert len(d.rows(store, "provider_transfers")) == 1
    assert saved(private, store)[62][-1] == "draft"
    before = (store / "log.ktl").read_bytes()
    with window(cli, *d.args(store, private, child=child, profile="Codex")) as w:
        assert "Draft on thread 62" in text(w.screen())
        shown = text(w.screen(OPEN, marker=b"Ctrl+Y copy private draft from 62"))
        assert "Now   Codex" in shown
        restored = w.screen(d.CHECK, marker=b"Draft copied")
        assert "draft" in text(restored, 60)
        w.finish(0, QUIT)
    assert saved(private, store)[63][-1] == "draft"
    assert (store / "log.ktl").read_bytes() == before
    no_tickets(store)
    print("terminal providers: lost acknowledgement, one handoff, old draft retained and no replay")


def full_list(store):
    names = [f"Preset {i:02d} "+"猫"*12 for i in range(64)]
    profiles(store, "import", data=b"="+b"".join(definition(n)[1:] for n in names))
    return names


def capacity(root):
    store, private = d.fixture(root, "capacity")
    names = full_list(store)
    workspace = d.command(store, "workspace-id").decode().strip()
    view = profiles(store, "provider-view", 62, workspace)
    assert len(view) == 4736
    private.mkdir(mode=0o700)
    cmd = [d.BIN / "picker", store, "provider-apply", "62", "63", str(len(view)),
           "61", "62", private, workspace]
    before = (store / "log.ktl").read_bytes()
    # Include both sides of the Slop x86 byte comparison groups as well as
    # the end of the first write. The proof straddles the 4 KiB pipe chunk.
    offsets = {0, 8, 16, 24, 32, 40, 48, 56, 64, 116, 120, 124, 128, 136, 140, 144, 148, 4735}
    for edge in (64, 128, 192, 256, 320, 4032, 4096, 4288, 4480, 4672):
        offsets.update((edge-1, edge, edge+1))
    for change in sorted(offsets):
        corrupt = bytearray(view)
        corrupt[change] ^= 1
        result = subprocess.run(cmd, input=corrupt+b"\x01", capture_output=True, timeout=5)
        assert result.returncode and not result.stdout
    for proof in (view[:-1], view, view+b"\0"):
        result = subprocess.run(cmd, input=proof, capture_output=True, timeout=5)
        assert result.returncode and result.stdout == (pack("<Q", 62) if len(proof) >= len(view) else b"")
    cmd[-1] = ("0" if workspace[0] != "0" else "1")+workspace[1:]
    result = subprocess.run(cmd, input=view+b"\x01", capture_output=True, timeout=5)
    assert result.returncode and not result.stdout
    assert before == (store / "log.ktl").read_bytes()
    with editor(private, store) as send:
        send()
        assert "1 of 64" in text(send(OPEN, 54, 14))
        assert "4 of 64" in text(send(PAGE_DOWN, 54, 14))
        assert "63 of 64" in text(send(END+UP, 54, 14))
        assert "To    "+names[-1] in text(send(DOWN+ENTER, 54, 14))
        assert "Provider changed" in text(send(CONFIRM, 54, 14))
        assert "Now   "+names[-1] in text(send(OPEN))
    assert parse(profiles(store, "selection", 62).decode()).rows[0][3] == names[-1]
    no_tickets(store)
    print(f"terminal providers: 64 profiles, {len(offsets)} changed proof bytes, truncation, cancellation and identity")


def measure(root):
    for count in (4, 64):
        store, private = d.fixture(root, f"bench-{count}")
        transfer.seed(store, "bytes")
        if count == 64:
            full_list(store)
        opens, moves = [], []
        with editor(private, store) as send:
            send()
            for _ in range(50):
                start = perf_counter_ns()
                panel = send(OPEN)
                opens.append(perf_counter_ns()-start)
                assert f"1 of {count}" in text(panel)
                assert "Next send   Messages 29   Bytes 96205   Files 0" in text(panel)
                start = perf_counter_ns()
                panel = send(DOWN)
                moves.append(perf_counter_ns()-start)
                assert f"2 of {count}" in text(panel)
                send(ESC)
                send(None)
        print(f"{count} choices, 50 opens and moves, median ms",
              f"{median(opens)/1e6:.3f}", f"{median(moves)/1e6:.3f}")


def pending_forks(root, size, parked):
    store, private = d.fixture(root, f"four-{size}-{parked}")
    for _ in range(2):
        d.command(store, "thread", 3, "Claude")
    origins = [61, 62, 63, 64]
    layout = origins.copy()
    d.command(store, "save-layout", *layout)
    workspace = d.command(store, "workspace-id").decode().strip()
    drafts = []
    for pane, thread in enumerate(origins, 1):
        d.command(store, "message", thread, f"prior-{thread}", "user", data=f"message {pane}".encode())
        if size:
            body = (f"private {pane} ".encode() + b"x" * size)[:size-3] + "猫".encode()
            drafts.append(f"3 {thread} 0 {pane} {size} {size-3} {size}\n".encode() + body)
    if parked:
        drafts.append(f"3 991 0 1 0 0 {parked}\n".encode() + b"z" * parked)
    cmd = [d.BIN / "session", private, workspace, "terminal", "1"]
    data = f"replace 0 {len(drafts)}\n".encode() + b"".join(drafts)
    p = subprocess.run(cmd, input=data, capture_output=True, check=True, timeout=10)
    assert p.stdout.endswith(f"ok 1 {len(drafts)}\n".encode())
    for index, thread in enumerate(origins):
        view = profiles(store, "provider-view", thread, workspace)
        reply = profiles(store, "provider-apply", thread, 0, len(view), *layout, private, workspace,
                         data=view + b"\x01")
        assert reply == pack("<QB", 65+index, 1)
        layout[index] = 65+index
    return store, private, layout


def opening_handoffs(root, prior=None):
    for size, parked in ((0, 1048576), (128, 0), (131072, 1048576)):
        store, private, layout = pending_forks(root, size, parked)
        original = image(private, store).read_bytes()
        log = (store / "log.ktl").read_bytes()
        for n in (1, 2, 4):
            samples = defaultdict(list)
            for pair in range(23 if prior else 1):
                frames = []
                order = [prior, d.BIN] if prior else [d.BIN]
                if pair % 2:
                    order.reverse()
                for binaries in order:
                    body, ms, reads, writes = first_frame(private, store, layout[:n], True, helpers=binaries)
                    assert (f"Draft on thread {60+n}".encode() in body) == bool(size)
                    assert b"private " not in body
                    frames.append(body)
                    if binaries == d.BIN:
                        assert len(original) <= reads <= len(original) + 1024 and writes < 64, (reads, writes)
                    if pair >= 3:
                        samples[binaries].append((ms, reads, writes))
                assert frames[0] == frames[-1]
                assert image(private, store).read_bytes() == original and (store / "log.ktl").read_bytes() == log
            if prior:
                results = [tuple(round(median(v), 3) for v in zip(*samples[key])) for key in (prior, d.BIN)]
                print(size, parked, n, "panes, median (ms, read, written)", *results)
        if size and not prior:
            with editor(private, store) as send:
                for i in (64, 61, 62, 63):
                    assert f"Draft on thread {i}" in text(send())
                    assert f"copy private draft from {i}" in text(send(OPEN))
                    send(ESC)
                    send(None)
                    send(TAB)
            assert image(private, store).read_bytes() == original
    print("terminal handoffs: all four sources, absent and maximum drafts, one snapshot read and no source text")


def expect(fd, wanted):
    data = bytearray()
    while len(data) < len(wanted):
        assert select.select([fd], [], [], 5)[0], (wanted[:100], data[:100])
        chunk = os.read(fd, len(wanted)-len(data))
        assert chunk, (wanted[:100], data[:100])
        data.extend(chunk)
        assert wanted.startswith(data), (wanted[:100], data[:100])


def competing_writer(store, locked):
    with (store / "lock").open("rb") as file:
        try:
            fcntl.flock(file, fcntl.LOCK_EX | fcntl.LOCK_NB)
        except BlockingIOError:
            assert locked, "the copy retained its read lock after publication"
        else:
            assert not locked, "a writer entered while copying the private draft"


def copy_exchange(root):
    # Relay a real session one message at a time, checking the shared
    # read lock while the client waits for each private acknowledgement.
    store, private, panes = pending_forks(root, 128, 2048)
    workspace = (store / "sync-id").read_bytes().hex()
    original = saved(private, store)
    previous = (store / "log.ktl").read_bytes()
    source = original[64][-1].encode()
    with ExitStack() as stack:
        request, tx = os.pipe()
        rx, response = os.pipe()
        for fd in (request, tx, rx, response):
            stack.callback(os.close, fd)
        cmd = [d.BIN / "session", private, workspace, "terminal", "1", "panes"]
        worker = stack.enter_context(subprocess.Popen(cmd, stdin=subprocess.PIPE, stdout=subprocess.PIPE))
        args = [terminal.TASK, store, "--edit", str(tx), str(rx), workspace, "--rewind",
                d.BIN / "rewind", private, *map(str, panes)]
        task = stack.enter_context(subprocess.Popen(args, stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                                                   pass_fds=(tx, rx), restore_signals=False))
        stack.callback(task.kill)
        stack.callback(worker.kill)

        def relay(command, reply, locked=False):
            if command:
                expect(request, command)
                competing_writer(store, locked)
                worker.stdin.write(command)
                worker.stdin.flush()
            expect(worker.stdout.fileno(), reply)
            if command:
                competing_writer(store, locked)
            assert os.write(response, reply) == len(reply)

        def key(data):
            task.stdin.write(pack("<III", 174, 44, len(data)) + data)
            task.stdin.flush()

        def screen():
            length, _ = unpack("<II", task.stdout.read(8))
            assert 0 < length <= 4194304
            return task.stdout.read(length)

        empty = b"".join(f"3 {thread} 0 {i} 0 0 0\n".encode() for i, thread in enumerate(panes, 1))
        relay(b"", b"reserved 1\n")
        relay(b"open-sources 4 61 62 63 64\n" + empty, b"offers 1 15\nrows 1 0\n")
        key(b"")
        assert b"Draft on thread 64" in screen()
        key(OPEN)
        relay(b"eligible 1 3 64 68\n", b"offers 1 1\n")
        assert b"copy private draft from 64" in screen()
        key(d.CHECK)
        relay(b"take-source 1 3 64 68\n", b"rows 1 1\n3 64 0 4 128 125 128\n" + source, True)
        checkpoint = b"checkpoint 1 4\n" + empty.replace(b"68 0 4 0 0 0\n", b"68 0 4 128 125 128\n") + source
        relay(checkpoint, b"ok 2 6\n", True)
        assert b"Draft copied" in screen()
        competing_writer(store, False)
        task.stdin.close()
        assert task.wait(timeout=5) == 0
        worker.stdin.close()
        assert worker.wait(timeout=5) == 0
    after = saved(private, store)
    assert after.pop(68)[-3:] == original[64][-3:] and after == original
    assert (store / "log.ktl").read_bytes() == previous
    print("terminal handoffs: explicit copy only, one source body, writer excluded through private acknowledgement")


def wrong_offers(root):
    store, private, panes = pending_forks(root, 64, 0)
    workspace = (store / "sync-id").read_bytes().hex()
    image_before = image(private, store).read_bytes()
    # Two panes, only the first is a branch. No other bit is possible.
    bad = (b"rows 1 0\n", b"offers 1 -1\n", b"offers 1 2\n", b"offers 1 3\n",
           b"offers 1 1 0\n", b"offers 0 1\n", b"offers 1 1\nrows 2 0\n",
           b"offers 1 1\nrows 1 1\n3 65 0 1 0 0 1\nx")
    for reply in bad:
        with tempfile.TemporaryFile() as tx, tempfile.TemporaryFile() as rx:
            rx.write(b"reserved 1\n" + reply)
            rx.seek(0)
            fds = tx.fileno(), rx.fileno()
            args = [terminal.TASK, store, "--edit", *map(str, fds), workspace,
                    "--rewind", d.BIN / "rewind", private, str(panes[0]), "62"]
            p = subprocess.run(args, input=pack("<III", 120, 22, 0), pass_fds=fds,
                               capture_output=True, timeout=5)
            assert p.returncode == 2 and b"terminal:" in p.stderr and not p.stdout
            tx.seek(0)
            assert tx.read() == b"open-sources 2 61 0\n3 65 0 1 0 0 0\n3 62 0 2 0 0 0\n"
    assert image(private, store).read_bytes() == image_before
    print("terminal handoffs: eight malformed or contradictory offer replies rejected before first frame")


def orphan(root, name, earlier=None):
    # Model exit between the helper's real commit and the terminal's
    # private checkpoint. No terminal is present to copy the draft.
    store, private = d.fixture(root, "resume-"+name)
    if earlier:
        d.command(store, "message", 62, "earlier", earlier, data=b"first message")
    d.command(store, "message", 62, "sent", "user", data=b"previous")
    with editor(private, store) as send:
        send()
        send(TAB+b"other thread"+TAB)
        send("keep\n猫".encode()+SHIFT_LEFT, selected=("猫",))
    workspace = d.command(store, "workspace-id").decode().strip()
    view = profiles(store, "provider-view", 62, workspace)
    result = profiles(store, "provider-apply", 62, 0, len(view), 61, 62, private, workspace,
                      data=view+b"\x01")
    assert result == pack("<QB", 63, 1)
    assert set(saved(private, store)) == {61, 62}
    return store, private


def recover_copy(root):
    store, private = orphan(root, "selection")
    before = saved(private, store)
    log = (store / "log.ktl").read_bytes()
    with editor(private, store) as send:
        assert "Draft on thread 62" in text(send())
        assert "Ctrl+Y copy private draft from 62" in text(send(OPEN))
        for keys in (PASTE+d.CHECK+PASTE_END, d.CHECK+d.SEND, d.CHECK*2):
            assert "copy private draft" in text(send(keys))
        send(ENTER)
        assert "copy private draft" in text(send(d.CHECK))
        send(d.CHECK, 53, 14)
        assert "copy private draft" in text(send(d.CHECK))
        assert saved(private, store) == before
        assert "Draft copied" in text(send(d.CHECK, selected=("猫",)))
        after = saved(private, store)
        assert after[61] == before[61] and after[62] == before[62]
        assert after[63][2:] == before[62][2:]
        assert "copy private draft" not in text(send(OPEN))
        send(d.CHECK)
    assert (store / "log.ktl").read_bytes() == log
    d.command(store, "compact")
    with editor(private, store) as send:
        result = send(selected=("猫",))
        assert "Draft on thread" not in text(result)
        send(b"new")
        assert saved(private, store)[63][-1] == "keep\nnew"
    assert saved(private, store)[62] == before[62]

    for change in ("source", "destination", "newer", "cancelled"):
        store, private = orphan(root, change)
        if change == "cancelled":
            with editor(private, store) as send:
                send()
                choose(send, "Claude", "Return to the sender")
        with editor(private, store) as send:
            first = text(send())
            if change == "cancelled":
                assert "Draft on thread" not in first
                assert "copy private draft" not in text(send(OPEN))
                continue
            if change == "newer":
                send(b"newer")
                assert "copy private draft" not in text(send(OPEN))
                send(d.CHECK)
                assert saved(private, store)[63][-1] == "newer"
                continue
            assert "copy private draft" in text(send(OPEN))
            thread = 62 if change == "source" else 63
            d.command(store, "message", thread, "changed", "user", data=b"later")
            before = saved(private, store)
            log = (store / "log.ktl").read_bytes()
            assert "Handoff changed" in text(send(d.CHECK))
            assert saved(private, store) == before and (store / "log.ktl").read_bytes() == log
            assert "copy private draft" not in text(send(OPEN))
    print("terminal providers: explicit recovery, directed selection, stale sources, newer drafts and cancellation")


def cleared_handoff(root):
    store, private = orphan(root, "clear")
    log = (store / "log.ktl").read_bytes()
    original = saved(private, store)
    with editor(private, store) as send:
        send()
        send(OPEN)
        assert "Draft copied" in text(send(d.CHECK, selected=("猫",)))
    with editor(private, store) as send:
        send(selected=("猫",))
        assert "Draft on thread" not in text(send(CLEAR))
        assert saved(private, store) == original
        assert "copy private draft" not in text(send(OPEN)), "cleared handoff offered again"
    with editor(private, store) as send:
        assert "Draft on thread" not in text(send())
        assert "copy private draft" not in text(send(OPEN))
    assert saved(private, store) == original and (store / "log.ktl").read_bytes() == log

    mark = image(private, store).with_suffix(".cleared.3.62.63")
    assert mark.read_bytes() == b"" and mark.stat().st_mode & 0o777 == 0o600
    d.command(store, "compact")
    with editor(private, store, 63) as send:
        assert "Draft on thread" not in text(send())
        send("new 猫".encode())
    with editor(private, store) as send:
        assert "new 猫" in text(send(), 60)
        send(CLEAR)
    assert saved(private, store) == original

    # Clearing the new branch without first reopening the terminal also
    # covers a normal handoff. The new key is learned after confirmation.
    store, private = d.fixture(root, "fresh-clear")
    d.command(store, "message", 62, "sent", "user", data=b"previous")
    with editor(private, store) as send:
        send(b"draft")
        before = saved(private, store)
        assert "Handoff ready" in choose(send, "Codex", "Branch")
        send(CLEAR)
        assert saved(private, store) == before
        assert "copy private draft" not in text(send(OPEN))
    with editor(private, store) as send:
        assert "Draft on thread" not in text(send())

    # An unrelated save and a clear immediately followed by new text
    # must not silently dismiss other pending copies.
    store, private, panes = pending_forks(root, 54, 0)
    original = saved(private, store)
    with editor(private, store) as send:
        send()
        send(b"temp" + CLEAR + b"retained")
        assert not list(private.glob("*.cleared.*"))
        send(TAB + b"x" + CLEAR + TAB + "猫".encode() + b"\x7f")
        assert "Draft on thread" not in text(send())
        assert "Draft on thread 63" in text(send(TAB))
        send(TAB + CLEAR)
    assert saved(private, store) == original
    files = {x.name.split(".cleared.")[1] for x in private.glob("*.cleared.*")}
    assert files == {"3.61.65", "3.62.66", "3.64.68"}, files
    for dest in panes:
        with editor(private, store, dest) as send:
            assert ("Draft on thread" in text(send())) == (dest == 67)
            assert ("copy private draft" in text(send(OPEN))) == (dest == 67)
    with editor(private, store, 65, 67) as send:
        send()
        send(TAB + b"\x17")
        send(b"delete" + CLEAR)
    assert saved(private, store) == original and len(list(private.glob("*.cleared.*"))) == 4
    store, private = orphan(root, "via-list")
    with editor(private, store, 61) as send:
        send()
        send(CLEAR)
        assert not list(private.glob("*.cleared.*"))
        send(b"\x0f")
        send(ENTER)
        send(b"new" + CLEAR)
        assert "copy private draft" not in text(send(OPEN))
    assert image(private, store).with_suffix(".cleared.3.62.63").is_file()
    print("terminal handoffs: deliberate clears, typed replacements, compaction, pane moves and untouched offers")


def independent_handoffs(root):
    store, private = orphan(root, "windows")
    with editor(private, store) as first:
        first()
        assert "copy private draft from 62" in text(first(OPEN))
        with editor(private, store, 62) as edit:
            edit("second Ω".encode() + SHIFT_LEFT, selected=("Ω",))
        original = saved(private, store, 1)
        other = saved(private, store, 2)
        with editor(private, store) as second:
            assert "Draft on thread 62" in text(second())
            assert "Slot 2" in text(second(OPEN))
            with ThreadPoolExecutor(max_workers=2) as pool:
                results = list(pool.map(lambda send: text(send(d.CHECK, selected=None)), (first, second)))
            assert all("Draft copied" in s for s in results)
            for slot, source in ((1, original), (2, other)):
                result = saved(private, store, slot)
                assert result.pop(63)[-3:] == source[62][-3:]
                assert result == source
            first(CLEAR)
            assert "copy private draft" not in text(first(OPEN))
            assert saved(private, store, 2)[63][-1] == "second Ω"
    no_tickets(store)
    print("terminal handoffs: concurrent copies kept each slot's text, direction and dismissal private")


def stale_handoff(root):
    store, private = orphan(root, "retarget")
    with editor(private, store) as first, editor(private, store) as second:
        first()
        second()
        assert "copy private draft" in text(first(OPEN))
        choose(second, "OpenCode", "Return to the sender")
        choose(second, "Codex", "Change the recipient")
        old = image(private, store).read_bytes()
        log = (store / "log.ktl").read_bytes()
        assert "Handoff changed" in text(first(d.CHECK, selected=None)), "accepted an obsolete choice"
        assert image(private, store).read_bytes() == old
        assert "Slot 1" in text(first(OPEN))
        assert "Draft copied" in text(first(d.CHECK, selected=("猫",)))
        assert (store / "log.ktl").read_bytes() == log
    for thread in (62, 63):
        for role in ("user", "assistant", "error"):
            store, private = orphan(root, f"edit-{thread}-{role}", role)
            mid = next(r[0] for r in d.rows(store, "messages") if r[1] == thread)
            with editor(private, store) as send:
                send()
                assert "copy private draft" in text(send(OPEN))
                d.command(store, "edit", mid, 0, data=b"changed")
                d.command(store, "undo", mid, 1)
                old = image(private, store).read_bytes()
                log = (store / "log.ktl").read_bytes()
                assert "Handoff changed" in text(send(d.CHECK, selected=None)), (thread, role)
                assert image(private, store).read_bytes() == old
                assert "copy private draft" in text(send(OPEN))
                assert "Draft copied" in text(send(d.CHECK, selected=("猫",)))
                assert (store / "log.ktl").read_bytes() == log
    print("terminal handoffs: retarget and return, six restored history edits, fresh review required")


def replaced_session(root):
    for when in ("opening", "confirming", "assigning"):
        store, private = orphan(root, "replace-" + when)
        path = image(private, store)
        with editor(private, store) as send:
            send()
            if when == "confirming":
                assert "copy private draft" in text(send(OPEN))
            if when == "assigning":
                # Switch to the other pane and force a branch on that thread.
                d.command(store, "message", 61, "start", "user", data=b"hello")
                send(TAB)
                assert "To    Codex" in text(send(OPEN + ENTER))
            # Simulate a restored backup outside the cooperating window lock.
            table = decode(path.read_bytes())
            rows = tuple((*r[:4], r[4]+1, *r[5:9], 0, 3, "new") if r[6] == 62
                         else (*r[:4], r[4]+1, *r[5:]) for r in table.rows)
            snapshot = encode(Table(table.columns, rows))
            path.write_bytes(snapshot)
            log = (store / "log.ktl").read_bytes()
            key = {"opening": OPEN, "confirming": d.CHECK, "assigning": CONFIRM}[when]
            assert "Private session changed" in text(send(key))
            assert "Editing paused" in text(send(b"ignored" + TAB + CLEAR + RELOAD))
            competing_writer(store, False)
            assert path.read_bytes() == snapshot and (store / "log.ktl").read_bytes() == log
        with editor(private, store, 62) as send:
            assert "new" in text(send(selected=("new",)))
    print("terminal handoffs: private replacement paused before offer, copy or branch publication")


def handoff_windows(root):
    store, private = orphan(root, "tty")
    with editor(private, store, 62) as send:
        send(b"one")
    with window(d.CLI, "--edit", private, "--slot", "1", store) as a:
        a.screen(marker=b"Draft on thread 62")
        a.screen(OPEN, marker=b"Slot 1")
        with window(d.CLI, "--edit", private, "--slot", "2", store, "62") as b:
            b.screen(marker=b"Slot 2")
            b.screen(b"only two", marker=b"only two")
            b.finish(0, QUIT)
        with window(d.CLI, "--edit", private, "--slot", "2", store) as b:
            b.screen(marker=b"Draft on thread 62")
            b.screen(OPEN, marker=b"Slot 2")
            b.screen(DOWN + ENTER, marker=b"To    OpenCode")
            b.screen(CONFIRM, marker=b"Provider changed")
            b.screen(OPEN + ENTER, marker=b"To    Codex")
            b.screen(CONFIRM, marker=b"Provider changed")
            a.screen(d.CHECK, marker=b"Handoff changed")
            assert 63 not in saved(private, store)
            a.screen(OPEN, marker=b"copy private draft")
            a.screen(d.CHECK, marker=b"Draft copied")
            b.screen(OPEN, marker=b"copy private draft")
            b.screen(d.CHECK, marker=b"Draft copied")
            b.finish(0, QUIT)
        a.finish(0, QUIT)
    assert saved(private, store)[63][-1] == "keep\none"
    assert saved(private, store, 2)[63][-1] == "only two"
    print("terminal PTY: two slots, edited source, changed recipient, rejected stale copy and explicit retry")


def queued_copy(root):
    from queue_test import finish, prompts
    store, private = orphan(root, "held")
    args = d.args(store, private, child=HERE / "follow_child.py")
    with window(d.CLI, *args) as w:
        assert "Draft on thread 62" in text(w.screen())
        w.screen(TAB+d.SEND, marker=b"Sending in")
        d.wait(w, b"Accepted")
        w.screen(b"queued"+d.SEND, marker=b"Queued 1/1")
        w.screen(d.STOP+TAB, marker=b"Paused 1/1")
        finish(store, 1)
        d.wait(w, b"Completed")
        panel = w.screen(OPEN, marker=b"Finish sends")
        assert "copy private draft" not in text(panel)
        w.finish(0, QUIT)
    assert prompts(private) == ["queued"]
    assert saved(private, store)[62][-1] == "keep\n猫"
    assert 63 not in saved(private, store)
    print("terminal providers: paused follow-up in another pane prevented draft copy")


def copy_limits(root):
    store, private = orphan(root, "limits")
    path = image(private, store)
    workspace = (store / "sync-id").read_bytes().hex()
    for size in (131073, 131072):
        revision = decode(path.read_bytes()).rows[0][4]
        body = b"x"*(size-3)+"猫".encode()
        line = f"put {revision} 3 62 0 2 {size} {size-3} {size}\n".encode()
        result = subprocess.run([d.BIN / "session", private, workspace, "terminal", "1"],
                                input=line+body, capture_output=True, check=True, timeout=5)
        assert f"ok {revision+1} 2\n".encode() in result.stdout
        with editor(private, store) as send:
            current = text(send())
            with editor(private, store) as other:
                assert "Draft on thread" not in text(other())
                assert "copy private draft" not in text(other(OPEN))
            if size > 131072:
                assert "Draft on thread" not in current
                assert "copy private draft" not in text(send(OPEN))
                send(d.CHECK)
                assert 63 not in saved(private, store)
            else:
                assert "Draft on thread 62" in current
                send(OPEN)
                assert "Draft copied" in text(send(d.CHECK, selected=None))
                assert saved(private, store)[63][-3:] == (size, size-3, body.decode())
        assert saved(private, store)[62][-1].encode() == body
    no_tickets(store)
    print("terminal providers: exact 128 KiB recovery, oversized draft retained and another window isolated")


def main(root):
    d.BIN = root / ".build"
    terminal.TASK = d.BIN / "terminal"
    if len(sys.argv) == 4 and sys.argv[2] == "--measure-handoffs":
        return opening_handoffs(root, Path(sys.argv[3]).absolute())
    if sys.argv[2:] == ["--measure"]:
        return measure(root)
    root = root / "provider-cases"
    root.mkdir()
    setup_cli(root)
    opening_handoffs(root)
    copy_exchange(root)
    wrong_offers(root)
    rust(root)
    controls(root)
    copy_limits(root)
    queued_copy(root)
    recover_copy(root)
    cleared_handoff(root)
    independent_handoffs(root)
    stale_handoff(root)
    replaced_session(root)
    handoff_windows(root)
    lost_reply(root)
    conflicts(root)
    occupied(root)
    capacity(root)
    delivery(root)


if __name__ == "__main__":
    main(Path(sys.argv[1]).absolute())
