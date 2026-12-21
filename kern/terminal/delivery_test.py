"""Drive the opt-in terminal only on disposable PTYs and a local synthetic child."""
import os
from pathlib import Path
import select
import shutil
import signal
import subprocess
import sys
import test_host

from compare import CLEAR, HERE, MAGIC, Put, QUIT, TAB, frame, synthetic
from editor_test import BEGIN, END, saved, workspace_files
from forms.log import apply
from forms.storage import decode, encode
from forms.table import parse
from pty_test import read_until, window

SEND, STOP, CHECK = b"\x13", b"\x07", b"\x19"
PROMPT = 'paired "π"\n'.encode()


def command(store, *args, data=b""):
    p = subprocess.run([BIN / "store", store, *map(str, args)], input=data,
                       capture_output=True, timeout=10, check=True)
    assert not p.stderr
    return p.stdout


def rows(store, name):
    return parse(command(store, "table", name, 1).decode()).rows


def fixture(root, name, profile="Claude", *, folder=None):
    store = synthetic(root, name)
    project = root / (folder or ("paired" if profile == "Grok" else name + "-project"))
    project.mkdir()
    stat = project.stat()
    # Imported project rows retain the store fixture's boundary representation.
    ops = [Put("projects", 1, (3, "Example", f'["{project}"]', None)),
           Put("folder_identities", 1, (2, 3, str(project), f"{stat.st_dev}:{stat.st_ino}"))]
    ops.extend(Put("threads", 1, (n, 3, None, "New thread", profile, "idle", None))
               for n in (61, 62))
    files = {op.table: store / f"{op.table}.ktb" for op in ops}
    tables = {key: decode(path.read_bytes()) for key, path in files.items()}
    for key, table in apply(tables, [ops], dict.fromkeys(tables, 1)).items():
        files[key].write_bytes(encode(table))
    (store / "log.ktl").write_bytes(MAGIC)
    command(store, "save-layout", 61, 62)
    return store, root / (name + "-private")


def args(store, private, *ids, slot=None, child=None, profile="Claude"):
    flags = ["--slot", str(slot)] if slot else []
    return ["--edit", private, *flags, "--send", profile, child or CLIENT, store, *map(str, ids)]


def wait(w, marker):
    data = read_until(w.master, marker)
    return frame(data[data.rindex(CLEAR):])


def paste(text):
    return BEGIN+text+END


def success(root):
    store, private = fixture(root, "success")
    with window(CLI, *args(store, private, 61, 62)) as w:
        assert "Slot 1" in w.screen()[0, 21][1]
        held = w.screen(paste(PROMPT)+SEND, marker=b"Sending in")
        assert "3s" in held[60, 0][1] and "paired" in held[60, 19][1]
        w.screen(SEND+TAB+"new 猫".encode(), marker=b"new ")
        result = wait(w, b"Completed")
        assert "final" in "".join(line for _, line in result.values()), result
        assert result[0, 20][1] == "> new 猫▏" and result[60, 20][1] == "> "
        w.finish(0, QUIT)
    turn, = rows(store, "reply_turns")
    ticket, = rows(store, "send_tickets")
    assert ticket[11] == PROMPT.decode() and turn[1] == ticket[12] and turn[2] == 62
    assert saved(private, store)[61][-1] == "new 猫" and 62 not in saved(private, store)
    print("terminal send: one timed acceptance, exact ticket, independent typing and reply refresh")


def profiles(root):
    for profile, peer, answer in (("Codex", CLIENT, "final"),
                                  ("Grok", CLIENT.with_name("grok_fixture.py"), "answer")):
        store, private = fixture(root, profile.lower(), profile)
        with window(CLI, *args(store, private, 61, child=peer, profile=profile)) as w:
            w.screen()
            w.screen(paste(PROMPT)+SEND, marker=b"Sending in")
            result = wait(w, b"Completed")
            assert any(answer in text for _, text in result.values())
            w.finish(0, QUIT)
        turn, = rows(store, "reply_turns")
        ticket, = rows(store, "send_tickets")
        assert ticket[11:] == (PROMPT.decode(), turn[1])
        assert rows(store, "messages")[-1][1:4] == (61, "assistant", answer)
        print(f"terminal send: offline {profile} turn, bound ticket and saved reply")


def cancel(root):
    store, private = fixture(root, "cancel")
    with window(CLI, "--edit", private, store, "61") as w:
        assert w.screen()[0, 20][1] == "> ▏"
        w.screen(b"draft"+SEND)
        w.finish(0, QUIT)
    assert not list(private.glob("send.*"))
    with window(CLI, *args(store, private, 61, 62)) as w:
        w.screen()
        w.screen(paste(PROMPT)+SEND+TAB+SEND, marker=b"Sending in")
        result = w.screen(STOP+TAB+b"x", marker=b"Cancelled")
        assert "Cancelled" in result[0, 0][1] and "Cancelled" in result[60, 0][1]
        assert result[0, 20][1] == "> draft" and result[60, 20][1] == "> x▏"
        w.screen(SEND+paste(b"\x13\x07\x11"), marker=b"Cancelled")
        w.screen(b"\x15/brain local"+SEND, marker=b"ordinary text")
        w.screen(b"\x15preserve"+SEND, marker=b"Sending in")
        w.finish(128+signal.SIGTERM, sig=signal.SIGTERM)
    with window(CLI, *args(store, private, 62)) as w:
        assert w.screen()[0, 20][1] == "> preserve▏"
        w.finish(0, SEND+QUIT)
    with window(CLI, "--edit", private, store, "62") as w:
        w.screen()
        w.finish(0, b" newer"+QUIT)
    with window(CLI, *args(store, private, 62)) as w:
        assert w.screen()[0, 20][1] == "> preserve newer▏"
        w.screen(SEND, marker=b"Sending in")
        w.finish(0, STOP+QUIT)
    assert not rows(store, "reply_turns") and not rows(store, "send_tickets")
    print("terminal send: disabled default, two holds, undo, edit, paste, local command and interrupted hold")


def stale(root):
    store, private = fixture(root, "stale")
    with window(CLI, *args(store, private, 21, 2, 61, 62)) as w:
        w.screen()
        w.screen(paste(PROMPT)+SEND, marker=b"Sending in")
        command(store, "harness", "claude", "lean", "default")
        w.screen(b"\x023"+paste(PROMPT)+SEND, marker=b"Sending in")
        key = parse(command(store, "begin", 61, "Claude", data=b"other").decode()).rows[0][1]
        command(store, "finish", 61, key, "assistant", 8, data=b"reply")
        # Each countdown can repaint the other pane's blocked status.
        for _ in range(8):
            result = wait(w, b"Blocked by change")
            if all("Blocked" in result[x, 10][1] for x in (0, 60)):
                break
        assert "Blocked" in result[0, 10][1] and "Blocked" in result[60, 10][1], result
        w.screen(b"\x021child"+SEND, marker=b"Target unavailable")
        w.screen(TAB+b"mismatch"+SEND, marker=b"Target unavailable")
        w.finish(0, QUIT)
    assert not rows(store, "send_tickets") and len(rows(store, "reply_turns")) == 1
    drafts = saved(private, store)
    assert all(drafts[i][-1] == PROMPT.decode() for i in (61, 62))
    print("terminal send: changed destination, intervening turn, child thread and mismatched profile")


def empty_recovery(root):
    store = synthetic(root, "empty-recovery")
    destination = root / "uncreated"
    before = set(CLI.iterdir())
    for command_line in (("--edit", "", store, "2"),
                         args(store, "", 2, slot=1),
                         ("--edit", "", "--new-workspace", destination)):
        with window(CLI, *command_line) as w:
            assert w.child.wait(timeout=5) == 64
            assert w.child.stderr.read().startswith(b"usage:")
            assert not select.select([w.master], [], [], 0)[0]
        assert set(CLI.iterdir()) == before
        assert not (store / "sync-id").exists() and not (store / "lock").exists()
        assert not destination.exists()
    print("terminal recovery: empty directory argument refused before opening the workspace")


def slot_handoff(root):
    store, private = fixture(root, "handoff")
    before = workspace_files(store)
    offline = "--edit", private, "--slot", "16", store, "61"
    configured = args(store, private, 61, slot=16)
    secret = "private 雪"
    with window(CLI, *offline) as first:
        assert "Slot 16" in first.screen()[0, 21][1]
        first.screen(secret.encode())
        with window(CLI, *configured) as busy:
            busy.finish(2)
        first.finish(128+signal.SIGTERM, sig=signal.SIGTERM)
    assert saved(private, store, 16)[61][-1] == secret
    with window(CLI, *configured) as second:
        assert second.screen()[0, 20][1] == f"> {secret}▏"
        second.screen(b" kept")
        with window(CLI, *offline) as busy:
            busy.finish(2)
        second.finish(0, QUIT)
    with window(CLI, store, "61") as reader:
        assert all(secret not in text for _, text in reader.screen().values())
        reader.finish(0, QUIT)
    with window(CLI, *offline) as reopened:
        assert reopened.screen()[0, 20][1] == f"> {secret} kept▏"
        reopened.finish(0, QUIT)
    assert saved(private, store, 16)[61][-1] == secret+" kept"
    assert workspace_files(store) == before
    print("terminal slot 16: exclusive offline and configured edits, signal restart and read-only isolation")


def competing(root):
    store, private = fixture(root, "competing")
    with window(CLI, *args(store, private, 61, slot=1)) as first:
        first.screen()
        with window(CLI, *args(store, private, 61, slot=1)) as occupied:
            occupied.finish(2)
        with window(CLI, *args(store, private, 61)) as second:
            assert "Slot 2" in second.screen()[0, 21][1]
            first.screen(paste('stopmeta "π"\n'.encode())+SEND, marker=b"Sending in")
            wait(first, b"Accepted")
            first.screen("newer 🦀".encode(), marker=b"newer")
            second.screen(paste(PROMPT)+SEND, marker=b"Sending in")
            wait(second, b"Blocked by change")
            second.finish(0, QUIT)
        first.screen(STOP, marker=b"Stopping")
        wait(first, b"Stopped")
        first.finish(0, QUIT)
    assert len(rows(store, "send_tickets")) == len(rows(store, "reply_turns")) == 1
    assert saved(private, store)[61][-1] == "newer 🦀"
    assert saved(private, store, 2)[61][-1] == PROMPT.decode()
    print("terminal send: same slot refused, independent slots, competing thread, stop and newer typing")


def interrupted(root):
    # Drop only the watcher callbacks in this private copy of the adapter.
    # The real watcher still executes the exact bound packet and stores a reply.
    store, private = fixture(root, "interrupted")
    copy = CLI / "transport.py"
    original = copy.read_text()
    try:
        copy.write_text(original + "\nwire.Watch.poll = lambda self: 'waiting'\n")
        with window(CLI, *args(store, private, 61)) as w:
            w.screen()
            w.screen(paste(PROMPT)+SEND, marker=b"Sending in")
            wait(w, b"Starting")
            w.screen(b"new text", marker=b"new text")
            for _ in range(50):
                if any(row[1] == 61 and row[2] == "assistant" for row in rows(store, "messages")):
                    break
                wait(w, b"Starting")
            else:
                raise AssertionError("Synthetic watcher did not finish")
            w.finish(128+signal.SIGTERM, sig=signal.SIGTERM)
    finally:
        copy.write_text(original)
    ticket, = rows(store, "send_tickets")
    assert ticket[11] == PROMPT.decode() and ticket[12]
    with window(CLI, *args(store, private, 61)) as w:
        assert "Unconfirmed" in w.screen()[0, 0][1]
        assert "Unconfirmed" in w.screen(SEND)[0, 0][1]
        ledger = store / "send_tickets.ktb"
        hidden = store / "missing-ticket-table"
        ledger.rename(hidden)
        try:
            assert "Unconfirmed" in w.screen(CHECK)[0, 0][1]
            assert "Unconfirmed" in w.screen(SEND)[0, 0][1]
        finally:
            hidden.rename(ledger)
        result = w.screen(CHECK, marker=b"Accepted, check history")
        assert result[0, 20][1] == "> new text▏"
        w.finish(0, QUIT)
    with window(CLI, *args(store, private, 61)) as w:
        assert w.screen()[0, 20][1] == "> new text▏"
        w.finish(0, QUIT)
    assert tuple(rows(store, "send_tickets")) == (ticket,)
    assert len(rows(store, "reply_turns")) == 1
    print("terminal send: lost acknowledgement, explicit proof on restart, no replay or duplicate launch")


def damaged_absence(root):
    store, private = fixture(root, "damaged-absence")
    # The real store seals the missing launch. Damage only the reply in
    # the isolated adapter so the controller must withhold the draft.
    adapter = CLI / "transport.py"
    original = adapter.read_text()
    watch = CLI / ".build/watch"
    spare = watch.with_name("unused-watch")
    watch.rename(spare)
    try:
        adapter.write_text(original + """
original_store = wire.store
def damaged_store(directory, verb, *args, **kwargs):
    result = original_store(directory, verb, *args, **kwargs)
    if verb == "send-resolve":
        return result[:-1] + bytes([result[-1] ^ 1])
    return result
wire.store = damaged_store
""")
        with window(CLI, *args(store, private, 61)) as w:
            w.screen()
            w.screen(paste(PROMPT)+SEND, marker=b"Sending in")
            result = wait(w, b"Unconfirmed")
            assert result[0, 20][1] == "> ▏"
            assert "Unconfirmed" in w.screen(CHECK)[0, 0][1]
            w.finish(0, QUIT)
    finally:
        adapter.write_text(original)
        spare.rename(watch)
    ticket, = rows(store, "send_tickets")
    assert ticket[10:] == (0, "", "") and 61 not in saved(private, store)
    with window(CLI, *args(store, private, 61)) as w:
        assert "Unconfirmed" in w.screen()[0, 0][1]
        assert "Unconfirmed" in w.screen(SEND)[0, 0][1]
        result = w.screen(CHECK, marker=b"Draft recovered")
        assert "paired" in result[0, 19][1]
        w.finish(0, QUIT)
    assert saved(private, store)[61][-1] == PROMPT.decode()
    assert tuple(rows(store, "send_tickets")) == (ticket,) and not rows(store, "reply_turns")
    print("terminal send: damaged absence receipt, explicit recovery after restart, no resend")


def absent(root):
    store, private = fixture(root, "absent")
    # Leave the compiled controller and store in place. A missing watch
    # program must result in sealed absence, without saving a shared prompt.
    watch = CLI / ".build/watch"
    spare = CLI / ".build/unused-watch"
    watch.rename(spare)
    try:
        with window(CLI, *args(store, private, 61)) as w:
            w.screen()
            w.screen(paste(PROMPT)+SEND, marker=b"Sending in")
            result = wait(w, b"Draft recovered")
            assert "paired" in result[0, 19][1]
            w.finish(0, QUIT)
    finally:
        spare.rename(watch)
    ticket, = rows(store, "send_tickets")
    assert ticket[10:] == (0, "", "") and not rows(store, "reply_turns")
    assert saved(private, store)[61][-1] == PROMPT.decode()
    print("terminal send: failed launch sealed absent, prompt recovered privately")


if __name__ == "__main__":
    root = Path(sys.argv[1]).absolute()
    BIN = root / ".build"
    CLIENT = HERE.parent / "provider/fixture.py"
    CLI = root / "app/terminal"
    CLI.mkdir(parents=True)
    (CLI.parent / "desktop").symlink_to(HERE.parent / "desktop")
    shutil.copytree(BIN, CLI / ".build")
    test_host.fixture(CLI)
    failures = []
    for case in (empty_recovery, success, cancel, stale, slot_handoff, competing, interrupted,
                 absent, damaged_absence, profiles):
        try:
            case(root)
        except Exception as failure:
            failure.add_note(case.__name__)
            failures.append(failure)
    if failures:
        raise ExceptionGroup("terminal delivery failures", failures)
