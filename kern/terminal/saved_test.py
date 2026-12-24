"""Check the read-only tool panel against the native and Rust store cases."""
from importlib.util import module_from_spec, spec_from_file_location
from pathlib import Path
import sys
from shutil import copyfile
from statistics import median
from time import perf_counter_ns

import delivery_test as d
from compare import B, DOWN, END, HERE, HOME, LEFT, PAGE_DOWN, QUIT, RIGHT, TAB, client, synthetic
from editor_test import BEGIN as PASTE, END as PASTE_END, SHIFT_LEFT, editor, saved, terminal
from pty_test import window
from preview_test import text

spec = spec_from_file_location("saved_reference", HERE.parent / "store/activity_test.py")
ref = module_from_spec(spec)
spec.loader.exec_module(ref)
TOOLS = B + b"t"


def prepared(root, name="saved-tools"):
    store = synthetic(root, name)
    (store / "log.ktl").write_bytes(ref.MAGIC)
    case = ref.sample(70, ms=2718, issues=5)
    case[-1].append((100, 1, "local:" + "1"*32 + ":3", "tool_call", "declined",
                     "Old\x1b\u202e猫", ("bill.rs", None, 3)))
    ref.setup(store, case)
    ref.replace(store, "messages", [(1, 1, "user", "older", None), (2, 1, "error", "prior", None),
                                    (11, 1, "user", "question", None), (12, 1, "assistant", "answer", None),
                                    (21, 2, "user", "more", None), (22, 2, "error", "cancelled", None)])
    # Deliberately use a higher record id for the older message.
    ref.replace(store, "reply_turns", [(8, ref.TURN, 1, 11, 12, 2718, 70), (9, "1"*32, 1, 1, 2, 50, 1)])
    return store


def reader(store):
    baseline = (store / "log.ktl").read_bytes()
    raw = d.command(store, *ref.ARGS)
    calls = ref.unpack(raw, ref.ARGS[1:])[-1]
    with client(d.BIN / "terminal", store, 1, 2) as send:
        send()
        assert "No saved tool calls" in text(send(TOOLS))
        send(b"\x1b")
        panel = send(None)
        assert "Saved tools" not in text(panel)
        panel = send(TAB+TOOLS, h=80)
        rows = text(panel).splitlines()
        assert "Thread 1" in rows[0] and "Reply 12" in rows[0] and "2 of 2" in rows[0]
        assert "Showing 64 of 70   Issues 5   Turn 2718 ms" in rows[1], rows[:2]
        assert rows[2] == "You   question"
        for row, (ordinal, state, duration, name, detail) in zip(rows[3:-1], calls, strict=True):
            expected = (f"#{ordinal}  " if ordinal else "") + state
            expected += f"  {duration} ms" if duration is not None else ""
            expected += "   " + name + ("   " + detail if detail else "")
            assert row == expected, (row, expected)
        assert "unrelated" not in text(panel)
        assert "item-70.rs" in text(send(END))
        assert "item-7.rs" in text(send(HOME))
        assert "item-7.rs" not in text(send(PAGE_DOWN))
        old = text(send(LEFT))
        assert "Reply 2" in old and "Old  猫" in old and "bill.rs" in old and "item-" not in old, old
        assert "Resize" in text(send(w=12, h=4))
        assert "bill.rs" in text(send(END, w=24, h=6))
        assert "Reply 12" in text(send(RIGHT))
        # The open snapshot cannot silently retarget on a later repaint.
        ref.replace(store, "reply_turns", [(8, ref.TURN, 1, 11, 12, 2718, 70),
                                           (9, "1"*32, 1, 11, 12, 50, 1)])
        assert "item-7.rs" in text(send(HOME))
        assert "No saved tool calls" in text(send(b"\x12"))
    assert (store / "log.ktl").read_bytes() == baseline
    print("terminal saved tools: 64 native rows, timing, hostile labels, narrow wrap, duplicate and stale links")


def sessions(root):
    store = prepared(root, "saved-editor")
    private = root / "saved-private"
    terminal.TASK = d.BIN / "terminal"
    original = (store / "log.ktl").read_bytes()
    with editor(private, store, 1) as send:
        send()
        send("draft 猫".encode() + SHIFT_LEFT, selected=("猫",))
        prior = saved(private, store)
        panel = send(TOOLS)
        assert "Reply 12" in text(panel)
        assert panel == send(PASTE + b"\x11\x12\x03drop" + PASTE_END + b"discard\x13")
        assert "Reply 2" in text(send(LEFT))
        send(b"\x1b")
        send(None, selected=("猫",))
        assert prior == saved(private, store)
    app = root / "saved-cli"
    app.mkdir()
    copyfile(HERE / "terminal.py", app / "terminal.py")
    (app / ".build").symlink_to(d.BIN)
    with window(app, store, "1") as w:
        w.screen()
        w.screen(b"\x0b", marker=b"Saved tools")
        opened = w.screen(DOWN*3 + b"\r", marker=b"Reply 12")
        assert "item-7.rs" in text(opened)
        assert "Old  猫" in text(w.screen(LEFT, marker=b"Reply 2"))
        w.finish(0, QUIT)
    with editor(private, store, 1) as send:
        send(selected=("猫",))
        assert "Reply 12" in text(send(TOOLS))
        assert prior == saved(private, store)
    assert (store / "log.ktl").read_bytes() == original
    print("terminal saved tools: paste isolation, menu, selection, viewer, private restart and unchanged log")


def maximum(root):
    store = synthetic(root, "saved-capacity")
    (store / "log.ktl").write_bytes(ref.MAGIC)
    case = ref.sample(64, ref.MAX, 1)
    for i, event in enumerate(case[-1][:64]):
        case[-1][i] = (*event[:5], "🌍"*256, ("🐈"*256, ref.MAX, i+1))
    ref.setup(store, case)
    with client(d.BIN / "terminal", store, 1) as send:
        send()
        first = text(send(TOOLS, w=24, h=6))
        assert "64/64" in first and "#1 " in first
        assert "🐈" in text(send(END, w=24, h=6))
        assert "🌍" in text(send(HOME, w=120))
    print("terminal saved tools: all 132608 label and header bytes with maximum measurements")


def measure(root):
    store = prepared(root, "saved-measure")
    times = []
    with client(d.BIN / "terminal", store, 1) as send:
        send()
        for _ in range(51):
            start = perf_counter_ns()
            panel = send(TOOLS)
            times.append(perf_counter_ns() - start)
            assert "item-7.rs" in text(panel)
            send(b"\x1b")
            send(None)
    print(f"terminal saved tools: 50 warm opens at 120x22, {median(times[1:])/1e6:.3f} ms median")


if __name__ == "__main__":
    root = Path(sys.argv[1]).absolute()
    d.BIN = root / ".build"
    reader(prepared(root))
    sessions(root)
    maximum(root)
    measure(root)
