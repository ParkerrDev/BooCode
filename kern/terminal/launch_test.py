"""Reply measurements, versioned switches and actual offline launch arguments."""
from pathlib import Path
from shutil import copyfile
from struct import pack
import subprocess
import sys

import delivery_test as d
from compare import B, DOWN, HERE, HOME, LEFT, MAGIC, PAGE_UP, QUIT, RIGHT, STORE, TAB, client, synthetic
from editor_test import BEGIN, END, SHIFT_LEFT, editor, saved, terminal
from forms.log import read
from forms.storage import decode, encode
from forms.table import Table, parse
from preview_test import text
from pty_test import window

sys.path.append(str(HERE.parent / "store"))
from workspace_fixture import empty_conversations

LAUNCH = B + b"h"
RELOAD, ESC, ENTER = b"\x12", b"\x1b", b"\r"
RUST = STORE / "harness"
MODES = ("Harness default", "P3 Code lean")
APP = HERE.parent / "provider"


def sample(root, name):
    store = synthetic(root, "launch-" + name)
    (store / "log.ktl").write_bytes(MAGIC)
    empty_conversations(store)
    for path in RUST.glob("*.ktb"):
        copyfile(path, store / path.name)
    d.command(store, "save-layout", 1, 2)
    return store, root / ("launch-private-" + name)


def replace(store, name, rows):
    path = store / (name + ".ktb")
    path.write_bytes(encode(Table(decode(path.read_bytes()).columns, tuple(rows))))


def fresh_history(root, name):
    store, private = d.fixture(root, name)
    # These fixtures replace the complete transcript and its linked rows.
    for table in ("revisions", "redo_edits", "message_versions", "message_citations",
                  "organization_plans", "context_versions", "attachments"):
        replace(store, table, [])
    return store, private


def caption(tokens, lean):
    unit = "token" if tokens == 1 else "tokens"
    return f"First request · {tokens} {unit} · {MODES[lean]}"


def rust(root):
    store, _ = sample(root, "rust")
    baseline = (store / "log.ktl").read_bytes()
    measurements = {}
    for line in (RUST / "cases.txt").read_text().splitlines():
        if line.startswith("thread "):
            thread = int(line.split()[1])
            measurements[thread] = {}
        elif measurements:
            mid, version, tokens, lean = map(int, line.split())
            measurements[thread][mid] = caption(tokens, lean)
    for thread, labels in measurements.items():
        if not labels:
            continue
        with client(d.BIN / "terminal", store, thread) as send:
            history = text(send())
            assert history.count("First request") == len(labels), history
            if thread == 1:
                assert "assistant   missing\nassistant   cap" in history
            panel = text(send(LAUNCH))
            for mid, expected in reversed(labels.items()):
                assert expected in history and expected in panel, (mid, history, panel)
                assert f"Reply {mid} " in panel and "Read only" in panel
                panel = text(send(LEFT))
            assert "Enter saves" not in text(send(b"l"))
            send(ENTER)
    assert (store / "log.ktl").read_bytes() == baseline and not (store / "sync-id").exists()
    print("terminal launch: all six frozen Rust measurements, absent, zero, cap, error and read-only")


def changes(store, baseline):
    before = read(baseline).transactions
    after = read((store / "log.ktl").read_bytes()).transactions
    assert after[:len(before)] == before
    for tx in after[len(before):]:
        assert len(tx) == 1 and tx[0].table == "harness_modes"
    return len(after) - len(before)


def controls(root):
    store, private = sample(root, "controls")
    baseline = (store / "log.ktl").read_bytes()
    with editor(private, store, 1, 2) as send:
        send()
        assert "Thread 2" in text(send(LAUNCH))
        send(ESC)
        send(None)
        send(TAB)
        send("draft 猫".encode() + SHIFT_LEFT, selected=("猫",))
        before = saved(private, store)
        assert "Reply 7 " in text(send(LAUNCH))
        assert "100000000 tokens · Harness default" in text(send(LEFT, 46, 13))
        assert "Resize to" in text(send(b"l", 45, 13))
        assert "edited" in text(send(LEFT))
        assert "Reply 4 " in text(send(RIGHT))
        send(LEFT)
        for cancel in (BEGIN+b"l\r\x11"+END, ENTER*2, b"l\r", b"x", RELOAD):
            assert "Enter saves" in text(send(b"l"))
            assert "Saved for" not in text(send(cancel))
            assert "Saved for" not in text(send(ENTER))
        send(b"l")
        assert "Enter saves" not in text(send(ENTER, 80, 18))
        assert (store / "log.ktl").read_bytes() == baseline
        assert "P3 Code lean for Claude Code? Enter saves" in text(send(b"l"))
        assert "Saved for future turns" in text(send(ENTER))
        assert "Already selected" in text(send(b"l"))
        assert "Reply 1 " in text(send(ENTER))
        send(ESC)
        assert caption(99, 0) in text(send(None, selected=("猫",)))
        menu = send(b"\x0b")
        assert any(s.strip() == "Launch settings" for _, s in menu.values())
        assert "Codex   d Default" in text(send(DOWN*5+ENTER))
        assert "Harness default for Codex? Enter saves" in text(send(b"d"))
        assert "Saved for future turns" in text(send(ENTER))
        send(b"\x03l\r", selected=("猫",))
        assert saved(private, store) == before
    assert changes(store, baseline) == 2
    assert dict(parse(d.command(store, "harness").decode()).rows) == {"codex": 0, "claude": 1}
    print("terminal launch: menus, two panes, directed selection, resize, paste and explicit choice")


def stale(root):
    store, private = sample(root, "stale")
    with editor(private, store, 1) as send:
        send()
        assert "Enter saves" in text(send(LAUNCH + LEFT*2 + b"l"))
        d.command(store, "edit", 1, 1, data=b"version changed")
        baseline = (store / "log.ktl").read_bytes()
        for key in (ENTER, b"l", ENTER):
            assert "Ctrl+R to reload" in text(send(key))
        assert (store / "log.ktl").read_bytes() == baseline
        assert "version changed" in text(send(RELOAD))
        send(b"l")
        rows = d.rows(store, "reply_context")
        replace(store, "reply_context", [(1, 1, 1), *rows[1:]])
        assert "Ctrl+R to reload" in text(send(ENTER))
        assert (store / "log.ktl").read_bytes() == baseline
        assert caption(1, 1) in text(send(RELOAD))
        with editor(root / "competing", store, 1) as other:
            other()
            other(LAUNCH + b"l")
            send(b"l")
            assert "Saved for future turns" in text(other(ENTER))
            assert "Ctrl+R to reload" in text(send(ENTER))
            assert "Claude Code   P3 Code lean" in text(send(RELOAD))
            assert "Already selected" in text(send(b"l"))
        assert changes(store, baseline) == 1
    print("terminal launch: stale reply version, changed measurement and two competing sessions")


def profiles(root):
    store, private = sample(root, "enabled")
    baseline = (store / "log.ktl").read_bytes()
    replace(store, "disabled", [(1, "Claude")])
    for thread in (1, 3, 4):
        with editor(private, store, thread) as send:
            send()
            panel = text(send(LAUNCH + b"l"))
            assert "First request" in panel and "No switch for this provider" in panel
            send(ENTER)
    replace(store, "disabled", [])
    (store / "provider_args.ktb").write_bytes(encode(Table(("id", "value"), ())))

    def profile(version):
        fields = "id version name command argc home usage_file usage_account".split()
        rows = ((1, version, "Claude", "codex", 0, None, None, None),)
        (store / "provider_profiles.ktb").write_bytes(encode(Table(tuple(fields), rows)))

    profile(1)
    with editor(private, store, 1) as send:
        send()
        assert "Harness default for Codex?" in text(send(LAUNCH + b"d"))
        profile(2)
        assert "Ctrl+R to reload" in text(send(ENTER))
        assert (store / "log.ktl").read_bytes() == baseline
        send(RELOAD + b"d")
        assert "Saved for future turns" in text(send(ENTER))
    assert changes(store, baseline) == 1
    assert dict(parse(d.command(store, "harness").decode()).rows) == {"codex": 0, "claude": 0}
    print("terminal launch: hidden and unsupported providers, resolved command and profile version")


def history(root):
    store, _ = sample(root, "pages")
    rows = [(i, 1, "assistant", f"row {i}", None) for i in range(1, 301)]
    replace(store, "messages", rows)
    replace(store, "reply_context", [(i, i, 0) for i in range(1, 301)])
    with client(d.BIN / "terminal", store, 1) as send:
        assert caption(300, 0) in text(send())
        assert caption(173, 0) in text(send(HOME))
        page = send(B + PAGE_UP)
        assert caption(172, 0) in text(page)
        assert "Reply 172   172 of 300" in text(send(LAUNCH))
        assert "Reply 173   173 of 300" in text(send(RIGHT))
    rows[-1] = (300, 1, "user", "not a reply", None)
    rows[-2] = (299, 1, "assistant", "a\x1b[31m\u202eb" + "猫"*900, None)
    replace(store, "messages", rows)
    replace(store, "reply_context", [(299, 1, 1), (300, 10, 1)])
    with client(d.BIN / "terminal", store, 1) as send:
        # The frame decoder also rejects escaped color and bidi controls.
        assert caption(10, 1) not in text(send())
        panel = text(send(LAUNCH))
        assert "Reply 299   1 of 1" in panel and caption(1, 1) in panel
    for tokens, mode in ((-1, 0), (100000001, 0), (0, -1), (42, 2)):
        replace(store, "reply_context", [(299, tokens, mode)])
        p = subprocess.run([d.BIN / "terminal", store, "1"], input=pack("<III", 120, 22, 0),
                           capture_output=True, timeout=5)
        assert p.returncode and not p.stdout and b"invalid reply context" in p.stderr
    print("terminal launch: history pages, visible caption, role, control filtering and invalid data")


def excerpts(root):
    store, _ = sample(root, "excerpts")
    expected = []
    # Move the first line break across byte-search boundaries. Combining
    # marks keep the entire line visible within the 512-column limit.
    for boundary in (16, 32, 64, 128, 256, 512, 1024, 2048):
        for delta in (-2, -1, 0, 1, 2):
            size = boundary + delta
            prefix = "A" if size % 2 else "AB"
            line = prefix + "\u0301" * ((size - len(prefix)) // 2)
            assert len(line.encode()) == size
            expected.append(line)
    expected.extend(("", "猫", "AB" + "\u0301"*1022 + "猫", "a"*510))
    rows = [(i, 1, "assistant", line + "\nsecond line\n" + "x"*2050, None)
            for i, line in enumerate(expected, 1)]
    replace(store, "messages", rows)
    replace(store, "reply_context", [(r[0], 1, 0) for r in rows])
    with client(d.BIN / "terminal", store, 1) as send:
        send(w=512)
        for mid in range(len(expected), 0, -1):
            panel = send(LAUNCH if mid == len(expected) else LEFT, w=512)
            assert f"Reply {mid} " in panel[0, 5][1]
            line = expected[mid-1].encode()[:2048].decode(errors="ignore")
            assert panel[0, 7][1] == line, (mid, len(panel[0, 7][1]), len(line))
    print(f"terminal launch: {len(rows)} reply excerpts, first line bounds and UTF-8 cuts")


def refused(root):
    store, _ = sample(root, "refused")
    workspace = d.command(store, "workspace-id").decode().strip()
    baseline = (store / "log.ktl").read_bytes()
    args = ["claude", "lean", "default", workspace, "1", "1", "1", "0", "1", "0", "0"]
    other = ("0" if workspace[0] != "0" else "1") + workspace[1:]
    wrong = ("Claude", "x", "lean", other, "2", "2", "0", "1", "0", "1", "1")
    for pos, replacement in enumerate(wrong):
        selected = args.copy()
        selected[pos] = replacement
        p = subprocess.run([d.BIN / "rewind", store, "launch", *selected],
                           capture_output=True, timeout=5)
        assert p.returncode and not p.stdout, (pos, p)
    assert (store / "log.ktl").read_bytes() == baseline
    print("terminal launch: rejected 11 incorrect identity, mode and caption bindings")


def lost_reply(root):
    store, private = sample(root, "lost")
    baseline = (store / "log.ktl").read_bytes()
    directory = root / "lost-confirmation"
    directory.mkdir()
    for item in ("terminal", "store", "session"):
        (directory / item).symlink_to(d.BIN / item)
    # The real helper commits successfully but its acknowledgement is lost.
    (directory / "real").symlink_to(d.BIN / "rewind")
    proxy = directory / "rewind"
    proxy.write_text('#!/bin/sh\n"${0%/*}/real" "$@" >/dev/null\nexit $?\n')
    proxy.chmod(0o700)
    terminal.TASK = directory / "terminal"
    try:
        with editor(private, store, 1) as send:
            send()
            send(LAUNCH + b"l")
            for key in (ENTER, ENTER, b"l\r"):
                assert "Ctrl+R to reload" in text(send(key))
            assert "Claude Code   P3 Code lean" in text(send(RELOAD))
            assert "Already selected" in text(send(b"l"))
    finally:
        terminal.TASK = d.BIN / "terminal"
    assert changes(store, baseline) == 1
    print("terminal launch: lost confirmation, one durable change and explicit refresh")


def delivery(root):
    for profile in ("Codex", "Claude"):
        for lean in range(2):
            command = profile.lower()
            mode = ("default", "lean")[lean]
            store, private = d.fixture(root, f"launch-{command}-{mode}", profile)
            args = d.args(store, private, 61, child=APP / "fixture.py", profile=profile)
            # Each peer requires the exact same empty-history prompt. Its
            # Rust reference captured different first and later samples.
            expected = APP / "reference/receipt" / f"{command}-paired-{mode}.out"
            tokens, launch = map(int, expected.read_text().splitlines()[0].split("|")[-2:])
            assert launch == lean
            with window(d.CLI, *args) as w:
                w.screen()
                empty = text(w.screen(LAUNCH, marker=b"Launch settings"))
                name = "Claude Code" if command == "claude" else "Codex"
                assert "No measured replies" in empty and name+"   d Default" in empty
                if lean:
                    w.screen(b"l", marker=b"Enter saves")
                    w.screen(ENTER, marker=b"Saved for future turns")
                w.screen(ESC, marker=b"^Q quit")
                w.screen(d.paste(d.PROMPT)+d.SEND, marker=b"Sending in")
                w.screen(LAUNCH, marker=b"Wait for delivery")
                result = d.wait(w, b"Completed")
                assert caption(tokens, lean) in text(result), text(result)
                shown = text(w.screen(LAUNCH, marker=b"Launch settings"))
                assert caption(tokens, lean) in shown
                w.screen(b"d" if lean else b"l", marker=b"Enter saves")
                reloaded = w.screen(ENTER, marker=b"Saved for future turns")
                assert caption(tokens, lean) in text(reloaded)
                w.finish(0, QUIT)
            d.command(store, "compact")
            turn, = d.rows(store, "reply_turns")
            assert d.rows(store, "reply_context") == ((turn[4], tokens, lean),)
            assert len(d.rows(store, "send_tickets")) == 1
            assert dict(parse(d.command(store, "harness").decode()).rows)[command] == 1-lean
            with window(d.CLI, store, "61") as w:
                assert caption(tokens, lean) in text(w.screen())
                w.finish(0, QUIT)
            print("terminal launch: paired", command, mode, "first tokens", tokens)


def main(root):
    d.BIN = root / ".build"
    terminal.TASK = d.BIN / "terminal"
    root = root / "launch-tests"
    d.CLI = root / "launch-cli/terminal"
    d.CLI.mkdir(parents=True)
    (d.CLI.parent / "desktop").symlink_to(HERE.parent / "desktop")
    (d.CLI / ".build").symlink_to(d.BIN)
    for name in ("terminal.py", "transport.py"):
        copyfile(HERE / name, d.CLI / name)
    rust(root)
    controls(root)
    stale(root)
    profiles(root)
    history(root)
    excerpts(root)
    refused(root)
    lost_reply(root)
    delivery(root)


if __name__ == "__main__":
    main(Path(sys.argv[1]).absolute())
