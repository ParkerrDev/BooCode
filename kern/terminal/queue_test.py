"""Real clocks, disposable PTYs and a synthetic provider that waits for each test."""
from pathlib import Path
import shutil
import signal
import sys
import time

import delivery_test as d
from compare import DOWN, HERE, LEFT, QUIT, TAB, UP, parse
from delivery_test import SEND, command, fixture, paste, rows, wait
from editor_test import ALL, BACK, CLEAR, SHIFT_LEFT, saved
from forms.storage import decode
from pty_test import window

TOGGLE, STOP, EDIT, ESC = b"\x07", b"\x03", b"\x0f", b"\x1b"
EARLIER, LATER = b"\x1b[1;5A", b"\x1b[1;5B"
NEW = "next 👩🏽‍💻"
EDITED = "edited 😀\nend"


def pending(private, slot=1):
    path, = private.glob(f"send.*.terminal.{slot}.ktb")
    table = decode(path.read_bytes())
    return [row for row in table.rows if row[7] == 3]


def prompts(private, slot=1):
    return [row[-1] for row in pending(private, slot)]


def client(store, private, *ids):
    return window(d.CLI, *d.args(store, private, *(ids or (61,)), child=HERE / "follow_child.py"))


def launch(w):
    w.screen()
    w.screen(b"first"+SEND, marker=b"Sending in")
    wait(w, b"Accepted")


def finish(store, number):
    project = store.with_name(store.name + "-project")
    (project / f"finish-{number}").touch()


def flow(root):
    store, private = fixture(root, "flow")
    with client(store, private) as w:
        launch(w)
        w.screen(b"second"+SEND, marker=b"Queued 1/1")
        w.screen(b"third"+SEND, marker=b"Queued 2/2")
        w.screen(NEW.encode()+LEFT+EDIT, marker=b"Save edit")
        w.screen(ALL+b"/github x"+SEND, marker=b"Edit not saved")
        # Dismantling either cluster one scalar at a time would leave
        # part of the queued prompt in front of the replacement.
        w.screen(ALL+paste("é🇬🇷".encode())+BACK+SHIFT_LEFT+paste(EDITED.encode())+SEND, marker=b"Paused 2/2")
        assert saved(private, store)[61][-3:] == (5, 5, NEW)
        assert prompts(private) == ["second", EDITED]
        w.screen(EARLIER, marker=b"Paused 1/2")
        assert prompts(private) == [EDITED, "second"]
        w.screen(LATER+UP+DOWN, marker=b"Paused 2/2")
        w.screen(EDIT+b"ignored", marker=b"Save edit")
        w.screen(ESC, marker=b"Paused 2/2")
        assert prompts(private) == ["second", EDITED]
        w.screen(TOGGLE, marker=b"Queued 2/2")
        finish(store, 1)
        wait(w, b"Sending soon 1/2")
        w.screen(ESC, marker=b"Keep or clear")
        assert saved(private, store)[61][-3:] == (5, 5, NEW)
        w.screen(TOGGLE, marker=b"Sending soon")
        w.screen(b"!", marker=b"next !")
        wait(w, b"Accepted")
        finish(store, 2)
        wait(w, b"Sending soon 1/1")
        w.screen(TOGGLE, marker=b"Paused 1/1")
        assert prompts(private) == [EDITED]
        assert saved(private, store)[61][-1] == "next !👩🏽‍💻"
        w.screen(CLEAR+ESC, marker=b"Draft recovered")
        assert saved(private, store)[61][-1] == EDITED and prompts(private) == []
        w.finish(0, QUIT)
    turns = rows(store, "send_tickets")
    assert [row[11] for row in turns] == ["first", "second"]
    assert turns[1][8] and len(rows(store, "reply_turns")) == 2
    assert not (root / "flow-project/request-3").exists()
    print("terminal queue: edit and cancel, reorder, newer selection, sibling countdown and withdrawal")


def restart(root):
    store, private = fixture(root, "restart-queue")
    with client(store, private) as w:
        launch(w)
        w.screen(b"later"+SEND+b"newer", marker=b"Queued 1/1")
        finish(store, 1)
        wait(w, b"Sending soon")
        w.finish(128+signal.SIGTERM, sig=signal.SIGTERM)
    with client(store, private, 62, 61) as w:
        screen = w.screen(marker=b"Paused 1/1")
        assert "later" in screen[60, 19][1] and "newer" in screen[60, 20][1]
        w.screen(EDIT+b"unsaved", marker=b"Save edit")
        w.finish(128+signal.SIGHUP, sig=signal.SIGHUP)
    assert prompts(private) == ["later"] and saved(private, store)[61][-1] == "newer"
    with client(store, private) as w:
        w.screen(marker=b"Paused 1/1")
        w.screen(TOGGLE, marker=b"Sending in 3s")
        command(store, "harness", "claude", "lean", "default")
        wait(w, b"Blocked by change")
        command(store, "harness", "claude", "default", "lean")
        before, = pending(private)
        other, = parse(command(store, "begin", 61, "Claude", data=b"other").decode()).rows
        command(store, "finish", 61, other[1], "assistant", 8, data=b"reply")
        target, = parse(command(store, "send-target", 61, "Claude").decode()).rows
        assert before[9] == target[1] and before[10] != target[2]
        w.screen(TOGGLE, marker=b"Sending soon")
        wait(w, b"Blocked by change")
        assert prompts(private) == ["later"] and saved(private, store)[61][-1] == "newer"
        w.finish(0, QUIT)
    assert len(rows(store, "send_tickets")) == 1
    print("terminal queue: interrupted countdown and temporary edit, reordered panes, stale route and predecessor")


def stop(root):
    store, private = fixture(root, "full-queue")
    with client(store, private) as w:
        launch(w)
        w.screen(b"/brain cmd"+SEND, marker=b"Draft kept")
        w.screen(CLEAR+b"".join(str(i).encode()+SEND for i in range(8)), marker=b"Queued 8/8")
        w.screen(b"overflow"+SEND, marker=b"Draft kept")
        assert prompts(private) == list(map(str, range(8)))
        assert saved(private, store)[61][-1] == "overflow"
        w.screen(STOP, marker=b"Paused 8/8")
        wait(w, b"Stopped")
        w.finish(0, QUIT)
    assert len(rows(store, "send_tickets")) == 1
    assert len(prompts(private)) == 8 and saved(private, store)[61][-1] == "overflow"
    print("terminal queue: local command, eight slots, overflow, active stop and preserved typing")


def interrupt_follow(root):
    store, private = fixture(root, "lost-follow")
    # Hide callbacks only on the second watcher. Its actual transaction
    # and completion still run through the normal native store.
    module = d.CLI / "transport.py"
    original = module.read_text()
    module.write_text(original + """
class Delayed(wire.Watch):
    starts = 0
    def __init__(self, *args):
        super().__init__(*args)
        Delayed.starts += 1

    def poll(self):
        return "waiting" if Delayed.starts == 2 else super().poll()

wire.Watch = Delayed
""")
    try:
        with client(store, private) as w:
            launch(w)
            w.screen(b"second"+SEND+b"third"+SEND+b"independent", marker=b"Queued 2/2")
            finish(store, 1)
            wait(w, b"Sending soon")
            wait(w, b"Starting")
            w.screen(EDIT, marker=b"Wait for acceptance")
            finish(store, 2)
            for _ in range(35):
                if len(rows(store, "reply_turns")) == 2 and not rows(store, "live_turns"):
                    break
                wait(w, b"Starting")
            else:
                raise AssertionError("Second child failed to complete")
            w.finish(128+signal.SIGTERM, sig=signal.SIGTERM)
    finally:
        module.write_text(original)
    with client(store, private) as w:
        assert "Unconfirmed" in w.screen()[0, 0][1]
        w.screen(TOGGLE+SEND, marker=b"Unconfirmed")
        result = w.screen(d.CHECK, marker=b"Accepted, check history")
        assert "Paused 1/1  third" in result[0, 19][1]
        target, = parse(command(store, "send-target", 61, "Claude").decode()).rows
        assert pending(private)[0][10] == target[2]
        assert len(rows(store, "send_tickets")) == 2
        w.screen(EDIT+ALL+paste(EDITED.encode())+SEND, marker=b"Paused 1/1")
        assert pending(private)[0][9:11] == target[1:3]
        finish(store, 3)
        w.screen(TOGGLE, marker=b"Sending soon")
        wait(w, b"Completed")
        w.finish(0, QUIT)
    assert [r[11] for r in rows(store, "send_tickets")] == ["first", "second", EDITED]
    assert saved(private, store)[61][-1] == "independent" and not prompts(private)
    print("terminal queue: lost follow-up acknowledgement, explicit settlement, next predecessor and resume")


def hidden_and_absent(root):
    store, private = fixture(root, "absent-queue")
    with client(store, private, 62, 61) as w:
        launch(w)
        w.screen(b"delayed"+SEND+b"newer", marker=b"Queued 1/1")
        finish(store, 1)
        wait(w, b"Sending soon")
        w.screen(TAB+b"\x1aother", marker=b"other")
        time.sleep(3.4)
        w.screen(TAB, marker=b"Paused 1/1")
        assert len(rows(store, "send_tickets")) == 1
        watch = d.CLI / ".build/watch"
        spare = watch.with_name("unused-watch")
        watch.rename(spare)
        try:
            w.screen(TOGGLE, marker=b"Sending soon")
            result = wait(w, b"Unsent text saved for review")
            assert "Paused 1/1  delayed" in result[0, 19][1]
            assert "newer" in result[0, 20][1]
        finally:
            spare.rename(watch)
        w.finish(0, QUIT)
    assert [saved(private, store)[i][-1] for i in (61, 62)] == ["newer", "other"]
    assert not pending(private)[0][9]
    with client(store, private) as w:
        w.screen(marker=b"Paused 1/1")
        w.screen(TOGGLE, marker=b"Withdraw and review")
        w.screen(CLEAR+ESC, marker=b"Draft recovered")
        assert saved(private, store)[61][-1] == "delayed"
        w.finish(0, QUIT)
    assert rows(store, "send_tickets")[1][10:] == (0, "", "")
    assert len(rows(store, "reply_turns")) == 1 and not prompts(private)
    print("terminal queue: hidden deadline, sealed absence and newer draft, explicit unbound review")


if __name__ == "__main__":
    root = Path(sys.argv[1]).absolute()
    d.BIN = root / ".build"
    d.CLI = root / "follow/terminal"
    d.CLI.mkdir(parents=True)
    (d.CLI.parent / "desktop").symlink_to(HERE.parent / "desktop")
    shutil.copytree(d.BIN, d.CLI / ".build")
    for name in ("terminal.py", "transport.py"):
        shutil.copyfile(HERE / name, d.CLI / name)
    failures = []
    for case in (flow, restart, stop, interrupt_follow, hidden_and_absent):
        try:
            case(root)
        except Exception as failure:
            failure.add_note(case.__name__)
            failures.append(failure)
    if failures:
        raise ExceptionGroup("terminal queue failures", failures)
