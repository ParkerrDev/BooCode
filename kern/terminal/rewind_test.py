"""Checked workspace branches from disposable PTYs, including real local send receipts."""
from pathlib import Path
import os
import shutil
import signal
import subprocess
import sys

import delivery_test as d
from compare import CLEAR, HERE, PAGE_DOWN, PAGE_UP, QUIT, TAB, frame, parse, synthetic
from delivery_test import SEND, command, paste, rows, wait
from editor_test import BEGIN, END, HIGHLIGHT, SHIFT_LEFT, identity, image, saved
from forms.storage import decode, encode
from forms.table import Table
from preview_test import text
from pty_test import read_until, window
from review_test import ARM, CONFIRM, OPEN, escaped

REFERENCE = HERE.parent / "desktop/reference"
COMPLETED = parse((REFERENCE / "rewind.kn").read_text()).rows
FINAL = parse((REFERENCE / "rewind_final.kn").read_text()).rows
TITLE, READY, DONE = b"Rewind   Pane", b"Confirm branch", b"Branch created"
REFUSED, BUSY = b"Rewind refused", b"Rewind blocked"
THREADS = ((101, 1, None, "Parser", "Codex", "idle", None),
           (102, 1, None, "Second", "Codex", "idle", None))
MESSAGES = ((50001, 101, "user", "keep this", None), (50002, 101, "assistant", "earlier answer", None),
            (50003, 101, "user", "Fix the parser 漢字", None), (50004, 101, "assistant", "done", None),
            (50005, 102, "user", "Start a draft", None), (50006, 102, "assistant", "second answer", None))
TURNS = ((1, "prior", 101, 50001, 50002, 0, 0), (2, "latest", 101, 50003, 50004, 0, 0),
         (3, "single", 102, 50005, 50006, 0, 0))


def replace(store, name, data):
    path = store / f"{name}.ktb"
    path.write_bytes(encode(Table(decode(path.read_bytes()).columns, data)))


def sample(root, name):
    store = synthetic(root, name)
    for table, data in (("threads", THREADS), ("panes", ((0, 101), (1, 102))), ("messages", MESSAGES),
                        ("reply_turns", TURNS), ("context_versions", ((101, 2),)),
                        ("message_versions", ((50002, 2),))):
        replace(store, table, data)
    return store, root / (name + "-private")


def client(store, private, *ids):
    return window(d.CLI, "--edit", private, "--slot", "1", "--rewind", store, *map(str, ids))


def screen(w, keys=b"", marker=b"^Q quit"):
    if keys:
        assert os.write(w.master, keys) == len(keys)
    data = read_until(w.master, marker)
    return frame(HIGHLIGHT.sub(rb"\1", data[data.rindex(CLEAR):]))


def arm(w):
    selected = screen(w, ARM, b"branch selected")
    if READY.decode() not in text(selected):
        screen(w, marker=READY)


def messages(store, thread):
    return [m for m in rows(store, "messages") if m[1] == thread]


def order(store):
    return tuple(r[1] for r in rows(store, "panes"))


def completed(root):
    for case in COMPLETED:
        source, branch, revision, prompt, version, reply, edited, turn, body, title, original, copied = case
        store, private = sample(root, f"completed-{source}")
        before = rows(store, "messages")
        slot = source - 100
        other = 203 - source
        with client(store, private) as w:
            w.screen()
            if slot == 1:
                w.screen(TAB)
            screen(w, "later 雪".encode()+SHIFT_LEFT+TAB+b"second"+SHIFT_LEFT+TAB)
            original_state = saved(private, store)
            assert original_state[source][-3:] == (9, 6, "later 雪")
            assert original_state[other][-3:] == (6, 5, "second")
            proof = screen(w, OPEN, TITLE)
            assert f"Pane {slot}   Thread {source}   Completed" in text(proof)
            assert f"Create branch {branch} before prompt {prompt}" in text(proof)
            assert escaped(body) in text(proof) and "Nothing is resent" in text(proof)
            assert (source, revision) in rows(store, "context_versions") or revision == 0
            assert (turn, source, prompt, reply) == TURNS[slot][1:5] and version == edited == 0
            arm(w)
            result = screen(w, CONFIRM, DONE)
            assert result[60*(slot-1), 20][1] == "> ▏" and "second" in text(result, 60*(2-slot))
            assert saved(private, store) == original_state
            screen(w, CONFIRM+b"branch text"+SEND)
            w.finish(0, QUIT)
        assert order(store) == ((branch, other) if slot == 1 else (other, branch))
        assert rows(store, "threads")[-1][:6] == (branch, 1, None, title, "Codex", "idle")
        assert rows(store, "conversation_branches")[-1] == (branch, source, source, prompt, version, "branch")
        assert rows(store, "reply_turns") == TURNS
        assert rows(store, "messages")[:len(before)] == before
        old, new = messages(store, source), messages(store, branch)
        assert (len(old), len(new)) == (original, copied)
        assert [m[2:4] for m in new] == [m[2:4] for m in old[:-2]]
        command(store, "compact")
        with client(store, private) as w:
            assert "branch text" in text(screen(w), 60*(slot-1))
            w.finish(0, QUIT)
        with client(store, private, other, source) as w:
            assert "later" in text(screen(w), 60)
            w.finish(0, b"!"+QUIT)
        state = saved(private, store)
        assert state[source][-1] == "later !" and state[branch][-1] == "branch text"
        assert state[other][-3:] == original_state[other][-3:]
    print("terminal rewind: both Rust prefixes, selected drafts, persisted pane swap, compaction and restart")


def finals(root):
    for status, role, error, prompt, title, original, copied in FINAL:
        store, private = d.fixture(root, status)
        # Clear synthetic running flags on unrelated imported threads.
        threads = decode((store / "threads.ktb").read_bytes()).rows
        replace(store, "threads", tuple(t[:5]+("idle", None) for t in threads))
        args = d.args(store, private, 61, child=HERE.parent / "provider/fixture.py")
        args.insert(args.index(store), "--preview")
        with window(d.CLI, *args) as w:
            w.screen()
            w.screen(paste(prompt.encode())+SEND, marker=b"Sending in")
            if status == "stopped":
                wait(w, b"waiting")
                w.screen(b"newer"+d.STOP, marker=b"Stopping")
            wait(w, status.title().encode())
            w.finish(0, QUIT)
        ticket, = rows(store, "send_tickets")
        assert ticket[11] == prompt
        old = messages(store, 61)
        assert len(old) == original and old[0][3] == prompt and old[-1][2:4] == (role, error)
        with client(store, private) as w:
            w.screen()
            w.screen(b"sibling"+TAB)
            w.screen(b" draft")
            before = saved(private, store)
            assert before[61][-1].endswith(" draft")
            page = w.screen(OPEN, marker=TITLE)
            assert status.title() in text(page) and escaped(prompt.rstrip("\n")) in text(page)
            arm(w)
            w.screen(CONFIRM, marker=DONE)
            w.finish(0, QUIT)
        assert saved(private, store) == before and before[62][-1] == "sibling"
        assert before[61][-1] == ("newer draft" if status == "stopped" else " draft")
        assert order(store) == (63, 62) and rows(store, "threads")[-1][3] == title
        assert messages(store, 61) == old and len(messages(store, 63)) == copied
        assert rows(store, "send_tickets") == (ticket,) and not rows(store, "live_turns")
    print("terminal rewind: Rust stopped and failed turns, synthetic watcher, preserved receipt and drafts")


def unchanged(store):
    assert (rows(store, "threads") == THREADS and rows(store, "messages") == MESSAGES
            and order(store) == (101, 102) and rows(store, "reply_turns") == TURNS)


def controls(root):
    store, private = sample(root, "keys")
    for bad in (["--rewind"], ["--edit", private, "--rewind", "--rewind"],
                ["--edit", private, "--rewind", "--send", "Claude", HERE / "follow_child.py"]):
        result = subprocess.run([sys.executable, "-I", "-B", d.CLI / "terminal.py", *bad, store],
                                input=b"", capture_output=True, timeout=6)
        assert result.returncode == 64 and not result.stdout
    for flags in ([], ["--edit", private]):
        with window(d.CLI, *flags, store) as w:
            w.screen()
            for key in (OPEN, ARM, CONFIRM):
                assert "Rewind" not in text(w.screen(key))
            w.finish(0, QUIT)
    assert not list(private.glob("send.*"))
    with client(store, private) as w:
        w.screen()
        w.screen(b"my draft")
        w.screen(OPEN+ARM+CONFIRM)
        w.screen(OPEN, marker=TITLE)
        for key in (b"y\r"+SEND, CONFIRM, ARM+CONFIRM, BEGIN[:3], BEGIN[3:], ARM, CONFIRM, END):
            w.screen(key, marker=TITLE)
        arm(w)
        w.screen(CONFIRM*2, marker=b"^L Create")
        arm(w)
        w.screen(resize=(8, 67), marker=b"Resize")
        w.screen(CONFIRM, marker=b"Resize")
        w.screen(resize=(9, 68), marker=TITLE)
        w.screen(CONFIRM, marker=b"^L Create")
        arm(w)
        w.screen(TAB)
        w.screen(CONFIRM)
        w.screen(OPEN, marker=b"Thread 101")
        w.screen(b"\x1b")
        w.finish(0, QUIT)
    unchanged(store)
    assert saved(private, store)[102][-1] == "my draft"
    value = ("X\x1b[2J\x07\u202e👩🏽‍💻\\quoted " * 5 + "\n") * 7 + "\nfinal  "
    replace(store, "messages", MESSAGES[:4]+((50005, 102, "user", value, None),)+MESSAGES[5:])
    with client(store, private) as w:
        w.screen()
        w.screen(resize=(10, 72))
        first = w.screen(OPEN, marker=b"Read to the end")
        assert w.screen(ARM, marker=TITLE) == first
        w.screen(PAGE_DOWN, marker=TITLE)
        assert w.screen(PAGE_UP, marker=TITLE) == first
        page, shown = first, []
        for _ in range(40):
            for (_, y), (_, line) in page.items():
                if line.startswith(("| ", "+ ")):
                    if line.startswith("| ") and shown:
                        shown.append("\n")
                    shown.append(line[2:])
            if "^L Create branch" in text(page):
                break
            page = w.screen(PAGE_DOWN, marker=TITLE)
        assert "".join(shown) == escaped(value)
        arm(w)
        w.finish(128+signal.SIGTERM, sig=signal.SIGTERM)
    assert order(store) == (101, 102) and saved(private, store)[102][-1] == "my draft"
    print("terminal rewind: closed defaults, split paste, repeated keys, resize, exact escaped paging and SIGTERM")


def stale(root):
    for change in ("layout", "prefix", "status", "identity", "live", "competition", "error"):
        store, private = sample(root, "stale-"+change)
        if change == "error":
            replace(store, "threads", (THREADS[0][:5]+("failed", None), THREADS[1]))
            replace(store, "messages", MESSAGES[:3]+((50004, 101, "error", "failure", None),)+MESSAGES[4:])
        with client(store, private) as w:
            w.screen()
            w.screen(b"parked"+TAB)
            w.screen(OPEN, marker=TITLE)
            arm(w)
            if change == "layout":
                command(store, "save-layout", 102, 101)
            elif change == "prefix":
                command(store, "edit", 50002, 2, data=b"changed")
                command(store, "undo", 50002, 3)
            elif change == "status":
                replace(store, "threads", (THREADS[0][:5]+("failed", None), THREADS[1]))
            elif change == "error":
                # Same work, status, versions and context. The snapshot
                # still needs to reject a changed raw error body.
                replace(store, "messages", MESSAGES[:3]+((50004, 101, "error", "replaced", None),)+MESSAGES[4:])
            elif change == "identity":
                (store / "sync-id").write_bytes(b"x"*16)
            elif change == "live":
                replace(store, "live_turns", ((102, "running-peer", 0, 0),))
            else:
                with window(d.CLI, "--edit", private, "--rewind", store) as peer:
                    peer.screen()
                    peer.screen(TAB)
                    peer.screen(OPEN, marker=TITLE)
                    arm(peer)
                    peer.screen(CONFIRM, marker=DONE)
                    peer.finish(0, QUIT)
            baseline = {p: p.read_bytes() for p in store.glob("*.kt*")}
            w.screen(CONFIRM, marker=REFUSED)
            w.screen(CONFIRM)
            w.finish(0, QUIT)
        assert baseline == {p: p.read_bytes() for p in store.glob("*.kt*")}
        if change != "identity":
            assert saved(private, store)[102][-1] == "parked"
    print("terminal rewind: changed order, edit and undo, status, workspace, peer live turn and competing confirmation")


def invalid(root):
    store, private = sample(root, "invalid")
    with client(store, private, 102, 101) as w:
        w.screen()
        w.screen(OPEN, marker=b"Rewind unavailable")
        w.finish(0, QUIT)
    with client(store, private) as w:
        w.screen()
        refused = b"Rewind unavailable"
        for table, data in (
                ("reply_turns", TURNS[:2]),
                ("reply_turns", TURNS+((4, "single", 101, 50001, 50002, 0, 0),)),
                ("reply_turns", TURNS[:2]+((3, "single", 102, 50005, None, 0, 0),)),
                ("message_citations", ((50005, "quoted"),)),
                ("attachments", ((1, 50006, "source", "file", "text/plain", 1, b"x"),)),
                ("messages", MESSAGES[:-1]+((50006, 102, "assistant", "   ", None),)),
                ("messages", MESSAGES[:-1]+((50006, 102, "error", "wrong status", None),)),
                ("messages", MESSAGES[:4]+((50005, 102, "user", "changed", None),)+MESSAGES[5:])):
            path = store / f"{table}.ktb"
            old = path.read_bytes()
            replace(store, table, data)
            w.screen(OPEN, marker=refused)
            path.write_bytes(old)
        w.screen(b"intact")
        w.finish(0, QUIT)
    # A restored session may have a parked draft at a future branch id.
    path = image(private, store)
    table = decode(path.read_bytes())
    draft = table.rows[1]
    path.write_bytes(encode(Table(table.columns, table.rows+(draft[:6]+(103,)+draft[7:],))))
    before = path.read_bytes()
    with client(store, private) as w:
        w.screen()
        w.screen(OPEN, marker=TITLE)
        arm(w)
        w.screen(CONFIRM, marker=b"Check private drafts")
        w.finish(0, QUIT)
    unchanged(store)
    assert path.read_bytes() == before
    parked = tuple(draft[:6]+(200+i,)+draft[7:] for i in range(67))
    path.write_bytes(encode(Table(table.columns, table.rows+parked)))
    with client(store, private) as w:
        w.screen()
        w.screen(OPEN, marker=b"Check private drafts")
        w.finish(0, QUIT)
    assert len(saved(private, store)) == 68
    path.write_bytes(encode(table))
    with client(store, private) as w:
        w.screen()
        w.screen(OPEN, marker=TITLE)
        arm(w)
        # Simulate a foreign replacement outside the session lock protocol.
        newer = tuple(row[:4]+(row[4]+1,)+row[5:] for row in table.rows)
        path.write_bytes(encode(Table(table.columns, newer)))
        w.finish(2, CONFIRM)
    assert decode(path.read_bytes()).rows == newer
    unchanged(store)
    print("terminal rewind: wrong panes, work, roles, quotes, files, changed prompt, parked, full and stale editors")


def delivery_guard(root):
    from contextlib import closing
    from types import SimpleNamespace
    from transport import wire
    wire.BIN = d.BIN
    for mode in ("desktop", "terminal"):
        store, private = sample(root, mode+"-blocked")
        with client(store, private) as w:
            w.screen()
            w.screen(OPEN, marker=TITLE)
            arm(w)
            spec = SimpleNamespace(args=(private, identity(store), mode), slot=16)
            with closing(wire.Controller(spec, lambda: 42)) as pipe:
                pane = pipe.bind(101)
                status, pane = pipe.event(pane, "edit", key=pane.revision, data=b"other pane")
                assert status == "edited"
                w.screen(CONFIRM, marker=REFUSED)
                w.screen(OPEN, marker=BUSY)
            w.screen(OPEN, marker=TITLE)
            arm(w)
            with closing(wire.Controller(spec, lambda: 42)) as pipe:
                pane = pipe.bind(101)
                if mode == "terminal":
                    result, pane = pipe.event(pane, "shelve", key=pane.revision, arg=pane.version)
                    assert result == "paused" and pane.queue[0].text == "other pane"
                else:
                    route = pipe.request("intern", pane.slot, pane.thread, data=b"b"*64)
                    result, pane = pipe.event(pane, "start", route=route, arg=pane.revision)
                    assert result == "save"
                    for action, goal in (("saved", "held"), ("now", "ready"), ("release", "released")):
                        result, pane = pipe.event(pane, action, key=pane.token, route=route)
                        assert result == goal
            path = private / f"send.{identity(store)}.{mode}.16.ktb"
            original = path.read_bytes()
            w.screen(CONFIRM, marker=REFUSED)
            w.screen(OPEN, marker=BUSY)
            assert path.read_bytes() == original
            path.write_bytes(original[:-1])
            w.screen(OPEN, marker=b"Rewind unavailable")
            w.finish(0, QUIT)
        unchanged(store)
    print("terminal rewind: active controller, paused queue, unresolved ticket and corrupt peer snapshot")


def interrupted(root):
    import fcntl
    import time
    # Pause the disposable host at the actual precommit barrier. The native
    # writer has both locks and a staged scene but no commit byte yet.
    adapter = d.CLI / "rewind_wire.py"
    source = adapter.read_text()
    for change in ("staged", "lost", "tampered"):
        store, private = sample(root, change)
        marker = store / "staged"
        if change == "staged":
            old = r'terminal.stdin.write(b"1\n")'
            new = (f'import signal\n                open({str(marker)!r}, "x").close()\n'
                   '                signal.pause()\n                ' + old)
        elif change == "lost":
            old = r'return b"1\n" if writer.wait'
            new = r'return b"2\n" if writer.wait'
        else:
            old = 'pack("<I", len(proof)) + proof'
            new = old+'[:-1] + b"!"'
        assert source.count(old) == 1
        adapter.write_text(source.replace(old, new))
        try:
            with client(store, private) as w:
                w.screen()
                w.screen(b"saved")
                w.screen(OPEN, marker=TITLE)
                arm(w)
                if change == "staged":
                    os.write(w.master, CONFIRM)
                    for _ in range(200):
                        if marker.exists():
                            break
                        time.sleep(.01)
                    assert marker.exists()
                    for path in (store / "lock", private / f"send.{identity(store)}.desktop.1.lock"):
                        with path.open("rb") as lock:
                            try:
                                fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
                            except BlockingIOError:
                                continue
                            raise AssertionError("Missing transaction lock")
                    w.finish(128+signal.SIGTERM, sig=signal.SIGTERM)
                elif change == "lost":
                    w.screen(CONFIRM, marker=b"Rewind unconfirmed")
                    w.screen(OPEN, marker=b"Rewind unconfirmed")
                    w.finish(0, QUIT)
                else:
                    w.screen(CONFIRM, marker=REFUSED)
                    w.finish(0, QUIT)
        finally:
            adapter.write_text(source)
        with client(store, private) as w:
            w.screen()
            w.finish(0, QUIT)
        if change == "lost":
            assert order(store) == (101, 103) and len(rows(store, "threads")) == 3
            assert rows(store, "messages") == MESSAGES
        else:
            unchanged(store)
        assert saved(private, store)[102][-1] == "saved"
    print("terminal rewind: staged interruption with both locks, lost acknowledgement and altered proof")


def limit(root):
    for extra in (0, 1):
        store, private = sample(root, f"limit-{extra}")
        body = "a"*65535 + "🦀" + "\x1b"*(65533+extra)
        assert len(body.encode()) == 131072+extra
        replace(store, "messages", MESSAGES[:4]+((50005, 102, "user", body, None),)+MESSAGES[5:])
        with client(store, private) as w:
            w.screen()
            if extra:
                w.screen(OPEN, marker=b"Rewind unavailable")
            else:
                w.screen(resize=(256, 512))
                page = w.screen(OPEN, marker=TITLE)
                assert "Read to the end" in text(page)
                pages = []
                for _ in range(6):
                    pages.extend(line[2:] for _, line in page.values() if line.startswith(("| ", "+ ")))
                    if "^L Create" in text(page):
                        break
                    page = w.screen(PAGE_DOWN, marker=TITLE)
                assert "".join(pages) == escaped(body)
                arm(w)
                w.screen(CONFIRM, marker=DONE)
            w.finish(0, QUIT)
        assert order(store) == (101, 102 if extra else 103)
        assert messages(store, 102)[0][3] == body
    print("terminal rewind: 128 KiB prompt, UTF-8 across 64 KiB, escaped controls and one excess byte")


def four(root):
    store, private = sample(root, "four")
    large = 2**62
    other = ((large, *THREADS[1][1:]), (large+1, *THREADS[1][1:]))
    replace(store, "threads", THREADS + other)
    replace(store, "panes", tuple(enumerate((large, 102, large+1, 101))))
    file = (1, 50001, "earlier", "earlier.txt", "text/plain", 8, b"original")
    replace(store, "attachments", (file,))
    with client(store, private) as w:
        w.screen()
        for value in (b"one", b"two", b"three", b"four"):
            screen(w, TAB+value+SHIFT_LEFT)
        before = saved(private, store)
        assert len(before) == 4
        page = w.screen(OPEN, marker=TITLE)
        assert "Pane 4   Thread 101" in text(page) and f"branch {large+2}" in text(page)
        arm(w)
        screen(w, CONFIRM, DONE)
        w.finish(0, QUIT)
    assert order(store) == (large, 102, large+1, large+2) and saved(private, store) == before
    command(store, "compact")
    earlier, copied = decode((store / "attachments.ktb").read_bytes()).rows
    assert earlier == file and copied[1:] == (50007, *file[2:])
    assert messages(store, large+2)[0][-1] == f"fork:{large+2}:50001"
    print("terminal rewind: four selected drafts, 64-bit branch identity and exact earlier attachment after compaction")


if __name__ == "__main__":
    work = Path(sys.argv[1]).absolute()
    root = work / "rewinds"
    root.mkdir()
    d.BIN = work / ".build"
    d.CLI = root / "host/terminal"
    d.CLI.mkdir(parents=True)
    (d.CLI.parent / "desktop").symlink_to(HERE.parent / "desktop")
    (d.CLI / ".build").symlink_to(d.BIN)
    for name in ("terminal.py", "transport.py", "rewind_wire.py"):
        shutil.copyfile(HERE / name, d.CLI / name)
    for case in (completed, finals, four, limit, delivery_guard, interrupted, controls, stale, invalid):
        if len(sys.argv) == 2 or case.__name__ in sys.argv[2:]:
            case(root)
