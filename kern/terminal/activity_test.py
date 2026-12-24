"""Ordered tool previews in the disposable terminal, using no provider accounts."""
from pathlib import Path
from shutil import copyfile
from struct import pack
import os
import sys

import delivery_test as d
from compare import B, HERE, ORACLE, QUIT, TAB
from delivery_test import fixture, rows, wait
from preview_test import absent, adapter, client, launch, step, text
from pty_test import window
from queue_test import STOP

EXPECTED = (ORACLE / "activity.out").read_text().splitlines()


def live(root):
    store, private = fixture(root, "activity-order")
    with client(store, private, 61, 62) as w:
        launch(w, "activity")
        step(store, "activity")
        first = wait(w, EXPECTED[1].encode())
        prefix = "\n".join(["before π", *EXPECTED[:2]])
        assert prefix in text(first, 60) and "Tool " not in text(first), first
        blocked = w.screen(B + b"t", marker=b"Wait for delivery")
        assert prefix in text(blocked, 60) and "Saved tools" not in text(blocked)
        w.screen(TAB + b"keep", marker=b"keep")
        step(store, "activity", "grow")
        last = wait(w, "after π".encode())
        expected = "\n".join([prefix, "between", *EXPECTED[2:4], "after π"])
        assert expected in text(last, 60) and "Tool " not in text(last), last
        assert "keep" in text(last) and "private" not in text(last, 60) and ".rs" not in text(last, 60)
        step(store, "activity", "end")
        final = wait(w, b"saved activity")
        assert "Tool " not in text(final, 60) and "keep" in text(final)
        panel = text(w.screen(TAB + B + b"t", marker=b"Saved tools"))
        assert "Thread 62" in panel and "Showing 2 of 2" in panel and "Issues 1" in panel, panel
        assert "#1  Completed" in panel and "Read   x.rs" in panel and "#2  Failed" in panel
        assert "private output" not in panel and "before π" not in panel
        w.finish(0, QUIT)
    assert rows(store, "messages")[-1][1:4] == (62, "assistant", "saved activity")
    tools = rows(store, "tool_details")
    assert [(row[1], row[3]) for row in tools] == [("x.rs", 1), ("", 2)], tools
    assert all(0 <= row[2] <= 4294967295 for row in tools)
    d.command(store, "compact")
    with window(d.CLI, store, "62") as w:
        w.screen()
        assert text(w.screen(B + b"t", marker=b"Saved tools")) == panel
        w.finish(0, QUIT)
    absent(private, *EXPECTED, "before π", "between", "after π", "private output")
    print("terminal activity: ordered Rust labels, duplicate result, sibling draft, final text and timers")


def only(root):
    store, private = fixture(root, "activity-stop")
    with client(store, private) as w:
        launch(w, "tool-only")
        step(store, "tool-only")
        first = wait(w, EXPECTED[1].encode())
        assert "\n".join(EXPECTED[:2]) in text(first)
        result = w.screen(STOP, marker=b"Stop")
        assert "Tool " not in text(result)
        if "Stopped" not in text(result):
            wait(w, b"Stopped")
        w.finish(0, QUIT)
    assert len(rows(store, "tool_details")) == 2
    with window(d.CLI, store, "61") as w:
        w.screen()
        panel = text(w.screen(B + b"t", marker=b"Saved tools"))
        assert panel.count("Interrupted") == 2 and "Issues 2" in panel, panel
        w.finish(0, QUIT)
    absent(private, *EXPECTED)
    print("terminal activity: tool-only prefix, stop and saved interrupted work")


def tool(number, state, name, ms=-1):
    return pack("<IIIIqII", 65536, 24+len(name), number, state, ms, len(name), 0) + name


def native(root, name, damage):
    # Inject only into the copied PTY adapter. The real accepted turn
    # and final reply still come from the ordinary bound offline watcher.
    store, private = fixture(root, "activity-" + name)
    events = tool(1, 4, b"Edit") + tool(2, 5, b"Check")
    with adapter(f"""
original = Transport.live
def injected(self, pane, result):
    data = original(self, pane, result)
    if len(data) > 100:
        (self.store / "injected").touch()
        return data[:100] + {events + damage!r}
    return data
Transport.live = injected
"""):
        with client(store, private) as w:
            launch(w, "right")
            step(store, "right")
            if damage:
                for _ in range(25):
                    result = wait(w, b"Accepted")
                    assert "Tool " not in text(result)
                    if (store / "injected").exists():
                        break
                assert (store / "injected").exists()
                assert "Tool " not in text(wait(w, b"Accepted"))
            else:
                result = wait(w, EXPECTED[-1].encode())
                assert "\n".join(EXPECTED[4:]) in text(result)
            step(store, "right", "grow")
            step(store, "right", "end")
            assert "Tool " not in text(wait(w, b"saved right"))
            w.finish(0, QUIT)
    assert len(rows(store, "send_tickets")) == 1 and not rows(store, "tool_details")
    print("terminal activity: independently bound", name)


def ordered_reads(decoder):
    # Split a scalar, the binding, both headers and both labels at every
    # possible byte. A read with no new bytes must not replay the batch.
    sys.path.insert(0, str(HERE.parent / "desktop"))
    from delivery_preview import Preview, MAX_ACTIVITY
    sys.path.pop(0)
    turn = "a" * 32
    start = b"P3P2" + turn.encode()
    body = (pack("<II", 0, 2) + "π".encode() + tool(1, 1, "猫".encode()) +
            pack("<II", 2, 1) + b"z" + tool(1, 2, b"Read", 0))
    stream = start + body
    for split in range(1, len(stream)):
        reader = Preview(True, decoder=decoder)
        reader.ordered = True
        writer = reader.open()
        collected = bytearray()
        try:
            for chunk in (stream[:split], stream[split:]):
                assert os.write(writer, chunk) == len(chunk)
                assert reader.read(turn) is None
                if reader.events:
                    assert int.from_bytes(reader.events[:4], "little") == len(collected)
                    collected.extend(reader.events[4:])
                assert reader.read(turn) is None and not reader.events
            assert collected == body and not reader.activity and not reader.text
        finally:
            os.close(writer)
            reader.close()
    reader = Preview(True, decoder=decoder)
    reader.ordered = True
    writer = reader.open()
    try:
        # Exactly 512 KiB of admitted tool frames, followed by a dropped
        # tool and more text. The cursor counts only forwarded bytes.
        os.write(writer, start)
        for i in range(2048):
            row = tool(i+1, 1, b"x"*224)
            assert os.write(writer, row) == len(row)
            reader.read(turn)
            assert reader.events == pack("<I", 256*i) + row
        tail = pack("<II", 0, 1) + b"a"
        os.write(writer, tool(2049, 1, b"skip") + tail)
        reader.read(turn)
        assert reader.events == pack("<I", MAX_ACTIVITY) + tail
        os.write(writer, tail)
        reader.read(turn)
        assert reader.reader is None and not reader.events
    finally:
        os.close(writer)
        reader.close()
    print(f"terminal activity: {len(stream)-1} stream splits, empty reads, 512 KiB and stale offset")


def main(root):
    ordered_reads(root / ".build/preview-wire")
    d.BIN = root / ".build"
    d.CLI = root / "activity-cli/terminal"
    d.CLI.mkdir(parents=True)
    (d.CLI.parent / "desktop").symlink_to(HERE.parent / "desktop")
    (d.CLI / ".build").symlink_to(d.BIN)
    for name in ("terminal.py", "transport.py"):
        copyfile(HERE / name, d.CLI / name)
    live(root)
    only(root)
    native(root, "states", b"")
    native(root, "duplicate", tool(1, 2, b"Edit", 3))
    native(root, "controls", tool(3, 1, b"\x1b[2J"))
    native(root, "gap", pack("<II", 1, 1) + b"x")


if __name__ == "__main__":
    main(Path(sys.argv[1]).absolute())
