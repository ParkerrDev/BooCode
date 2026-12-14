"""Exercise provider handoffs through the actual native terminal and on disk."""
from collections import defaultdict
from concurrent.futures import ThreadPoolExecutor
import fcntl
from pathlib import Path
from shutil import copyfile
from statistics import median
from struct import pack
import subprocess
import sys
from time import perf_counter_ns

import delivery_test as d
from compare import B, DOWN, HERE, HOME, END, PAGE_DOWN, QUIT, TAB, UP, client
from editor_test import BEGIN as PASTE, END as PASTE_END, SHIFT_LEFT, editor, image, saved, terminal
from forms.log import read
from forms.storage import decode, encode
from forms.table import Table, parse
from launch_test import ENTER, ESC, RELOAD, replace
from preview_test import text
from pty_test import window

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


def context(store, units):
    entries = [(1, 61, "user", "other thread", None)]
    expected = []
    for i in range(2, 47):
        role = "error" if i % 7 == 0 else ("assistant" if i % 2 == 0 else "user")
        content = f"turn {i}\n"+"猫"*units
        entries.append((i, 62, role, content, None))
        if role != "error":
            expected.append(f"{role}: {content}\n".encode())
    replace(store, "messages", entries)
    for name in ("message_versions", "message_citations", "context_versions"):
        replace(store, name, [])
    replace(store, "attachments", [(1, 46, "file", "report", "text/plain", 2, b"ok")])
    parts = []
    for line in reversed(expected[-32:]):
        if sum(map(len, parts))+len(line) > 98304:
            break
        parts.append(line)
    return len(parts), b"".join(reversed(parts))


def setup_cli(root):
    d.CLI = root / "cli/terminal"
    d.CLI.mkdir(parents=True)
    (d.CLI.parent / "desktop").symlink_to(HERE.parent / "desktop")
    (d.CLI / ".build").symlink_to(d.BIN)
    for name in ("terminal.py", "transport.py"):
        copyfile(HERE / name, d.CLI / name)


def delivery(root):
    child = root / "capture"
    child.write_text("""#!/usr/bin/env python3
from pathlib import Path
import sys
with Path(__file__).with_name("received").open("xb") as out:
    out.write(sys.stdin.buffer.read())
print('{"type":"result","subtype":"success","result":"received"}')
""")
    child.chmod(0o700)
    draft = "new request π\nsecond line".encode()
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
    for units in (3, 1100):
        store, private = d.fixture(root, f"handoff-{units}", profile="Codex")
        count, history = context(store, units)
        assert (count == 32) == (units == 3)
        sample = root / "received"
        with window(d.CLI, *d.args(store, private, child=child)) as w:
            w.screen()
            w.screen(d.paste(draft))
            shown = text(w.screen(OPEN, marker=b"Providers   Thread"))
            assert "Branch   Messages 45   Files 1" in shown, shown
            assert f"Next send   Messages {count}   Bytes {len(history)}   Files 0" in shown, shown
            w.screen(ENTER, marker=b"confirm without sending")
            w.screen(CONFIRM, marker=b"Handoff ready")
            assert not sample.exists() and draft not in (store/"log.ktl").read_bytes()
            assert d.command(store, "layout") == b"id\n61\n63\n"
            w.screen(d.SEND, marker=b"Sending in")
            w.screen(OPEN, marker=b"Finish sends")
            d.wait(w, b"Completed")
            w.finish(0, QUIT)
        expected = b"Conversation history for context:\n"+history+b"\nCurrent request:\n"+draft
        assert sample.read_bytes() == expected
        sample.unlink()
        detail, = d.rows(store, "transfer_details")
        assert detail[-3:] == (count, len(history), 0), detail
        turn, = d.rows(store, "reply_turns")
        assert turn[2] == 63 and d.rows(store, "messages")[-1][1:4] == (63, "assistant", "received")
        assert len(d.command(store, "table", "attachments", 1).splitlines()) == 3
        assert saved(private, store)[62][-1].encode() == draft
        print("terminal providers: offline Claude received", count, "messages,", len(history), "bytes and no files")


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
        context(store, 1100)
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


def orphan(root, name):
    # Model exit between the helper's real commit and the terminal's
    # private checkpoint. No terminal is present to copy the draft.
    store, private = d.fixture(root, "resume-"+name)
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
    if sys.argv[2:] == ["--measure"]:
        return measure(root)
    root = root / "provider-cases"
    root.mkdir()
    setup_cli(root)
    rust(root)
    controls(root)
    copy_limits(root)
    queued_copy(root)
    recover_copy(root)
    lost_reply(root)
    conflicts(root)
    occupied(root)
    capacity(root)
    delivery(root)


if __name__ == "__main__":
    main(Path(sys.argv[1]).absolute())
