"""Offline OpenCode through the same terminal, watcher and native store as other presets."""
import fcntl
from pathlib import Path
import shutil
import signal
import subprocess
import sys

import delivery_test as d
from compare import HERE, LEFT, QUIT, TAB, parse
from delivery_test import CHECK, SEND, command, fixture, paste, rows, wait
from editor_test import BACK, SHIFT_LEFT, saved
from preview_test import absent, adapter, text
from pty_test import window
from queue_test import EDIT, TOGGLE, finish, pending, prompts

CHILD = HERE.parent / "provider/opencode_fixture.py"
GATED = HERE / "opencode_child.py"


def client(store, private, *threads, preview=True, child=CHILD):
    args = d.args(store, private, *(threads or (61,)), child=child, profile="OpenCode", slot=3)
    if preview:
        args.insert(args.index(store), "--preview")
    return window(d.CLI, *args)


def target(store):
    row, = parse(command(store, "send-target", 61, "OpenCode").decode()).rows
    return row


def bound(store, address, prompt, index=0):
    workspace, route, predecessor = address
    ticket = rows(store, "send_tickets")[index]
    turn = rows(store, "reply_turns")[index]
    assert ticket[2:6] == (workspace, 1, 3, 61) and ticket[6] > 0
    assert ticket[7:9] == (route, predecessor or "")
    assert ticket[10:] == (turn[3], prompt, turn[1]) and turn[2] == 61
    user, = [r for r in rows(store, "messages") if r[0] == turn[3]]
    assert user[1:4] == (61, "user", prompt)
    assert not rows(store, "live_turns") and not rows(store, "reply_context")
    return turn


def compare_receipt(store, case, address, prompt):
    path = CHILD.parent / "reference/opencode/turns" / f"opencode-{case}-default.out"
    head, detail = path.read_text().splitlines()
    status, role, body, tools, problems, start, end = head.split("|")
    assert (start, end) == ("~", "~")
    turn = bound(store, address, prompt)
    assert len(rows(store, "send_tickets")) == len(rows(store, "reply_turns")) == 1
    thread, = [r for r in rows(store, "threads") if r[0] == 61]
    assert thread[4:6] == ("OpenCode", status)
    assert rows(store, "messages")[-1] == (turn[4], 61, role, body, None)
    usage = rows(store, "reply_usage")
    activity = rows(store, "activity")
    issues = rows(store, "turn_issues")
    assert turn[6] == len(activity) == int(tools)
    assert (issues[0][2] if issues else 0) == int(problems)
    if case == "stopmeta":
        assert not usage and issues[0][1] == turn[1]
        tool, = activity
        extra, = rows(store, "tool_details")
        assert tool[1:4] == (61, f"local:{turn[1]}:0", "tool_call") and extra[0] == tool[0]
        assert (str(extra[3]), tool[4], tool[5], extra[1]) == tuple(detail.split("|"))
    else:
        row, = usage
        assert row[1] == turn[4] and row[4] > 0 and not issues
        fields = [row[3], row[2], *row[5:]]
        assert ["~" if v is None else str(v) for v in fields] == detail.split("|")
    return body


def stock(root):
    for case, marker in (("usage", b"Completed"), ("exit", b"Failed"), ("stopmeta", b"Stopped")):
        store, private = fixture(root, "oc-" + case, "OpenCode")
        prompt = case + ' "π"\n'
        with client(store, private, preview=case != "usage") as w:
            w.screen()
            address = target(store)
            w.screen(paste(prompt.encode()) + SEND, marker=b"Sending in")
            result = None
            if case == "stopmeta":
                live = wait(w, b"waiting")
                assert "OpenCode   Tool read started\nwaiting" in text(live), text(live)
                assert "Accepted" in text(live) and "^P Review" not in text(live)
                ticket, = rows(store, "send_tickets")
                assert rows(store, "live_turns")[0][:2] == (61, ticket[12])
                w.screen("keep é👋🏿".encode() + LEFT + BACK, marker=b"keep ")
                result = w.screen(d.STOP, marker=b"Stopp")
                assert "Tool read started" not in text(result) and "waiting" not in text(result)
                assert saved(private, store, 3)[61][-3:] == (5, 5, "keep 👋🏿")
            if result is None or marker.decode() not in text(result):
                result = wait(w, marker)
            w.finish(0, QUIT)
        command(store, "compact")
        body = compare_receipt(store, case, address, prompt)
        assert body in text(result) and "OpenCode   " not in text(result)
        if case == "stopmeta":
            absent(private, "waiting", "Tool read started")
            with (root / "oc-stopmeta-project/live-group").open("rb") as lock:
                fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
        if case == "exit":
            assert "assistant   final" not in text(result)
        print(f"terminal OpenCode: {case} matched the Rust receipt after compaction")


def closed(root):
    store, private = fixture(root, "oc-disabled", "OpenCode")
    for profile, child, flags in (("opencode", CHILD, []), ("OpenCode", CHILD.name, []),
                                  ("OpenCode", CHILD, ["--review-grok"]),
                                  ("OpenCode", CHILD, ["--preview", "--review-grok"])):
        result = subprocess.run([sys.executable, "-I", "-B", d.CLI / "terminal.py",
                                 "--edit", private, "--send", profile, child, *flags, store, "61"],
                                input=b"", capture_output=True, timeout=5)
        assert result.returncode == 64 and result.stderr.startswith(b"usage:") and not result.stdout
    with window(d.CLI, store, "61") as w:
        assert w.screen() == w.screen(b"ignored"+SEND)
        w.finish(0, QUIT)
    assert not private.exists() and not (store / "sync-id").exists()
    with window(d.CLI, "--edit", private, store, "61") as w:
        w.screen()
        w.screen(b"unsent"+SEND)
        w.finish(0, QUIT)
    assert not list(private.glob("send.*")) and saved(private, store)[61][-1] == "unsent"
    with client(store, private, 2, 61) as w:
        w.screen()
        w.screen(b"local"+SEND, marker=b"Sending in")
        project = root / "oc-disabled-project"
        project.rename(root / "moved")
        project.mkdir()
        wait(w, b"Blocked by change")
        w.screen(TAB+b"wrong"+SEND, marker=b"Target unavailable")
        w.finish(0, QUIT)
    assert not rows(store, "reply_turns") and not rows(store, "send_tickets")
    assert saved(private, store, 3)[61][-1] == "local"
    print("terminal OpenCode: disabled defaults, exact name, path, Grok-only review and stale folder")


def queue(root):
    store, private = fixture(root, "oc-queue", "OpenCode")
    project = root / "oc-queue-project"
    (project / "synthetic-opencode").touch()
    first, second = "start क्क", "next é"
    draft = "kept 👋🏿"
    with client(store, private, child=GATED) as w:
        w.screen()
        address = target(store)
        w.screen(first.encode() + SEND, marker=b"Sending in")
        live = wait(w, b"OpenCode   live-1")
        assert "👩🏽‍💻é" in text(live) and "private reasoning" not in text(live)
        w.screen("next 🇬🇷".encode()+SEND+draft.encode()+LEFT+EDIT, marker=b"Save edit")
        w.screen(SHIFT_LEFT+"é".encode()+SEND, marker=b"Paused 1/1")
        assert prompts(private, 3) == [second]
        assert saved(private, store, 3)[61][-3:] == (5, 5, draft)
        resized = w.screen(resize=(16, 40), marker=b"live-1")
        assert "kept ▏👋🏿" in text(resized)
        finish(store, 1)
        result = wait(w, b"assistant   live-1")
        assert "assistant   live-1" in text(result) and "OpenCode   live-1" not in text(result)
        w.finish(128+signal.SIGTERM, sig=signal.SIGTERM)
    command(store, "compact")
    original = bound(store, address, first)
    next_address = target(store)
    assert next_address[2] and pending(private, 3)[0][9:11] == next_address[1:]
    with client(store, private, 62, 61, child=GATED) as w:
        paused = w.screen(marker=b"Paused 1/1")
        assert "next é" in text(paused, 60) and "kept ▏👋🏿" in text(paused, 60)
        assert not (project / "request-2").exists()
        w.screen(TOGGLE, marker=b"Sending soon")
        active = wait(w, b"OpenCode   live-2")
        assert "live-2" not in text(active, 0) and "OpenCode   live-1" not in text(active, 60)
        w.screen(b"!"+TAB+"other 🐈".encode(), marker=b"other")
        finish(store, 2)
        final = wait(w, b"Completed")
        assert "assistant   live-2" in text(final, 60) and "end-2" in text(final, 60)
        w.finish(0, QUIT)
    follow = bound(store, next_address, second, 1)
    assert (project / "request-1").read_bytes() == first.encode()
    previous = "live-1 👩🏽‍💻é\n\nend-1"
    expected = f"Conversation history for context:\nuser: {first}\nassistant: {previous}\n\nCurrent request:\n{second}"
    assert (project / "request-2").read_bytes() == expected.encode()
    assert len(rows(store, "send_tickets")) == 2 and original[1] != follow[1]
    assert rows(store, "messages")[-1][3] == "live-2 👩🏽‍💻é\n\nend-2"
    assert [(u[1], u[3], u[5]) for u in rows(store, "reply_usage")] == [
        (original[4], "opencode", 1), (follow[4], "opencode", 2)]
    assert not prompts(private, 3)
    assert saved(private, store, 3)[61][-1] == "kept !👋🏿"
    assert saved(private, store, 3)[62][-1] == "other 🐈"
    absent(private, "live-1", "live-2", "private reasoning")
    print("terminal OpenCode: two bound previews, grapheme edit, paused queue, restart and exact history")


def interrupted(root):
    store, private = fixture(root, "oc-interrupted", "OpenCode")
    prompt = 'usage "π"\n'
    with adapter("wire.Watch.poll = lambda self: 'waiting'"):
        with client(store, private) as w:
            w.screen()
            address = target(store)
            w.screen(paste(prompt.encode()) + SEND, marker=b"Sending in")
            wait(w, b"Starting")
            w.screen(b"newer", marker=b"newer")
            for _ in range(30):
                if rows(store, "reply_usage"):
                    break
                wait(w, b"Starting")
            else:
                raise AssertionError("missing saved reply")
            w.finish(128+signal.SIGTERM, sig=signal.SIGTERM)
    command(store, "compact")
    with client(store, private) as w:
        w.screen(marker=b"Unconfirmed")
        w.screen(SEND, marker=b"Unconfirmed")
        w.screen(CHECK, marker=b"Accepted, check history")
        w.finish(0, QUIT)
    assert saved(private, store, 3)[61][-1] == "newer"
    compare_receipt(store, "usage", address, prompt)
    print("terminal OpenCode: lost acknowledgement, explicit settlement and one saved receipt")


if __name__ == "__main__":
    root = Path(sys.argv[1]).absolute()
    d.BIN = root / ".build"
    d.CLI = root / "oc/terminal"
    d.CLI.mkdir(parents=True)
    (d.CLI.parent / "desktop").symlink_to(HERE.parent / "desktop")
    (d.CLI / ".build").symlink_to(d.BIN)
    for name in ("terminal.py", "transport.py"):
        shutil.copyfile(HERE / name, d.CLI / name)
    cases = {case.__name__: case for case in (closed, stock, queue, interrupted)}
    failures = []
    for name in sys.argv[2:] or cases:
        try:
            cases[name](root)
        except Exception as error:
            error.add_note(name)
            failures.append(error)
    if failures:
        raise ExceptionGroup("terminal OpenCode failures", failures)
