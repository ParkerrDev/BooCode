"""Terminal Reply and private editor history against the desktop Rust captures."""
from contextlib import ExitStack
from hashlib import sha256
import json
from pathlib import Path
from struct import pack
from statistics import median
import sys
from time import perf_counter_ns

import delivery_test as d
from catalog_test import visible
from compare import B, HERE, LEFT, PAGE_DOWN, QUIT, RIGHT, TAB
from editor_test import (ALL, BACK, BEGIN, CLEAR, CLOSE, DELETE, END, SHIFT_LEFT, SHIFT_RIGHT,
                         START, editor, image, saved, terminal)
from launch_test import fresh_history, ENTER, ESC, RELOAD, replace
import picked_test as picked
from providers_test import no_tickets, setup_cli
from pty_test import window
from revision_test import OPEN, fixture as many, leave

REPLY, UNDO, REDO = b"\x10", B+b"u", B+b"y"


def capture(path):
    decoder = json.JSONDecoder()
    # Some quoted strings contain Unicode line separators.
    for line in (HERE.parent / "desktop/reference" / path).read_text().split("\n")[2:-2]:
        row = []
        while line.strip():
            item, end = decoder.raw_decode(line.lstrip())
            line = line.lstrip()[end:]
            row.append(item)
        yield row


def source(root, name, body, version=1, role="assistant"):
    store, private = fresh_history(root, name)
    replace(store, "messages", [(2001, 62, role, body, None)])
    replace(store, "message_versions", [(2001, version)] if version else [])
    for key in ("revisions", "redo_edits", "prompts"):
        replace(store, key, [])
    return store, private


def paste(send, text):
    data = BEGIN + text.encode() + END
    for i in range(0, len(data), 4096):
        send(data[i:i+4096], selected=None)


def state(private, store, thread=62):
    if not image(private, store).exists():
        return (0, 0, "")
    return saved(private, store).get(thread, (0, 0, ""))[-3:]


def digest(private, store):
    a, b, text = state(private, store)
    data = text.encode()
    return f"{a} {b} {len(data)} {sha256(data).hexdigest()}"


def replay(root):
    rows = list(capture("reply/actions.kn"))
    assert len(rows) == 11
    for case, (text, repeat, draft, copies, a, b, version, _, changed, expected) in enumerate(rows):
        store, private = source(root, str(case), text*repeat, version)
        draft *= copies
        if draft:
            with editor(private, store) as send:
                paste(send, draft)
                before = draft.encode()[:a].decode()
                selected = draft.encode()[min(a,b):max(a,b)].decode()
                send(START + RIGHT*len(before) + (SHIFT_LEFT if b<a else SHIFT_RIGHT)*len(selected),
                     selected=None)
        log = store / "log.ktl"
        original = log.read_bytes()
        with editor(private, store) as send:
            assert "^P Reply" in visible(send(OPEN)), case
            assert state(private, store) == (a, b, draft)
            if not version:
                replace(store, "message_versions", [(2001, 1)])
            got = visible(send(REPLY, selected=None))
            if not changed:
                assert ("Cannot verify" if not version else "Reply too long") in got, got[-240:]
                leave(send, None)
            else:
                assert "Reply in draft" in got, got[-240:]
            snapshots = [digest(private, store)]
            for keys in (UNDO, REDO):
                send(keys, selected=None)
                snapshots.append(digest(private, store))
            assert " ".join(snapshots) == expected, (case, snapshots, expected)
        assert log.read_bytes() == original
    print("reply: all 11 Rust Reply, Undo and Redo histories, including the exact byte cap")


def undo_input(key, mods, text, pane):
    if key == 13:
        return B + str(pane).encode()
    if key == 11:
        return ALL if text == "a" else (UNDO if mods == 2 else REDO)
    if key == 12:
        return text.encode()
    if key == 14:
        return d.paste(text.encode())
    return {0: SHIFT_LEFT if mods else LEFT, 1: SHIFT_RIGHT if mods else RIGHT,
            6: BACK, 7: DELETE, 15: b"\r"}[key]


def histories(root):
    store, private = source(root, "history", "Example")
    with editor(private, store, 61, 62) as send:
        paste(send, "Keep this draft.")
        send(TAB)
        paste(send, "Check the cursor.\nThen save.")
    rows = list(capture("split-black.undo.kn"))
    assert len(rows) == 86
    with editor(private, store, 61, 62) as send:
        for i, (key, mods, _, _, value, pane, a, b, text) in enumerate(rows, 1):
            keys = undo_input(key, mods, value, pane)
            if i == 65:
                # Terminal Backspace removes the grapheme. Restore the base
                # in that deletion run to match Rune's scalar-only action.
                assert keys == BACK and text == "e"
                send(BACK, selected=None)
                assert state(private, store) == (0, 0, "")
                keys = b"e"
            send(keys, selected=None)
            got = state(private, store, pane+60)
            assert got == (a, b, text), (i, got, (a, b, text))
    print("draft history: 86 desktop Rune states across two panes, one adapted Backspace")


def limits(root):
    store, private = source(root, "limits", "Example")
    with editor(private, store, 61, 62) as send:
        send(d.paste(b"x")*130)
        send(TAB + b"other" + CLOSE)
        assert state(private, store)[-1] == "x"*130
        send(UNDO*128)
        assert state(private, store)[-1] == "xx"
        assert "Nothing to undo" in visible(send(UNDO))
        send(REDO*128)
        assert state(private, store)[-1] == "x"*130
        send(CLEAR)
        for c in "abcdef":
            paste(send, c*131072)
            send(ALL, selected=None)
        send(UNDO*4, selected=None)
        assert state(private, store) == (0, 131072, "b"*131072)
        assert "Nothing to undo" in visible(send(UNDO, selected=None))
        send(REDO*4, selected=None)
        assert state(private, store) == (131072, 131072, "f"*131072)
    with editor(private, store, 62) as send:
        assert "Nothing to undo" in visible(send(UNDO))
        assert state(private, store)[-1] == "f"*131072
    print("draft history: pane removal, 128 steps, 1 MiB deltas, restart isolation")


def stale(root):
    text = "x"*600+"a"
    for change in ("body", "version", "thread", "role", "workspace", "deleted", "project"):
        store, private = source(root, change, text)
        log = store / "log.ktl"
        before = log.read_bytes()
        with editor(private, store) as send:
            send(b"private" + SHIFT_LEFT + OPEN)
            original = image(private, store).read_bytes()
            identity = (store / "sync-id").read_bytes()
            if change == "workspace":
                (store / "sync-id").write_bytes(bytes(b ^ 1 for b in identity))
            elif change == "version":
                replace(store, "message_versions", [(2001, 2)])
            elif change == "project":
                replace(store, "threads", [(62, 1, None, "New thread", "Claude", "idle", None)])
            else:
                row = (2001, 61 if change == "thread" else 62, "user" if change == "role" else "assistant",
                       text[:-1]+"b" if change == "body" else text, None)
                replace(store, "messages", [] if change == "deleted" else [row])
            assert "Cannot verify" in visible(send(REPLY)), change
            if change == "workspace":
                (store / "sync-id").write_bytes(identity)
            assert image(private, store).read_bytes() == original
            if change == "body":
                send(RELOAD)
                assert "Reply in draft" in visible(send(REPLY))
                assert state(private, store)[2] == "> "+"x"*600+"…\n\nprivate"
            else:
                leave(send, ("e",))
                assert state(private, store) == (7, 6, "private")
            assert log.read_bytes() == before
    print("reply: stale body beyond excerpt, role, thread, project, identity, version, deletion and reload")


def guards(root):
    for name, body, role in (("white", "\u2003\n \t", "assistant"), ("user", "hello", "user")):
        store, private = source(root, name, body, role=role)
        with editor(private, store) as send:
            assert "^P Reply" in visible(send(b"untouched"+OPEN, 40, 8))
            assert "Select a nonempty" in visible(send(REPLY, 40, 8))
            assert "Messages" in visible(send(REPLY + d.SEND, 40, 8))
            assert "Messages" in visible(send(REPLY))
            leave(send)
            assert state(private, store)[-1] == "untouched"
    store, private = many(root, "reply")
    with editor(private, store) as send:
        send(b"keep"+OPEN)
        send(d.paste(REPLY))
        send(b"\x07")
        assert "Messages" in visible(send(REPLY+REPLY))
        assert "Resize" in visible(send(REPLY, 39, 7))
        assert "Messages" in visible(send(REPLY))
        assert state(private, store)[-1] == "keep"
        page = visible(send(PAGE_DOWN))
        assert "Page 2" in page
        # Move to the first assistant on this page.
        for _ in range(3):
            if "› Claude" in page:
                break
            page = visible(send(b"\x1b[B"))
        assert "› Claude" in page, page[:250]
        assert "Reply in draft" in visible(send(REPLY))
        prompt = state(private, store)[2]
        assert prompt.startswith("> row ") and prompt.endswith("\n\nkeep") and prompt[2:-6] in page
        send(UNDO)
        assert state(private, store) == (0, 0, "keep")
    print("reply: narrow layout, blank and user refusals, paste, combined keys, resize and older pages")


def broken_reader(root):
    store, private = source(root, "reader", "public")
    folder = root / "reader-tools"
    folder.mkdir()
    for file in d.BIN.iterdir():
        if file.name != "picker":
            (folder / file.name).symlink_to(file)
    proxy = folder / "picker"
    valid = pack("<QQ", 2001, 1)
    responses = [(valid[:i], 0) for i in range(16)]
    responses.extend([(valid+b"x", 0), (pack("<QQ", 2002, 1), 0), (pack("<QQ", 2001, 2), 0), (valid, 1)])
    original = terminal.TASK
    try:
        terminal.TASK = folder / "terminal"
        with editor(private, store) as send:
            send(b"keep"+SHIFT_LEFT+OPEN)
            snapshot = image(private, store).read_bytes()
            for data, code in responses:
                proxy.write_text("#!/usr/bin/python3 -I\nimport sys\n"
                                 "assert sys.argv[2] == 'message-reply' and sys.argv[7] == '6'\n"
                                 "assert sys.stdin.buffer.read(6) == b'public'\n"
                                 f"sys.stdout.buffer.write({data!r})\nsys.exit({code})\n")
                proxy.chmod(0o700)
                assert "Cannot verify" in visible(send(REPLY))
                assert image(private, store).read_bytes() == snapshot
            proxy.unlink()
            proxy.symlink_to(d.BIN / "picker")
            assert "Reply in draft" in visible(send(REPLY))
            assert state(private, store)[-1] == "> public\n\nkeep"
    finally:
        terminal.TASK = original
    print("reply: 16 short replies, trailing byte, wrong ID or version, failed reader and retry")


def delivery(root):
    store, private = source(root, "send", "First\nAnswer", 0)
    replace(store, "attachments", [])
    folder = root / "send-project"
    name, _, data, _ = picked.FILES[0]
    (folder / name).write_bytes(data)
    log = store / "log.ktl"
    original = log.read_bytes()
    draft = "My question"
    prompt = "> First\n> Answer\n\n"+draft
    with window(d.CLI, *d.args(store, private, 62, child=picked.child(root))) as w:
        w.screen()
        w.screen(draft.encode()+picked.OPEN, marker=b"Attach file")
        picked.attach(w, name)
        w.screen(ESC, marker=b"^F Attached")
        selected = picked.copies(store, private)
        snapshot = selected.read_bytes()
        w.screen(OPEN, marker=b"^P Reply")
        w.screen(REPLY, marker=b"Reply in draft")
        w.screen(UNDO, marker=b"Undone")
        assert state(private, store)[-1] == draft
        w.screen(REDO, marker=b"Redone")
        assert state(private, store)[-1] == prompt
        assert selected.read_bytes() == snapshot and log.read_bytes() == original
        no_tickets(store)
        w.finish(0, QUIT)
    with window(d.CLI, *d.args(store, private, 62, child=picked.child(root))) as w:
        assert draft in visible(w.screen())
        w.screen(UNDO, marker=b"Nothing to undo")
        w.screen(OPEN, marker=b"^P Reply")
        w.screen(REPLY, marker=b"Reply in draft")
        w.screen(UNDO, marker=b"Undone")
        assert selected.read_bytes() == snapshot and state(private, store)[-1] == prompt
        w.screen(d.SEND, marker=picked.REVIEW)
        w.screen(ENTER, marker=b"Sending in")
        w.screen(d.STOP, marker=b"Cancelled")
        no_tickets(store)
        w.screen(REDO, marker=b"Redone")
        assert state(private, store)[-1] == "> First\n> Answer\n\n"+prompt
        w.screen(UNDO, marker=b"Undone")
        assert state(private, store)[-1] == prompt and selected.read_bytes() == snapshot
        w.screen(d.SEND, marker=picked.REVIEW)
        w.screen(ENTER, marker=b"Sending in")
        d.wait(w, b"Completed")
        w.screen(REDO, marker=b"Nothing to redo")
        assert not selected.exists() and 62 not in saved(private, store)
        w.finish(0, QUIT)
    (text, files), = map(json.loads, (folder / "seen").read_text().splitlines())
    history, request = text.split("\n\nCurrent request:\n")
    assert history == "Conversation history for context:\nassistant: First\nAnswer"
    assert request.split("\n\nAttached files")[0] == prompt
    attachment, = files
    assert attachment["name"] == name and attachment["hex"] == data.hex()
    ticket, = d.rows(store, "send_tickets")
    assert ticket[11] == prompt
    print("reply: private attachment, undo, redo, restart, countdown cancellation, one reviewed offline delivery")


def measure(root, typing_only):
    def sample(send, label, keys, count):
        elapsed = []
        for _ in range(count+3):
            start = perf_counter_ns()
            view = send(keys)
            elapsed.append((perf_counter_ns()-start)/1e6)
            if label == "Reply":
                assert "Reply in draft" in visible(view)
                send(UNDO)
                send(OPEN)
        elapsed = sorted(elapsed[3:])
        print(f"{size} bytes {label}, n={count}, median {median(elapsed):.3f} ms, "
              f"p95 {elapsed[(count*95-1)//100]:.3f} ms")

    for size in (64, 65536):
        store, private = source(root, f"type-{size}", "response")
        with editor(private, store) as send:
            paste(send, "a"*size)
            sample(send, "key", b"x", 51)
            sample(send, "256 keys", b"x"*256, 31)
            assert len(state(private, store)[2]) == size+54+256*34
    if not typing_only:
        for size in (64, 2097152):
            store, private = source(root, f"quote-{size}", "x"*size)
            with editor(private, store) as send:
                send(b"draft"+OPEN)
                sample(send, "Reply", REPLY, 21)


def paired(root, previous):
    # Run just one request at a time. Alternate first place on every
    # packet, keeping both pipes open and both recovery files on disk.
    current = terminal.TASK
    for size in (64, 65536):
        with ExitStack() as editors:
            pair = []
            for i, task in enumerate((previous, current)):
                terminal.TASK = task
                store, private = source(root, f"pair-{size}-{i}", "response")
                send = editors.enter_context(editor(private, store))
                paste(send, "a"*size)
                pair.append((send, private, store))
            terminal.TASK = current
            for keys in (b"x", b"x"*256):
                samples = [[], []]
                for i in range(106):
                    for index in (i%2, 1-i%2):
                        send, private, store = pair[index]
                        start = perf_counter_ns()
                        view = send(keys)
                        elapsed = (perf_counter_ns()-start)/1e6
                        if i >= 6:
                            samples[index].append(elapsed)
                        if index == i%2:
                            first = view
                        else:
                            assert view == first
                assert state(*pair[0][1:]) == state(*pair[1][1:])
                for name, values in zip(("before", "after"), samples):
                    print(f"{size} bytes {len(keys)} keys {name}, n=100, median {median(values):.3f} ms, "
                          f"p95 {sorted(values)[94]:.3f} ms")
                print(f"paired median change {median(b-a for a,b in zip(*samples)):+.3f} ms")


def main(root):
    d.BIN = root / ".build"
    terminal.TASK = d.BIN / "terminal"
    root = root / "replies"
    root.mkdir()
    if len(sys.argv) == 4 and sys.argv[2] == "--paired":
        return paired(root, Path(sys.argv[3]).resolve(strict=True))
    if sys.argv[2:] in (["--measure"], ["--typing"]):
        return measure(root, sys.argv[2] == "--typing")
    setup_cli(root)
    replay(root)
    stale(root)
    guards(root)
    broken_reader(root)
    histories(root)
    limits(root)
    delivery(root)


if __name__ == "__main__":
    main(Path(sys.argv[1]).absolute())
