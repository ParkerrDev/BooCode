"""Offscreen live replies. Exercise real acceptance and offline native renderer packets."""
from contextlib import closing, ExitStack
from dataclasses import replace
from pathlib import Path
import json
import struct
import subprocess
import sys
from tempfile import TemporaryDirectory
from types import SimpleNamespace
import time

from harness_test import draw
from host import Display, HERE, connect
from outbox import refreshed
from outbox_test import screen, workspace
from delivery_test import preview_child, rows
from panes_test import click, image, point, store
from preview import Preview
from forms.table import parse

FROZEN = parse((HERE / "reference/preview/live.kn").read_text().split("{", 1)[1].rsplit("}", 1)[0]).rows
TURN = "0123456789abcdef" * 2
OTHER = "fedcba9876543210" * 2
SECRET = "Only live 🦀 雪"


def find(w, key):
    return next(n for n in w.tree if n.key == key)


def body(w, thread=61):
    inside = set()
    runs = []
    for i, node in enumerate(w.tree):
        if node.key == f"live-reply-{thread}" or node.parent in inside:
            inside.add(i)
            assert node.role in (0, 2, 7), node
            if node.role == 2:
                runs.append(node.text)
    return "".join(runs)


def poll(view, goal):
    for _ in range(600):
        update = view.advance(125, "poll")
        if update.outcome == goal:
            return update
        assert update.outcome in ("starting", "accepted"), update
        time.sleep(.005)
    raise AssertionError("fixture timed out")


def accepted(root):
    scene = workspace(root, "accept")
    with screen(scene) as view:
        view.type('stopmeta "π"\n')
        held = view.press("submit")
        assert Preview.accept(view.outbox, view.editor(1), held) is None
        starting = view.press("now")
        assert Preview.accept(view.outbox, view.editor(1), starting) is None
        update = poll(view, "accepted")
        editor = view.editor(1)
        assert Preview.accept(view.outbox, view.editor(2), update) is None
        assert Preview.accept(view.outbox, replace(editor, pane=2), update) is None
        assert Preview.accept(view.outbox, editor, replace(update, turn=OTHER)) is None
        # Present the exact object as current to reach the store check.
        for turn in (OTHER, "G"*32, "\ud800"*32):
            mismatch = replace(update, turn=turn)
            bound = SimpleNamespace(bound={editor.thread: mismatch}, delivery=view.outbox.delivery)
            assert Preview.accept(bound, editor, mismatch) is None
        fresh = poll(view, "accepted")
        assert Preview.accept(view.outbox, editor, update) is None
        preview = Preview.accept(view.outbox, editor, fresh)
        assert preview and preview.turn == fresh.turn
        store(scene, "save-layout", 62, 61)
        assert Preview.accept(view.outbox, editor, fresh) is None
        store(scene, "save-layout", 61, 62)
        assert not replace(preview).bind(view.window)
        view.type("active draft", 2)
        old = view.window
        with closing(refreshed(scene, old.handover(), old.editors())) as page:
            w = page.window
            view.window = w
            assert not replace(preview).bind(w)
            view.schedule.bind_renderer(w)
            assert preview.bind(w)
            assert not preview.bind(w) and not replace(preview).bind(w)
            before = image(scene)
            assert preview.append(w, 0, SECRET.encode())
            assert body(w) == SECRET and w.active == 2
            assert w.record()[1] == b"active draft" and w.editors() == old.editors()
            assert SECRET.encode() not in w.handover() and SECRET.encode() not in w.editors()
            assert click(w, "pane-1/delivery-3") == ("delivery", (3, 1))
            assert image(scene) == before
            view.type("later", 1)
            view.press("submit")
            view.press("pause")
            assert body(w) == SECRET and click(w, "pane-1/delivery-5") == ("delivery", (5, 1))
            stopped = view.press("stop")
            assert not body(w) and not preview.append(w, len(SECRET.encode()), b"late")
            assert not preview.clear(w) and Preview.accept(view.outbox, editor, stopped) is None
            poll(view, "stopped")
            with closing(refreshed(scene, w.handover(), w.editors())) as final:
                assert not body(final.window) and final.window.editors() == w.editors()
                assert not preview.append(final.window, 0, b"late")
                assert not replace(preview).bind(final.window)
                assert any(n.key.startswith("message-") and n.role == 0 for n in final.window.tree)
            assert all(SECRET.encode() not in data for data in image(scene).values())
    print("preview: accepted native turn, current worker, queue, stop, drafts, terminal refresh")


def wait_for_prefix(view, expected):
    for _ in range(200):
        assert view.advance(125, "poll").outcome == "accepted"
        text = body(view.window)
        if text == expected:
            return
        assert expected.startswith(text), text
        time.sleep(.01)
    raise AssertionError("missing incremental reply")


def refresh(view, stack):
    w = view.window
    replacement = stack.enter_context(closing(refreshed(view.scene, w.handover(), w.editors(), view.schedule.expanded(w))))
    view.window = replacement.window
    assert not view.outbox.attach(view.window.editors())
    view.schedule.bind_renderer(view.window)
    view.schedule.refresh = False


def watched(root):
    child = preview_child(root)
    for case, outcome in (("ready", "completed"), ("cancel", "stopped"), ("failure", "failed")):
        scene = workspace(root, "bound-" + case)
        with screen(scene, client=child, preview=True) as view, ExitStack() as stack:
            view.type(case)
            view.press("submit")
            view.press("now")
            poll(view, "accepted")
            assert view.schedule.refresh and not body(view.window)
            view.type("newer typing")
            view.type("keep my draft", 2)
            saved = view.window.editors()
            refresh(view, stack)
            prefix = "π🦀\n" + case
            wait_for_prefix(view, prefix)
            assert view.window.active == 2 and not body(view.window, 62)
            assert prefix.encode() not in view.window.handover()
            assert all(prefix.encode() not in data for data in image(scene).values())
            assert not view.schedule.needs_binding(61)
            refresh(view, stack)
            wait_for_prefix(view, prefix)
            (root / "project" / case).touch()
            wait_for_prefix(view, prefix + "!")
            if outcome == "stopped":
                view.press("stop")
                assert not body(view.window) and not view.schedule.replies
            else:
                (root / "project" / (case + "-end")).touch()
            poll(view, outcome)
            assert view.schedule.refresh and not view.schedule.replies and not body(view.window)
            refresh(view, stack)
            assert view.window.editors() == saved, (case, saved, view.window.editors())
            assert not body(view.window)
            assert all("π🦀" not in node.text for node in view.window.tree)
            if outcome == "completed":
                assert rows(scene, "messages")[-1][3] == "saved answer"
    print("preview: bound watcher to active renderer, replay on reload, stop, failure and final replacement")


def desktop_long(root):
    scene = workspace(root, "desktop-long")
    with screen(scene, client=preview_child(root), preview=True, activity=True) as view, ExitStack() as stack:
        view.type("desktop-long")
        view.press("submit")
        view.press("now")
        poll(view, "accepted")
        refresh(view, stack)
        expected = ""
        for step in range(18):
            (root / "project" / f"desktop-long{step}").touch()
            expected += "π"*2000
            wait_for_prefix(view, expected)
        refresh(view, stack)
        wait_for_prefix(view, expected)
        (root / "project" / "desktop-long-end").touch()
        poll(view, "completed")
        assert not body(view.window)
        assert rows(scene, "messages")[-1][3] == "saved answer"
    print("preview: provider through desktop, 72000 UTF-8 bytes, rebind and final replacement")


def present(w, key):
    return any(node.key == key for node in w.tree)


def labels(w, key):
    return [n.text for n in w.tree if n.parent >= 0 and w.tree[n.parent].key == key and n.text]


def toggle(w, key):
    assert click(w, key) == ("redraw", ())
    w.send(16, 0, *map(int, w.tree[0].rect[2:]))


def wait_tools(view, expected, *, completed=False):
    for _ in range(250):
        update = view.advance(125, "poll")
        assert update.outcome == "accepted", update
        assert "x.rs" not in repr(update) and b"/private/" not in update.batch
        if expected in labels(view.window, "live-tools-61") and (
                not completed or "Completed" in labels(view.window, "live-call-61-0")):
            return
        time.sleep(.005)
    raise AssertionError((expected, labels(view.window, "live-tools-61")))


def awaiting_review(root):
    from grok_review import decide, Decision, DecisionResult

    scene = workspace(root, "review-tools", provider="Grok", folder="activity")
    client = HERE.parent / "provider/review_fixture.py"
    with screen(scene, client=client, provider="Grok", review_ms=5000,
                preview=True, activity=True) as view, ExitStack() as stack:
        view.type("review")
        view.press("submit")
        view.press("now")
        poll(view, "accepted")
        refresh(view, stack)
        wait_tools(view, "1 tool call")
        for _ in range(300):
            update = view.advance(125, "poll")
            if update.review:
                break
            time.sleep(.005)
        assert "Waiting for approval" in labels(view.window, "working-61")
        assert not present(view.window, "working-62")
        assert labels(view.window, "live-call-61-0") == ["Lookup", "Running"]
        assert decide(view.outbox, update.review, Decision.DENY) == DecisionResult.SENT
        poll(view, "completed")
        assert not present(view.window, "working-61")
        assert rows(scene, "messages")[-1][3] == "denied"
        assert all(update.review.ticket not in n.text for n in view.window.tree)
    print("activity: Grok approval heading bound to the running pane and cleared after denial")


def activity(root):
    child = preview_child(root)
    for outcome in ("completed", "failed", "stopped"):
        case = "activity-" + outcome
        scene = workspace(root, case)
        with screen(scene, client=child, preview=True, activity=True) as view, ExitStack() as stack:
            view.type(case)
            view.press("submit")
            view.press("now")
            accepted = poll(view, "accepted")
            view.type("future draft")
            view.type("keep", 2)
            saved = view.window.editors()
            refresh(view, stack)
            wait_tools(view, "2 tool calls")
            w = view.window
            assert any(label.startswith("Working for ") for label in labels(w, "working-61"))
            assert not present(w, "live-tools-62") and not present(w, "live-calls-61")
            assert labels(w, "live-call-61-1") == ["Edit  y.rs", "Running"]
            toggle(w, "live-tools-61")
            assert labels(w, "live-call-61-0") == ["Read  x.rs", "Running"]
            assert b"x.rs" not in w.handover() and not rows(scene, "tool_details")
            refresh(view, stack)
            wait_tools(view, "2 tool calls")
            w = view.window
            assert present(w, "live-calls-61")
            if outcome == "stopped":
                view.press("stop")
            else:
                (root / "project" / case).touch()
                wait_tools(view, "2 tool calls · 1 issue", completed=True)
                assert labels(w, "live-call-61-1")[-1] == "Failed"
                assert labels(w, "live-call-61-0")[-1] == "Completed"
                # The tool results and the following text are independent writes.
                prefix = body(w)
                assert prefix.endswith(case), prefix
                (root / "project" / (case + "-text")).touch()
                wait_for_prefix(view, prefix + "!")
                (root / "project" / (case + "-end")).touch()
            poll(view, outcome)
            assert not present(w, "live-tools-61")
            target = rows(scene, "messages")[-1][0]
            assert view.schedule.expanded(w) == ((1, 61, accepted.turn),)
            refresh(view, stack)
            w = view.window
            assert w.editors() == saved and present(w, f"calls-{target}")
            assert not w.saved_calls(2, accepted.turn) and not w.saved_calls(1, OTHER)
            assert not body(w) and not any("private" in n.text for n in w.tree)
            details = rows(scene, "tool_details")
            assert len(details) == 2 and all(r[2] > 0 for r in details), details
            if outcome == "stopped":
                assert labels(w, f"call-{target}-0")[-1] == "Interrupted"
            else:
                assert labels(w, f"call-{target}-1")[-1] == "Failed"
            toggle(w, f"tools-{target}")
            refresh(view, stack)
            assert not present(view.window, f"calls-{target}")
    print("activity: running, reversed and repeated results, expanded handoff, refresh, stop and failure")


def tool(seq, state=1, ms=-1, name=b"Read", detail=b"file.rs"):
    row = struct.pack("<IIqII", seq, state, ms, len(name), len(detail)) + name + detail
    return struct.pack("<II", 65536, len(row)) + row


def activity_packets(scene):
    with closing(Display(scene, page=snapshot())) as page:
        w = page.window
        left, right = bind(w), bind(w, 2, 62, OTHER)
        before = w.editors()
        key = struct.pack("<qq32s", 61, 42, TURN.encode())
        start = tool(1)
        assert right.activity(w, 0, tool(1, 3, name=b"Edit"))
        assert labels(w, "live-tools-62") == ["›", "1 tool call · 1 issue"]
        for bad in (tool(0), tool(2), tool(1, 0), tool(1, 6), tool(1, 2, 0), tool(1, 1, 0),
                    tool(1, name=b"\xff"), tool(1, name=b"\x1b"), tool(1, detail="x\u202e".encode()),
                    tool(1, detail=b"y"*257), start + start, start + tool(1, 2),
                    start + tool(1, 2, 2**32), start + tool(1, 2, 4)*2,
                    start + tool(2)[:-1], start[1:], start.replace(b"file.rs", b"fi\tle.rs")):
            bad_packet(w, 84, 1, key + bad)
        for index in (0, 8, 16):
            bad_packet(w, 84, 1, key[:index]+b"!"+key[index+1:]+start)
        bad_packet(w, 86, 1, key, x=4294968)
        bad_packet(w, 86, 1, key, y=2)
        bad_packet(w, 86, 1, key + b"x")
        bad_packet(w, 86, 2, key)
        bad_packet(w, 84, 2, key + start)
        bad_packet(w, 84, 1, key + start, x=1)
        bad_packet(w, 84, 1, key + start, y=2)
        assert not present(w, "live-tools-61")
        first = b"".join(tool(i, name=f"Read{i}".encode()) for i in range(1, 71))
        assert left.activity(w, 0, first)
        assert not left.activity(w, 0, first)
        assert labels(w, "live-call-61-69")[-1] == "Running"
        toggle(w, "live-tools-61")
        assert labels(w, "live-call-61-63")[0] == "Read70  file.rs"
        late = tool(1, 3, 23) + tool(69, 2, 0, b"Read69")
        assert left.activity(w, len(first), late)
        assert labels(w, "live-tools-61") == ["⌄", "70 tool calls · 1 issue"]
        assert labels(w, "live-call-61-62") == ["Read69  file.rs", "<1 ms", "Completed"]
        for _ in range(15):
            toggle(w, "live-older-tools-61")
        assert labels(w, "live-call-61-0")[0] == "Read7  file.rs"
        toggle(w, "live-newer-tools-61")
        assert labels(w, "live-call-61-4")[0] == "Read11  file.rs"
        for width in (480, 1420):
            w.send(16, 0, width, 740)
            draw(scene, w)
        assert w.editors() == before and left.clear(w)
        assert not left.activity(w, len(first)+len(late), tool(70, 2, 1))
        assert not present(w, "live-tools-61") and present(w, "live-tools-62")
    print("activity: packet validation, atomic batches, late results, 64-call paging and narrow paint")


def renderer_poll(scene):
    identity = struct.pack("<qq32s", 61, 42, TURN.encode())
    first = tool(1)
    replay = first+b"prefix"+struct.pack("<III", 0, 0, len(first))
    delta = b"!"+struct.pack("<III", len(first), 6, 0)
    with closing(Display(scene, page=snapshot())) as page:
        w = page.window
        w.send(44, 1, 5)
        before = w.editors()
        for clock, flags, data in ((1, 0, replay), (1, 8, replay), (0, 6, replay),
                                   (4294969, 4, replay), (1, 4, delta), (1, 4, bytes(12)),
                                   (1, 4, replay.replace(b"prefix", b"\xff"))):
            bad_packet(w, 107, 1, identity+data, clock, flags)
        grant = Preview(1, 61, 42, TURN)
        update = SimpleNamespace(seconds=7, review=True, batch=replay)
        assert grant.poll(w, update, True, True)
        assert body(w) == "prefix" and present(w, "live-calls-61")
        assert "Waiting for approval" in labels(w, "working-61")
        first_frame = w.tree
        update.batch = b""
        for _ in range(8):
            assert grant.poll(w, update, False, True) and w.tree is first_frame
        bad_packet(w, 107, 1, identity, 8, 4)
        bad_packet(w, 107, 1, identity[:16]+OTHER.encode(), 8, 2)
        bad_packet(w, 107, 1, identity+delta, 7, 0)
        bad_packet(w, 107, 1, identity+replay, 100, 0)
        update.review = None
        update.batch = delta
        assert grant.poll(w, update, False, False)
        assert body(w) == "prefix!" and "Waiting for approval" not in labels(w, "working-61")
        assert w.editors() == before and grant.clear(w)
        bad_packet(w, 107, 1, identity, 8, 0)
        bad_packet(w, 107, 1, identity+replay, 8, 4)

    # Compare every published tree with the separate bind, status and batch events.
    with closing(Display(scene, page=snapshot())) as old, closing(Display(scene, page=snapshot())) as new:
        a, b = old.window, new.window
        for w in (a, b):
            w.send(44, 1, 5)
        left, right = (Preview(1, 61, 42, TURN) for _ in range(2))
        frames = [0, 0]
        def count(index, receive):
            def counted():
                frames[index] += 1
                receive()
            return counted
        a.receive, b.receive = count(0, a.receive), count(1, b.receive)
        assert left.bind(a)
        for i, (seconds, waiting, batch) in enumerate(((7, True, replay), (8, False, delta),
                                                        (9, True, b""), (9, False, b""))):
            assert left.status(a, seconds, waiting)
            if batch:
                assert left.batch(a, batch, True)
            update = SimpleNamespace(seconds=seconds, review=True if waiting else None, batch=batch)
            assert right.poll(b, update, i == 0, True)
            assert a.tree == b.tree and a.commands == b.commands and a.layout == b.layout
        assert frames == [7, 4]
    print("preview: four identical poll results in four frames, eight unchanged polls skipped")


def renderer_batch(scene):
    def batch(tools, text, prior=0, pos=0):
        return tools+text+struct.pack("<III", prior, pos, len(tools))

    with closing(Display(scene, page=snapshot())) as page:
        w = page.window
        handle = bind(w)
        identity = struct.pack("<qq32s", 61, 42, TURN.encode())
        first = tool(1)
        valid = batch(first, b"saved")
        for bad in (b"", bytes(12), batch(first, b"\xff"), batch(first, b"\0"),
                    batch(tool(2), b"bad"), batch(first, b"x", 1), batch(first, b"x", pos=2),
                    valid[:-4]+bytes([255])*4, batch(b"", b"x"*2097153)):
            bad_packet(w, 106, 1, identity+bad)
        for index in (0, 8, 16):
            bad_packet(w, 106, 1, identity[:index]+b"!"+identity[index+1:]+valid)
        bad_packet(w, 106, 1, identity+valid, x=1)
        bad_packet(w, 106, 1, identity+valid, y=2)
        assert handle.batch(w, valid, True)
        assert body(w) == "saved" and present(w, "live-calls-61")
        bad_packet(w, 106, 1, identity+valid)
        last = tool(1, 2, 42)
        bad_packet(w, 106, 1, identity+batch(last+last, b"changed", len(first), 5))
        assert handle.batch(w, batch(last, b"!", len(first), 5), False)
        assert body(w) == "saved!" and labels(w, "live-call-61-0")[-1] == "Completed"
        assert handle.clear(w)
        bad_packet(w, 106, 1, identity+valid)

    with closing(Display(scene, page=snapshot())) as page:
        w = page.window
        w.send(44, 1, 5)
        handle = Preview(1, 61, 42, TURN)
        history = b"".join(tool(i, state, ms, b"x"*16, b"y"*16) for i in range(1, 4097)
                           for state, ms in ((1, -1), (2, 42)))
        text = b"a "*1048574+"🦀".encode()
        assert len(history) == 524288
        update = SimpleNamespace(seconds=4294967, review=None, batch=batch(history, text))
        assert handle.poll(w, update, True, True)
        assert body(w).encode() == text
        assert labels(w, "live-tools-61") == ["⌄", "4096 tool calls"]
        assert labels(w, "live-call-61-63")[-2:] == ["42 ms", "Completed"]
    print("preview: atomic tool and text replay, refusal preserves both cursors, maximum batch")


def large_panes(scene):
    data = snapshot(panes=4)
    with closing(Display(scene, page=data)) as page:
        w = page.window
        handles = [bind(w, i, 60+i, f"{i:032x}") for i in range(1, 5)]
        before = w.editors()
        for i, handle in enumerate(handles):
            text = bytes([65+i])*2097152
            assert handle.batch(w, text+bytes(12), False)
        for i in range(4):
            assert body(w, 61+i) == chr(65+i)*2097152
        assert handles[1].clear(w)
        assert not body(w, 62) and body(w, 64) == "D"*2097152
        assert w.editors() == before
    print("preview: four independent 2 MiB panes, isolated retirement and untouched editors")


def activity_capacity(scene):
    from statistics import median
    with closing(Display(scene, page=snapshot())) as page:
        w = page.window
        p = bind(w)
        stamp = "🦀".encode()*256
        maximum = tool(1, name=stamp, detail=stamp)
        assert p.activity(w, 0, maximum)
        toggle(w, "live-tools-61")
        assert labels(w, "live-call-61-0")[0].encode() == stamp + b"  " + stamp
        offset = len(maximum)
        samples = []
        for start in range(1, 4097, 128):
            batch = b"".join(tool(i) for i in range(max(start, 2), start+128))
            batch += b"".join(tool(i, 2, 123) for i in reversed(range(start, start+128)))
            begin = time.perf_counter()
            assert p.activity(w, offset, batch)
            samples.append((time.perf_counter()-begin)*1000)
            offset += len(batch)
        assert not p.activity(w, offset, tool(4097))
        assert labels(w, "live-tools-61") == ["⌄", "4096 tool calls"]
        assert labels(w, "live-call-61-63")[-2:] == ["123 ms", "Completed"]
        print(f"activity: 8192 events in 32 batches, median pipe, layout and decode {median(samples):.2f} ms")


def four_panes(root):
    scene = workspace(root, "four")
    ids = [61, 62] + [int(store(scene, "thread", 3, "Claude").split()[1]) for _ in range(2)]
    store(scene, "save-layout", *ids)
    cases = ("north", "east", "south", "west")
    expected = ["π🦀\n" + name for name in cases]
    with screen(scene, client=preview_child(root), preview=True) as view, ExitStack() as stack:
        for slot, case in enumerate(cases, 1):
            view.type(case, slot)
            view.act("submit", slot)
            view.act("now", slot)
            view.type("draft " + case, slot)
        saved = view.window.editors()
        def drive(ready):
            for _ in range(320):
                if view.schedule.refresh:
                    refresh(view, stack)
                if ready():
                    return
                view.clock[0] += 50
                due = view.schedule.next(view.window)
                if due:
                    view.act(*due)
                time.sleep(.004)
            raise AssertionError([(t, body(view.window, t)) for t in ids])

        drive(lambda: [body(view.window, t) for t in ids] == expected)
        assert len(rows(scene, "live_turns")) == 4 and len(view.schedule.replies) == 4
        assert len({reply.turn for reply in view.schedule.replies.values()}) == 4
        assert view.window.editors() == saved and view.window.active == 4
        view.act("stop", 2)
        expected[1] = ""
        assert [body(view.window, t) for t in ids] == expected
        for index in (0, 2, 3):
            (root / "project" / cases[index]).touch()
            expected[index] += "!"
        drive(lambda: [body(view.window, t) for t in ids] == expected and not view.schedule.in_flight(ids[1]))
        for index in (3, 0, 2):
            (root / "project" / (cases[index] + "-end")).touch()
        drive(lambda: not view.schedule.due)
        assert view.window.editors() == saved and not view.schedule.replies
        assert not rows(scene, "live_turns") and len(rows(scene, "reply_turns")) == 4
        for i, thread in enumerate(ids):
            records = [(r[2], r[3]) for r in rows(scene, "messages") if r[1] == thread]
            result = ("error", "Stopped") if i == 1 else ("assistant", "saved answer")
            assert records == [("user", cases[i]), result], records
        assert all("π🦀".encode() not in data and b"draft north" not in data for data in image(scene).values())
    print("preview: four concurrent watched turns, independent cancellation, draft identity and refresh passed")


def completed(root):
    # Exercise the real final store transaction independently of stop.
    scene = workspace(root, "complete")
    answer = b"Final answer"
    start, = parse(store(scene, "begin", 61, data=b"ask").decode()).rows
    turn = start[1]
    with connect(scene) as w:
        w.send(14, value="unsent")
        private = w.editors()
        p = bind(w, turn=turn)
        assert p.append(w, 0, SECRET.encode())
        before = w.handover()
        result, = parse(store(scene, "finish", 61, turn, "assistant", 37, data=answer).decode()).rows
        assert result[1] == turn and result[3] == "idle"
        assert p.clear(w) and not body(w)
        with closing(refreshed(scene, before, private)) as page:
            final = page.window
            final.send(44, 1, 5)
            assert not replace(p).bind(final) and not p.append(final, len(SECRET.encode()), b"late")
            assert final.record(20)[1] == answer and final.editors() == private
            assert find(final, f"reply-{result[2]}") and find(final, f"copy-{result[2]}")
            assert not any(SECRET in n.text for n in final.tree)
        assert all(SECRET.encode() not in data for data in image(scene).values())
    print("preview: final native assistant message replaces the preview and owns its actions")


def snapshot(count=1, first=61, *, panes=2):
    threads = "".join(f'  {60+i} 1 "Pane {i}" "Codex" ~ "running"\n' for i in range(3, panes+1))
    slots = "".join(f'  {i} 1 {60+i} "Codex" "draft {i}" ~ ~\n' for i in range(3, panes+1))
    header = f'''table activation {{
  thread
  0
}}
table projects {{
  id name
  1 "Project"
}}
table threads {{
  id project title provider model status
  {first} 1 "First" "Claude" ~ "running"
  62 1 "Second" "Codex" ~ "running"
{threads}}}
table panes {{
  number project thread provider draft scroll parent
  1 1 {first} "Claude" "left" ~ ~
  2 1 62 "Codex" "right" ~ ~
{slots}}}
table messages {{
  thread id role body version
'''
    messages = [f'  {first} {i} "user" "Prompt {i}" 0' for i in range(1, count+1)]
    messages.extend(f'  {60+i} {3999+i} "user" "Question" 0' for i in range(2, panes+1))
    return (header + "\n".join(messages) + "\n}\n").encode()


def bind(w, pane=1, thread=61, turn=TURN):
    w.send(44, pane, 5)
    preview = Preview(pane, thread, 42, turn)
    assert preview.bind(w)
    return preview


def replay(scene):
    with closing(Display(scene, page=snapshot())) as display:
        w = display.window
        p = bind(w)
        original = w.editors(), w.handover()
        offset = 0
        for changed, keys, delta, expected in FROZEN[:-1]:
            if not keys:
                assert p.clear(w)
            if changed:
                for b in delta.encode():
                    assert p.append(w, offset, bytes([b]))
                    offset += 1
            assert body(w) == expected
            for key in ("running-61", "live-reply-61"):
                assert any(n.key == key for n in w.tree) == (key in keys)
            assert (w.editors(), w.handover()) == original
        assert not p.append(w, offset, b"late") and not p.clear(w)
        assert not replace(p).bind(w)
    print("preview: frozen live_messages, byte-split UTF-8, no editor history or handover text")


def bottom(w):
    block = find(w, "running-61")
    parent = w.tree[block.parent]
    return block.rect[1] + block.rect[3] - parent.rect[1] - parent.rect[3]


def scrolling(scene, count):
    with closing(Display(scene, page=snapshot(count))) as display:
        w = display.window
        w.send(16, x=1600, y=800)
        w.send(44, 1, 5)
        base_scroll = w.scroll[0]
        left = bind(w)
        right = bind(w, 2, 62, OTHER)
        assert right.append(w, 0, b"independent")
        w.send(29, 2)
        w.send(14, value=" independent draft")
        w.send(0, 1)
        selection = w.anchor, w.focus
        other = w.scroll[1]
        before = w.scroll[0]
        text = ("A long paragraph " * 20 + "\n") * 16
        assert left.append(w, 0, text.encode())
        assert w.scroll[0] > before and abs(bottom(w)) < .1, (count, bottom(w))
        if count > 32:
            assert not any(n.key.startswith("message-") and n.key != "message-4001" for n in w.tree)
        assert w.scroll[1] == other and body(w, 62) == "independent"
        assert w.active == 2 and (w.anchor, w.focus) == selection
        x, y = point(w, "timeline-61")
        for _ in range(3):
            w.send(17, 1, x, y)
        away = w.scroll[:]
        assert find(w, "scroll-end")
        assert left.append(w, len(text), b"\nnext\n")
        assert w.scroll == away, (count, w.scroll, away)
        w.send(13, 0, *point(w, "scroll-end"))
        assert w.scroll[0] > away[0] and abs(bottom(w)) < .1
        h = find(w, "live-reply-61").rect[3]
        w.send(16, x=1040, y=700)
        assert find(w, "live-reply-61").rect[3] > h and abs(bottom(w)) < .1
        w.send(16, x=470, y=680)
        w.send(29, 2)
        assert body(w, 62) == "independent" and not body(w, 61)
        assert left.append(w, len(text) + 6, b"hidden")
        w.send(29, 1)
        assert body(w) == text + "\nnext\nhidden" and abs(bottom(w)) < .1
        w.send(16, x=1600, y=800)
        assert left.clear(w)
        assert not body(w) and body(w, 62) == "independent"
        assert w.scroll[0] == base_scroll, (base_scroll, w.scroll[0])
        assert len([n for n in w.tree if n.key.startswith("message-")]) < 20
        w.send(29, 2)
        assert (w.anchor, w.focus) == selection
        w.send(11, 2, value="z")
        assert w.record()[1] == b"right"
        assert right.clear(w)
    print(f"preview: {count} saved rows, follow, wheel, rewrap, tab switches, selection and undo")


def bad_packet(w, key, slot, data, x=0, y=0):
    w.task.stdin.write(struct.pack("<5I", key, slot, x, y, len(data)) + data)
    w.task.stdin.flush()
    assert w.task.stdout.read(4) == bytes(4), (key, slot, x, y, len(data))


def refusals(scene, root):
    key = struct.pack("<qq32s", 61, 42, TURN.encode())
    with closing(Display(scene, page=snapshot())) as page:
        w = page.window
        bad_packet(w, 46, 1, key)
        w.send(44, 1, 4)
        bad_packet(w, 46, 1, key)
        w.send(44, 1, 5)
        w.send(44, 2, 5)
        for data in (b"", key[:-1], key + b"x", key[:16] + b"Z" * 32,
                     key[:8] + bytes(8) + key[16:], bytes(8) + key[8:]):
            bad_packet(w, 46, 1, data)
        for slot in (0, 2, 3, 5):
            bad_packet(w, 46, slot, key)
        bad_packet(w, 46, 1, key, y=1)
        bad_packet(w, 47, 1, key + b"x")
        p = bind(w)
        before = w.tree, w.handover()
        for forged in (key[:16] + OTHER.encode(), key[:8] + bytes(8) + key[16:],
                       struct.pack("<q", 62) + key[8:]):
            bad_packet(w, 47, 1, forged + b"x")
            bad_packet(w, 48, 1, forged)
        bad_packet(w, 47, 2, key + b"x")
        bad_packet(w, 47, 1, key)
        bad_packet(w, 48, 1, key + b"x")
        bad_packet(w, 48, 1, key, x=1)
        for bad in (b"\0", b"\xc0", b"\xcfX", b"\xed\xa0", b"\xff", b"\x88", b"\xf4\x90", b"\xe0\x9f"):
            assert not p.append(w, 0, bad), bad
        assert not p.append(w, 2, b"gap") and not p.append(w, 0, bytes(16385))
        assert before == (w.tree, w.handover())
        assert p.append(w, 0, b"\xf0") and not body(w)
        assert not p.append(w, 1, b"\x80")
        assert p.append(w, 1, "🦀".encode()[1:]) and body(w) == "🦀"
        assert not p.append(w, 0, b"repeated")
        w.send(11, 2, value="a")
        w.send(6)
        assert w.record()[1] == b"" and body(w) == "🦀"
        with closing(Display(scene, w.handover(), page=snapshot(first=63))) as switched:
            assert not p.append(switched.window, 4, b"late")
            switched.window.send(44, 1, 5)
            assert not replace(p).bind(switched.window)
            assert not body(switched.window)
        assert p.clear(w)
        assert not p.append(w, 4, b"late")
        w.send(44, 1, 0)
        w.send(44, 1, 5)
        assert not replace(p, turn=OTHER, token=43).bind(w)
    for page_data in (snapshot().replace(b'"running"', b'"idle"'),
                      snapshot().replace(b'"user"', b'"assistant"')):
        with closing(Display(scene, page=page_data)) as page:
            page.window.send(44, 1, 5)
            bad_packet(page.window, 46, 1, key)
    with connect("split-black") as sample:
        bad_packet(sample, 46, 1, key)
    path = root / "bad.kn"
    path.write_bytes((HERE / "workspace.kn").read_bytes() + snapshot())
    for size, value in ((16433, b""), (48, key[:-1])):
        bad = struct.pack("<5I", 46, 1, 0, 0, size) + value
        result = subprocess.run([HERE / "build/desktop", path, "--live"], input=bad,
                                capture_output=True, timeout=5)
        assert result.returncode == 2 and b"preview packet" in result.stderr, result.stderr
    print("preview: wrong thread, pane, turn, ticket, offset, inactive states and malformed packet refusals")


def tables(scene):
    def fields():
        return [n for n in w.tree if 27 <= n.kind <= 29]

    with closing(Display(scene, page=snapshot())) as page:
        w = page.window
        p = bind(w)
        data = b"| name | x | y |"
        assert p.append(w, 0, data)
        assert [n.text for n in fields()] == ["name", "x", "y"]
        initial = fields()[0].rect[2]
        part = b"\n|:-|:-:|"
        assert p.append(w, len(data), part)
        data += part
        assert [n.kind for n in fields()] == [27, 28, 27]
        part = b"-:|\n| much wider name | 3 | 4 |"
        assert p.append(w, len(data), part)
        data += part
        assert fields()[0].rect[2] > initial
        assert [n.kind for n in fields()] == [27, 28, 29] * 2
        assert p.append(w, len(data), b"\n| a\\|b | 5 |\n| **end** | 6 | 7 | extra |\n")
        cells = fields()
        assert cells[0].rect[2] > initial
        assert [n.text for n in cells[6:]] == ["a|b", "5", "", "end", "6", "7"]
        for index, n in enumerate(cells):
            assert n.rect[::2] == cells[index % 3].rect[::2]
        draw(scene, w)
        assert p.clear(w) and not fields()
    with closing(Display(scene, page=snapshot())) as page:
        w = page.window
        source = b"> a|b\n> -|-\n> " + b"word " * 80 + b"|last\nnext"
        assert bind(w).append(w, 0, source)
        assert len(fields()) == 4 and fields()[2].rect[3] > 22
        assert fields()[1].rect[0] == fields()[3].rect[0]
        assert body(w).endswith("lastnext")
        draw(scene, w)
    print("preview: pending tables, live widths, alignment, escaping, wrapping and retirement")


def quote_styles(scene):
    from host import QUOTE_TEXT, TASK_PAINT, TEXT

    doc = "> # Heading\n>\n> one\n>> שלום\n\noutside"
    opts = dict(width=1.25, pad=7.75, rule=0x31415980, text=0xf0e0d0aa)
    with closing(Display(scene, page=snapshot())) as page:
        w = page.window
        assert bind(w).append(w, 0, doc.encode())
        initial = list(w.tree)
        assert not w.quote_style()
        assert w.quote_style(**opts) and not w.quote_style(**opts)
        outer, inner = [n for n in w.tree if n.kind == 23]
        assert inner.rect[0] == outer.rect[0]+9 and inner.rect[2] == outer.rect[2]-9
        rules = [op for op in w.commands if op[1] == TASK_PAINT and w.tree[op[0]].kind == 23]
        assert len(rules) == 2
        for op, node in zip(rules, (outer, inner)):
            assert op[3]/128 == node.rect[0]+(node.rect[2]-1.25 if node is inner else 0)
            assert op[5] == 160 and op[7:] == (0x314159, 80*1024+128)
        assert [(w.tree[i].text, b & 0xffffffff) for i, v, _, _, b, *_ in w.commands
                if v == QUOTE_TEXT] == [("one", opts["text"]), ("שלום", opts["text"])]
        assert {"Heading", "outside"} <= {w.tree[i].text for i, v, *_ in w.commands if v == TEXT}
        draw(scene, w)
        assert w.quote_style(width=0, pad=0, text=0)
        assert not any(w.tree[i].kind == 23 for i, *_ in w.commands)
        assert all(b == 0 for _, v, _, _, b, *_ in w.commands if v == QUOTE_TEXT)
        assert w.quote_style() and w.tree == initial
        for invalid in (dict(width=-1), dict(pad=float("nan")), dict(text=-1), dict(rule=1 << 32)):
            try:
                w.quote_style(**invalid)
            except ValueError:
                continue
            raise AssertionError(invalid)

    saved = json.dumps("> " + "wrapped quote " * 28).encode()
    raw = snapshot(40).replace(b'  61 40 "user" "Prompt 40"', b'  61 40 "assistant" '+saved)
    styled = raw + b"table markdown_quote {\nwidth pad rule text\n128 8192 -1 -1\n}\n"
    with connect(scene, preview=styled) as w:
        assert not w.quote_style(pad=128)
        old, state = w.measured_rows(), w.handover()
        assert struct.unpack_from("<I", old, 4)[0] & 8192
        assert w.quote_style(width=4, pad=126, text=0xffffffff, rule=0)
        assert old == w.measured_rows()
        assert w.quote_style() and old != w.measured_rows()
    for body in (raw, styled):
        with connect(scene, preview=body, measured=old, state=state) as warm, \
                connect(scene, preview=body, state=state) as cold:
            assert warm.tree == cold.tree and warm.measured_rows() == cold.measured_rows()


def quotes(scene):
    with closing(Display(scene, page=snapshot())) as page:
        w = page.window
        p = bind(w)
        intro = "before\n> **outer**\n>> 雪\n> lazy".encode()
        assert p.append(w, 0, intro)
        assert body(w) == "beforeouter雪 lazy"
        rest = b"\n>\n> # title\n> - first\n> - second\n> ~~~\n> > literal\n> ~~~\n\nafter"
        assert p.append(w, len(intro), rest)
        assert body(w) == "beforeouter雪 lazytitle•first•second> literalafter"
        outer, inner = [i for i, n in enumerate(w.tree) if n.kind == 23]
        outer_rule, outer_body = [n for n in w.tree if n.parent == outer]
        assert outer_rule.rect == (w.tree[outer].rect[0], w.tree[outer].rect[1], 2, w.tree[outer].rect[3])
        assert w.tree[inner].parent == outer_body.ordinal
        assert w.tree[inner].rect[0] == w.tree[outer].rect[0] + 14
        assert w.tree[inner].rect[2] == w.tree[outer].rect[2] - 14
        by_text = {n.text: n for n in w.tree if n.text}
        inner_rule, inner_body = [n for n in w.tree if n.parent == inner]
        assert inner_rule.rect[2] == 2 and inner_body.rect[2] == w.tree[inner].rect[2] - 2
        assert by_text["雪 lazy"].parent == inner_body.ordinal and by_text["title"].heading == 1
        assert by_text["outer"].rect[0] == by_text["before"].rect[0] + 14
        assert by_text["after"].rect[0] == by_text["before"].rect[0]
        assert by_text["after"].rect[1] == w.tree[outer].rect[1] + w.tree[outer].rect[3] + 24
        draw(scene, w)
        assert p.clear(w) and not any(n.kind == 23 for n in w.tree)
    with closing(Display(scene, page=snapshot())) as page:
        w = page.window
        assert bind(w).append(w, 0, b">     quoted\r\n>     code\r\n\r\n> separate")
        assert [n.text for n in w.tree if w.tree[n.parent].role == 7] == ["quoted\ncode"]
        assert len([n for n in w.tree if n.kind == 23]) == 2
    print("preview: nested quote geometry, lazy lines, code, list, heading, paint and retirement")


def list_rows(w):
    for i, row in enumerate(w.tree):
        if row.kind == 18:
            marker, content = [n for n in w.tree if n.parent == i]
            if content.role == 0 and content.key == "~":
                content = next((n for n in w.tree if n.parent == content.ordinal), content)
            yield row, marker, content


def list_markers(scene):
    from host import BOX, TEXT

    doc = "- parent\n  - child\n- last\n\n99. x\n100. y"
    with closing(Display(scene, page=snapshot())) as page:
        w = page.window
        assert bind(w).append(w, 0, doc.encode())
        initial = list(w.tree)
        assert w.task_style(markers_outside=True, nested=(16, 28))
        assert not w.task_style(markers_outside=True, nested=(16, 28))
        markers = [n for n in w.tree if n.kind == 19]
        assert [n.rect[2] for n in markers] == [32, 16, 32, 35, 35]
        assert all(n.rect[3] == 22.40625 for n in markers)
        for index, verb, _, a, b, c, d, e, f in w.commands:
            marker = w.tree[index]
            if marker.kind != 19:
                continue
            if marker.text:
                assert verb == TEXT and a == 2 and c & 32 and c >> 6
            else:
                x, y, width, _ = marker.rect
                assert verb == BOX and (a/128, b/128, c, d) == (x+width-16, y+9, 640, 640)
        draw(scene, w)
        assert w.task_style() and w.tree == initial

    raw = snapshot(40).replace(b'  61 40 "user" "Prompt 40"',
                               b'  61 40 "assistant" ' + json.dumps(doc).encode())
    styled = raw + (b"table markdown_tasks {\nsize left top indent bullets numbers gap radius active outside\n"
                    b"1024 -1 -1 2048 2048 2048 256 256 0 1\n}\n")
    with connect(scene, preview=styled) as w:
        assert not w.task_style(markers_outside=True)
        old, state = w.measured_rows(), w.handover()
        assert struct.unpack_from("<I", old, 4)[0] & 4096
    for body in (raw, styled):
        with connect(scene, preview=body, measured=old, state=state) as warm, \
                connect(scene, preview=body, state=state) as cold:
            assert warm.tree == cold.tree and warm.measured_rows() == cold.measured_rows()


def task_cursor(scene):
    doc = b"- [ ] outer\n  - [x] inner\n  - child\n- ordinary\n  - [~] active"
    with closing(Display(scene, page=snapshot())) as page:
        w = page.window
        assert bind(w).append(w, 0, doc)
        tree, commands = w.tree, w.commands
        outer, inner, child, plain, active = [n for n in tree if n.kind == 18]
        for row in (outer, inner, child, active):
            x, y, width, height = row.rect
            for point in ((x, y), (x+16, y+8), (x+40, y+8), (x+width-1/64, y+height-1/64)):
                assert w.cursor(*point, tasks=True) == "pointer"
                assert w.cursor(*point) is None and w.divider(*point) is None
        x, y, width, height = outer.rect
        for point in ((x, y+height), (x+width, y), plain.rect[:2], (active.rect[0]-1, active.rect[1])):
            assert w.cursor(*point, tasks=True) is None
        divider = next(n for n in tree if n.role == 4)
        point = divider.rect[:2]
        assert w.cursor(*point, tasks=True) == w.divider(*point) is not None
        assert w.tree is tree and w.commands is commands and not w.task_focus


def task_hover_motion(scene):
    from host import TASK_PAINT

    def fill():
        op, = [cmd for cmd in w.commands if cmd[1] == TASK_PAINT
               and cmd[5] == 15*128 and (cmd[8] >> 8) & 3 == 0]
        return op[7]*256 + (op[8] & 255)

    raw = snapshot().replace(b'  61 1 "user"', b'  61 1 "assistant" "- [ ] one" 0\n  61 2 "user"')
    with closing(Display(scene, page=raw)) as page:
        w = page.window
        w.task_style(colors=(0x314159FF, 0xFFFFFFFF, 0x001020BB, 0x123456AA,
                             0xFFFFFFFF, 0x11111188, 0xAABBCC77))
        control, = [n for n in w.tree if n.key == "control"]
        x, y = control.rect[:2]
        inside = x+8, y+7
        outside = x+72, y+7
        w.table_motion(inside, 100000, tasks=True)
        w.send(25, 1, 1, 0, "- [x] one")
        w.table_motion(..., 5000, tasks=True)
        assert fill() == 0x061625BD
        w.table_motion(..., 50000, tasks=True)
        assert fill() == 0x192B3ED7
        w.table_motion(outside, 40000, tasks=True)
        assert fill() == 0x25364BEA
        w.send(25, 1, 1, 0, "- [ ] one")
        w.table_motion(..., 1000, tasks=True)
        assert fill() == 0x25364CEA
        w.send(25, 1, 1, 0, "- [ ] longer")
        assert fill() == 0x25364CEA
        w.table_motion(..., 59000, tasks=True)
        assert fill() == 0x17293DDA
        w.table_motion(..., 25000, tasks=True)
        w.table_motion(inside, 1000, tasks=True)
        assert fill() == 0x142638D1
        draw(scene, w)
        assert w.table_motion(None, 500000, tasks=True) == (True, False)
        assert fill() == 0x001020BB


def task_hover(scene):
    from host import BOTTOM_FILL, TASK_PAINT

    def fills():
        return [op[7]*256+(op[8] & 255) for op in w.commands
                if op[1] == TASK_PAINT and op[8] >> 8 & 3 == 0 and op[5] == 15*128]

    with closing(Display(scene, page=snapshot())) as page:
        w = page.window
        assert bind(w).append(w, 0, b"- [ ] open\n- [x] done\n- [~] active\n\n|A|B|\n|-|-|\n|one|two|")
        assert w.table_motion(..., 750000) == (True, False)
        boxes = [n for n in w.tree if n.key == "control"]
        x, y, _, _ = boxes[0].rect
        center = x+8, y+8
        baseline = w.commands
        assert w.table_motion(center) == (False, False)
        assert w.table_motion((x+40, y+8), tasks=True) == (False, False)
        tree = w.tree
        assert w.table_motion(center, tasks=True) == (True, False)
        assert w.tree is tree and fills() == [0xffffff04]
        assert w.table_motion(center) == (True, False) and w.commands == baseline
        assert w.table_motion(center, tasks=True) == (True, False)
        assert w.task_style(left=32) and not fills()
        assert w.task_style() and fills() == [0xffffff04]
        assert w.table_motion(None, 50000, tasks=True) == (True, True)
        assert fills() == [0xffffff01]
        assert w.table_motion(..., 50000, tasks=True) == (True, False)
        assert w.commands == baseline
        assert w.markdown_dialect(table_row_hover=0xff000080)
        row, = [n for n in w.tree if n.kind == 26]
        assert w.table_motion((row.rect[0]+8, row.rect[1]+8), tasks=True) == (True, False)
        assert w.table_motion(center, 50000, tasks=True) == (True, True)
        assert fills() == [0xffffff04]
        assert [op[-1] & 255 for op in w.commands if op[1] == BOTTOM_FILL] == [40]
        assert w.table_motion(..., 50000, tasks=True) == (True, False)
        assert not any(op[1] == BOTTOM_FILL for op in w.commands)
        draw(scene, w)


def task_styles(scene):
    from host import TASK_PAINT

    doc = "- [ ] first\n- [~] work\n  - [x] nested\n- [X] last"
    palette = (0x314159ff, 0xffffffcc, 0x001020bb, 0x123456aa, 0x22222299, 0x11111188, 0xaabbcc77)
    opts = dict(size=13, radius=2, left=12, top=4, nested=(16, 28), gap=8, colors=palette)
    with closing(Display(scene, page=snapshot())) as page:
        w = page.window
        assert bind(w).append(w, 0, doc.encode())
        initial = list(w.tree)
        assert not w.task_style()
        for mode, width, height in (("dot", 5, 5), ("dash", 7, 2), ("ring", 7, 7)):
            assert w.task_style(active=mode, **opts)
            assert not w.task_style(active=mode, **opts)
            controls = [n for n in w.tree if n.key == "control"]
            assert len(controls) == 4
            for i, box in enumerate(controls):
                row = w.tree[w.tree[box.parent].parent]
                assert box.rect == (row.rect[0]+(0 if i == 2 else 12), row.rect[1]+4, 13, 13)
            mark, = [n for n in w.tree if n.key == "active"]
            assert mark.rect[2:] == (width, height)
            assert mark.rect[0] == controls[1].rect[0]+(13-width)/2
            assert mark.rect[1] == controls[1].rect[1]+(13-height)/2
            ops = [op for op in w.commands if op[1] == TASK_PAINT]
            assert {op[7]*256+(op[8] & 255) for op in ops} == set(palette)
            checks = [op for op in ops if (op[8] >> 8) & 3 == 3]
            assert len(checks) == 2
            assert all(op[2] == 0 and op[7:] == (0xffffff, 768+0xcc) for op in checks)
            active, = [op for op in ops if op[7] == palette[4] >> 8]
            assert active[3:7] == tuple(round(v*128) for v in mark.rect)
            assert active[8] >> 8 & 3 == (2 if mode == "ring" else 0)
            draw(scene, w)
            events = []
            point = (mark.rect[0]+width/2, mark.rect[1]+height/2)
            for event in ("down", "up"):
                assert w.task_event(event, lambda *args: events.append(args), *point)
            assert events == [("live-reply-61", "b0", doc.index("[~]"), True)]
        # Center the glyph before rounding the control's automatic inset.
        assert w.task_style(size=22.203125, left=3.5)
        glyph = next(n for n in w.tree if n.key == "mark")
        row = w.tree[w.tree[w.tree[glyph.parent].parent].parent]
        assert glyph.rect[1]-row.rect[1] == 4.265625
        for invalid in (dict(left=1024), dict(top=-1), dict(size=float("nan")),
                        dict(radius=float("inf")), dict(active="cross"), dict(colors=(0,))):
            try:
                w.task_style(**invalid)
            except ValueError:
                continue
            raise AssertionError(invalid)
        assert w.task_style()
        assert w.tree == initial

    raw = snapshot(40).replace(b'  61 40 "user" "Prompt 40"',
                               b'  61 40 "assistant" ' + json.dumps(doc).encode())
    fields = "size left top indent bullets numbers gap radius active"
    styled = raw + f"table markdown_tasks {{\n{fields}\n832 768 256 2048 1024 1792 512 128 2\n}}\n".encode()
    with connect(scene, preview=styled) as w:
        assert not w.task_style(active="ring", **dict(opts, colors=None))
        old, state = w.measured_rows(), w.handover()
        assert struct.unpack_from("<I", old, 4)[0] & 2048
        assert w.task_style(active="dash", **opts)
        assert old == w.measured_rows()
        assert w.task_style() and w.measured_rows() != old
    for body in (raw, styled):
        with connect(scene, preview=body, measured=old, state=state) as warm, \
                connect(scene, preview=body, state=state) as cold:
            assert warm.tree == cold.tree and warm.measured_rows() == cold.measured_rows()


def task_mark_motion(scene):
    from host import TASK_PAINT

    def marks():
        return [((op[8] >> 8) & 3, op[8] & 255) for op in w.commands
                if op[1] == TASK_PAINT and op[5] in (6*128, 8*128, 10*128)]

    raw = snapshot().replace(b'  61 1 "user"', b'  61 1 "assistant" "- [x] one" 0\n  61 2 "user"')
    for mode, shape in (("dot", 0), ("ring", 2), ("dash", 0)):
        with closing(Display(scene, page=raw)) as page:
            w = page.window
            w.task_style(active=mode)
            w.send(25, 1, 1, 0, "- [~] one")
            assert marks() == [(3, 255)]
            assert w.table_motion(..., 50000) == (True, True)
            assert marks() == [(shape, 72), (3, 159)]
            w.send(25, 1, 1, 0, "- [~] longer")
            assert marks() == [(shape, 72), (3, 159)]
            draw(scene, w)
            w.send(25, 1, 1, 0, "- [x] longer")
            w.table_motion(..., 50000)
            assert marks() == [(3, 145), (shape, 71)]
            w.send(25, 1, 1, 0, "- plain")
            assert w.exiting_tasks and marks() == [(3, 145), (shape, 71)]
            draw(scene, w)
            w.table_motion(..., 300000)
            assert not marks() and not w.exiting_tasks

    with closing(Display(scene, page=raw)) as page:
        w = page.window
        w.send(25, 1, 1, 0, "- [ ] one")
        w.table_motion(..., 50000)
        assert marks() == [(3, 164)]
        w.table_motion(..., 50000)
        assert marks() == [(3, 73)]
        w.table_motion(..., 400000)
        assert not marks()


def task_color(scene):
    from host import TASK_PAINT

    def colors():
        return [(op[7] << 8) | (op[8] & 255) for op in w.commands
                if op[1] == TASK_PAINT and op[5] == 15 * 128]

    raw = snapshot().replace(b'  61 1 "user"', b'  61 1 "assistant" "- [ ] one" 0\n  61 2 "user"')
    with closing(Display(scene, page=raw)) as page:
        w = page.window
        w.task_style(colors=(0x314159FF, 0xFFFFFFFF, 0x001020BB, 0x123456AA,
                             0xFFFFFFFF, 0x11111188, 0xAABBCC77))
        assert not w.color_tasks
        w.send(25, 1, 1, 0, "- [x] one")
        assert w.color_tasks and not w.entering_tasks
        assert colors() == [0x001020BB, 0x123456AA]
        assert w.table_motion(..., 50000) == (True, True)
        assert colors() == [0x122438D3, 0x213A57C8]
        draw(scene, w)
        w.send(25, 1, 1, 0, "- [x] longer")
        assert colors() == [0x122438D3, 0x213A57C8]
        assert w.table_motion(..., 50000) == (True, True)
        assert colors() == [0x24354BEC, 0x2B3E58E7]
        assert w.table_motion(..., 400000) == (True, False)
        assert not w.color_tasks and colors() == [0x314159FF] * 2
        w.send(25, 1, 1, 0, "- [ ] longer")
        w.table_motion(..., 500000)
        w.send(25, 1, 1, 0, "- [x] longer")
        w.table_motion(..., 50000)
        w.send(25, 1, 1, 0, "- [ ] longer")
        assert colors() == [0x122438D3, 0x213A58C8]
        w.table_motion(..., 1000)
        assert colors() == [0x132538D4, 0x223A58C9]
        w.table_motion(..., 99000)
        assert colors() == [0x071A2CC7, 0x1A3757B9]
        w.send(25, 1, 1, 0, "- [~] longer")
        assert w.color_tasks
        w.send(25, 1, 1, 0, "plain")
        assert not w.color_tasks


def block_clips(scene):
    from host import BLOCK_EXIT, BOX, POP, PUSH, TEXT

    doc = "intro\n\n> ~~~\n> hello\n> ~~~\n\n|a|b|\n|-|-|\n|[link](/a)|b|"
    raw = snapshot().replace(b'  61 1 "user"', b'  61 1 "assistant" ' + json.dumps(doc).encode()
                             + b' 0\n  61 2 "user"')
    with closing(Display(scene, page=raw)) as page:
        w = page.window
        card = next(n for n in w.tree if n.role == 7)
        table = next(n for n in w.tree if n.kind == 24)
        w.send(25, 1, 1, 0, "intro")
        assert len(w.departures) == 2
        groups = list(w.departures.values())
        for node in (card, table):
            items, = [group for group in groups if any(n is node for n, _ in group)]
            verbs = [op[1] for n, op in items if n is node]
            assert verbs[0] == PUSH and verbs[-1] == POP and BOX in verbs
            assert any(op[1] == TEXT for _, op in items)
            stack = []
            for n, op in items:
                if op[1] == PUSH:
                    stack.append(n)
                elif op[1] == POP:
                    assert stack.pop() is n
            assert not stack
        assert not draw(scene, w).links
        assert w.table_motion(..., 50000) == (True, True)
        assert [op[3] for op in w.commands if op[1] == BLOCK_EXIT] == [40870, 40870]
        w.send(25, 1, 1, 0, doc)
        assert not w.departures and w.entering_tasks
        assert w.table_motion(..., 750000) == (True, False)
        assert draw(scene, w).links


def prose_exit(scene):
    from host import BLOCK_EXIT, TASK_ENTER
    from paint import Painter, cairo

    def layers():
        return {node.text: op[3] for op in w.commands if op[1] == BLOCK_EXIT
                for node, _ in w.departures[op[4]] if node.links}

    def render():
        painter = Painter(scene)
        image = cairo.ImageSurface(cairo.FORMAT_ARGB32, 1400, 900)
        painter.draw(cairo.Context(image), w)
        assert not painter.links
        return bytes(image.get_data())

    doc = "plain\n\n[first](/a)\n\n# [second](/b)"
    raw = snapshot().replace(b'  61 1 "user"', b'  61 1 "assistant" ' + json.dumps(doc).encode()
                             + b' 0\n  61 2 "user"')
    with closing(Display(scene, page=raw)) as page:
        w = page.window
        w.send(16, x=1400, y=900)
        w.send(25, 1, 1, 0, "plain\n\n[first](/a)")
        assert layers() == {"second": 65535}
        assert w.table_motion(..., 50000) == (True, True)
        w.send(25, 1, 1, 0, "plain")
        assert layers() == {"first": 65535, "second": 40870}
        assert not w.task_event("next", on_link=lambda *_: None)
        full = render()
        assert w.table_motion(..., 50000) == (True, True)
        fading = render()
        assert full != fading
        assert w.table_motion(..., 244317) == (True, False)
        assert not w.departures and not w.exiting_tasks
        assert render() != fading

    with closing(Display(scene, page=raw)) as page:
        w = page.window
        w.send(25, 1, 1, 0, "plain")
        assert w.table_motion(..., 50000) == (True, True)
        w.send(25, 1, 1, 0, doc)
        assert not w.departures
        assert w.table_motion(..., 50000) == (True, True)
        assert [op[3] for op in w.commands if op[1] == TASK_ENTER and op[4]] == [37173, 37173]
        assert w.table_motion(..., 1000000) == (True, False)


def prose_entry(scene):
    from host import TASK_ENTER

    def layers():
        return [(w.tree[n].kind, alpha) for n, verb, _, alpha, opening, *_ in w.commands
                if verb == TASK_ENTER and opening]

    raw = snapshot().replace(b'  61 1 "user"', b'  61 1 "assistant" "plain" 0\n  61 2 "user"')
    with closing(Display(scene, page=raw)) as page:
        w = page.window
        assert not layers()
        w.send(25, 1, 1, 0, "plain\n\n[more](/more)")
        assert layers() == [(0, 0)]
        assert w.table_motion(..., 50000) == (True, True)
        assert layers() == [(0, 18455)]
        w.send(25, 1, 1, 0, "plain\n\n[changed](/new)\n\n# New")
        assert layers() == [(0, 18455), (11, 0)]
        draw(scene, w)
        assert w.table_motion(..., 664164) == (True, True)
        assert len(layers()) == 1
        assert w.table_motion(..., 50000) == (True, False)
        w.send(25, 1, 1, 0, "plain")
        assert not layers()
        w.send(25, 1, 1, 0, "plain\n\n> quote\n\n- one\n- two")
        assert layers() == [(23, 0), (17, 0)]
        draw(scene, w)

    with closing(Display(scene, page=snapshot())) as page:
        w = page.window
        live = bind(w)
        assert live.append(w, 0, b"plain")
        assert layers() == [(0, 0)]
        assert w.table_motion(..., 50000) == (True, True)
        assert live.append(w, 5, b"\n\n[more](/more)")
        assert layers() == [(0, 18455), (0, 0)]
        assert live.clear(w)
        assert not layers()


def task_entry(scene):
    from host import TASK_ENTER, TEXT

    def layers():
        return [(w.tree[op[0]].kind, op[3]) for op in w.commands if op[1] == TASK_ENTER and op[4]]

    with closing(Display(scene, page=snapshot())) as page:
        w = page.window
        live = bind(w)
        data = b"- [x] first"
        assert live.append(w, 0, data)
        assert w.entering_tasks and layers() == [(18, 0)]
        assert w.table_motion(..., 50000) == (True, True)
        assert layers() == [(18, 18455)]
        assert live.append(w, len(data), b" more\n- [ ] second")
        assert layers() == [(18, 18455), (18, 0)]
        draw(scene, w)
        assert w.table_motion(..., 664164) == (True, True)
        assert len(layers()) == 1
        assert w.table_motion(..., 50000) == (True, False)
        assert not layers() and not w.entering_tasks

    doc = "- first\n- [x] last"
    raw = snapshot().replace(b'  61 1 "user"', b'  61 1 "assistant" ' + json.dumps(doc).encode()
                             + b' 0\n  61 2 "user"')
    with closing(Display(scene, page=raw)) as page:
        w = page.window
        assert not w.entering_tasks
        w.send(25, 1, 1, 0, "- [ ] first\n- [x] last")
        assert layers() == [(20, 0)]
        start, end = [i for i, op in enumerate(w.commands) if op[1] == TASK_ENTER]
        assert not any(op[1] == TEXT for op in w.commands[start:end])
        w.send(25, 1, 1, 0, "intro")
        w.table_motion(..., 750000)
        w.send(25, 1, 1, 0, "intro\n\n- [ ] outer\n  - [x] inner")
        assert layers() == [(18, 0)]
        start, end = [i for i, op in enumerate(w.commands) if op[1] == TASK_ENTER]
        assert sum(op[1] == TEXT for op in w.commands[start:end]) >= 2
        assert w.table_motion(..., 714163) == (True, True)
        assert w.table_motion(..., 1) == (True, False)
        assert not w.entering_tasks


def task_exit(scene):
    from host import TASK_EXIT

    def layers():
        return sorted(op[3] for op in w.commands if op[1] == TASK_EXIT and op[3])

    doc = "- [x] first\n- [~] second"
    raw = snapshot().replace(b'  61 1 "user"', b'  61 1 "assistant" ' + json.dumps(doc).encode()
                             + b' 0\n  61 2 "user"')
    with closing(Display(scene, page=raw)) as page:
        w = page.window
        first = next(n for n in w.tree if n.key == "control")
        x, y = first.rect[:2]
        w.send(25, 1, 1, 0, "- first\n- [~] second")
        assert w.exiting_tasks and layers() == [65535]
        assert w.cursor(x+8, y+8, tasks=True) is None
        assert not w.task_event("down", lambda *args: None, x+8, y+8)
        assert w.table_motion(..., 50000) == (True, True) and layers() == [40870]
        draw(scene, w)
        w.send(25, 1, 1, 0, "- first\n- second")
        assert layers() == [40870, 65535]
        assert w.table_motion(..., 244316) == (True, True) and layers()[0] == 257
        assert w.table_motion(..., 1) == (True, True) and len(layers()) == 1
        assert w.table_motion(..., 50000) == (True, False) and not layers()
        assert not w.exiting_tasks
        w.send(25, 1, 1, 0, doc)
        w.send(25, 1, 1, 0, "- first\n- second")
        assert len(layers()) == 2
        w.send(25, 1, 1, 0, doc)
        assert not layers() and not w.exiting_tasks


def task_rebind(scene):
    source = "- [ ] outer\n  - [x] first\n  - [~] second\n- [ ] last"
    events = []

    def event(action):
        return w.task_event(action, lambda *args: events.append(args))

    with closing(Display(scene, page=snapshot())) as page:
        w = page.window
        live = bind(w)
        data = source.encode()
        assert live.append(w, 0, data)
        assert event("next") and event("next")
        assert live.append(w, len(data), b"\n- [ ] added")
        w.send(16, x=1180, y=800)
        assert w.task_style(size=13, left=12)
        assert w.task_focus and event("space")
        assert events.pop() == ("live-reply-61", "b0", data.index(b"[x]"), False)
        assert live.clear(w)
        assert not w.task_focus and not event("space")

    raw = snapshot().replace(b'  61 1 "user"', b'  61 1 "assistant" ' + json.dumps(source).encode()
                             + b' 0\n  61 2 "user"')
    with closing(Display(scene, page=raw)) as page:
        w = page.window
        assert event("next") and event("next")
        changed = "- [x] outer\n  - ordinary\n  - [ ] 雪\n- [x] last"
        w.send(25, 1, 1, 0, changed)
        assert w.task_focus and event("space")
        assert events.pop() == ("response-1", "b0", changed.encode().index(b"[ ]"), True)
        w.send(25, 1, 1, 0, "- [x] outer\n- [ ] last")
        assert event("space") and events.pop() == ("response-1", "b0", 2, False)
        w.send(25, 1, 1, 0, "plain")
        w.send(25, 1, 1, 0, source)
        assert not w.task_focus and not event("space")
        w.send(25, 1, 1, 0, "- [ ] first\n- regular\n- [~] third")
        assert event("next")
        w.send(25, 1, 1, 0, "- regular\n- [x] second\n- [ ] third")
        assert event("space") and events.pop() == ("response-1", "b0", 12, False)
        w.send(29, 2)
        assert not w.task_focus and not event("space") and not events


def task_focus_ring(scene):
    from host import TASK_PAINT

    with closing(Display(scene, page=snapshot())) as page:
        w = page.window
        assert bind(w).append(w, 0, b"- [ ] open\n- [x] done")
        for size, radius in ((16, 4), (13, 0), (17.5, 3.25), (16, 1024)):
            w.task_style(size=size, radius=radius)
            box = next(n for n in w.tree if n.key == "control")
            x, y = box.rect[:2]
            events = []

            def event(action):
                return w.task_event(action, lambda *args: events.append(args), x+8, y+8)

            baseline = w.commands
            assert event("next")
            focus = w.task_focus
            ring, = [op for op in w.commands if op[1] == TASK_PAINT and op not in baseline]
            assert ring[:3] == (box.parent, TASK_PAINT, 0)
            assert ring[5] == int(x+size+.5)*128-int(x+.5)*128+128
            assert ring[7:] == (0x4392f7, (int(radius*128+64) if radius else 0)*1024+511)
            draw(scene, w)
            assert event("down") and w.task_focus == focus
            assert w.commands == baseline
            assert event("up") and event("enter") and event("space")
            assert len(events) == 2 and events[0] == events[1]
            assert w.commands == baseline
            assert event("next") and w.task_focus != focus
            assert event("previous") and ring in w.commands
            event("cancel")
            assert not w.task_focus and w.commands == baseline


def task_activation(scene):
    source = "雪 [x] plain\r\n\r\n> - [~] start\r\n> - [X] done\r\n\r\n- > - [ ] nested\n"
    data = source.encode()
    for live in (False, True):
        raw = snapshot()
        if not live:
            raw = raw.replace(b'  61 1 "user"', b'  61 1 "assistant" ' +
                              json.dumps(source, ensure_ascii=False).encode() + b' 0\n  61 2 "user"')
        with closing(Display(scene, page=raw)) as page:
            w = page.window
            w.send(16, x=1200, y=800)
            if live:
                handle = bind(w)
                for i in range(0, len(data), 3):
                    assert handle.append(w, i, data[i:i+3])
            owner = "live-reply-61" if live else "response-1"
            tree = prose_tree(w, owner)
            seen = []

            def callback(*event):
                seen.append(event)

            def event(action, point=(0, 0), **opts):
                return w.task_event(action, callback, *point, **opts)

            first, second, last = [(n.rect[0]+8, n.rect[1]+8) for n in w.tree if n.key == "control"]
            assert not w.task_event("down", None, *first)
            assert not event("down", first, read_only=True)
            assert not event("up", first)
            assert not event("space")
            assert not event("down", (-1, -1))
            baseline = w.commands
            assert event("down", first) and w.task_focus
            assert w.commands is baseline
            assert event("up", second)
            assert event("down", first)
            event("cancel")
            assert not event("up", first)
            assert not seen
            assert event("next") and event("enter") and not seen
            assert event("space")
            assert event("next") and event("space")
            assert event("next") and event("space")
            assert not event("next")
            assert event("previous") and event("space")
            assert event("down", second) and event("up", second)
            start = (owner, "b1", data.index(b"[~]"), True)
            done = (owner, "b1", data.index(b"[X]"), False)
            nested = (owner, "b2", data.index(b"[ ]"), True)
            assert seen == [start, done, nested, nested, done], seen
            assert event("down", last)
            assert not event("up", last, read_only=True)
            assert not event("space")
            assert event("down", first)
            if live:
                assert handle.append(w, len(data), b"\n- [ ] new")
            else:
                w.send(16, x=1180, y=800)
            assert not event("up", first) and not event("space")
            assert len(seen) == 5
            if not live:
                w.send(16, x=1200, y=800)
                assert prose_tree(w, owner) == tree
            draw(scene, w)


def task_controls(scene):
    from host import BOX, TASK_PAINT

    for source, inset in (("- [ ] wait `a`\n- [~] running `b`\n- [x] done", 8),
                          ("- [ ] שלום\n- [~] עולם\n- [x] יום", 196),
                          ("9999. [ ] wait\n1. [x] done", 34),
                          ("- [ ]\n- [x]\n", 8)):
        raw = snapshot().replace(b'  61 1 "user"', b'  61 1 "assistant" ' +
                                 json.dumps(source).encode() + b' 0\n  61 2 "user"')
        with closing(Display(scene, page=raw)) as page:
            w = page.window
            assert w.markdown_dialect(prose_width=220, prose_center=True)
            expected = prose_tree(w, "response-1")
            handle = bind(w)
            data = source.encode()
            for at in range(0, len(data), 3):
                assert handle.append(w, at, data[at:at+3])
            assert prose_tree(w, "live-reply-61") == expected
            boxes = [n for n in w.tree if n.key == "control"]
            assert len(boxes) == 2 * len(source.splitlines())
            for box in boxes:
                gutter = w.tree[box.parent]
                row = w.tree[gutter.parent]
                x, y = row.rect[:2]
                assert box.rect == (x+inset, y+3.203125, 16, 16)
                mark, = [n for n in w.tree if n.parent == box.ordinal]
                side = 6 if gutter.kind == 22 else 10
                assert mark.key == ("active" if side == 6 else "mark")
                assert mark.rect == (box.rect[0]+8-side/2, box.rect[1]+8-side/2, side, side)
                assert any(j == gutter.ordinal and verb == BOX and
                           (a,b,c,d) == (box.rect[0]*128+64, box.rect[1]*128+64, 1920, 1920)
                           for j,verb,_,a,b,c,d,*_ in w.commands)
                checks = [op[2:] for op in w.commands if op[0] == gutter.ordinal
                          and op[1] == TASK_PAINT and (op[8] >> 8) & 3 == 3]
                expected_mark = (3, *(round(v*128) for v in mark.rect), 0, 1023)
                assert checks == ([expected_mark] if gutter.kind == 21 else [])
                assert row.rect[3] == (19.203125 if source.endswith("\n") else 22.40625)
            draw(scene, w)

    for count in (256, 1024):
        with closing(Display(scene, page=snapshot())) as page:
            w = page.window
            data = b"- [~] task\n" * count
            handle = bind(w)
            assert handle.append(w, 0, data)
            boxes = sum(n.key == "control" for n in w.tree)
            if count == 256:
                assert boxes == count
            else:
                assert boxes == 0 and any(n.text == data.decode() for n in w.tree)
            assert handle.clear(w)


def lists(scene):
    task_controls(scene)
    with closing(Display(scene, page=snapshot())) as page:
        w = page.window
        p = bind(w)
        source = b"- [ ] open\n  * [~]"
        assert p.append(w, 0, source)
        assert list(list_rows(w))[-1][2].text == "[~]"
        assert p.append(w, len(source), b" running\n    + [X] done\n- last\n\n9999) first\n2) **next**\n   line")
        rows = list(list_rows(w))
        assert [content.text for _, _, content in rows] == ["open", "running", "done", "last", "first", "next line"]
        assert [m.kind for _, m, _ in rows] == [20, 22, 21, 19, 19, 19]
        assert [m.text for _, m, _ in rows[3:]] == ["•", "9999.", "10000."]
        assert [text.rect[0]-row.rect[0] for row, _, text in rows[:4]] == [32]*4
        assert [row.rect[0]-rows[0][0].rect[0] for row, _, _ in rows[:4]] == [0, 32, 64, 0]
        assert rows[4][2].rect[0] == rows[5][2].rect[0] and rows[4][1].rect[2] > 32
        assert rows[1][0].rect[1] - rows[0][0].rect[1] == 26.40625
        assert all(m.role != 1 for _, m, _ in rows)
        draw(scene, w)
        assert p.clear(w) and not list(list_rows(w))
    print("preview: list nesting, read-only tasks, streamed states, numbering, marker widths and paint")


def headings(scene):
    with closing(Display(scene, page=snapshot())) as page:
        w = page.window
        p = bind(w)
        source = b"# first\nsecond\n"
        assert p.append(w, 0, source)
        assert [(n.heading, n.text) for n in w.tree if n.heading] == [(1, "first")]
        assert p.append(w, len(source), b"---\n### third ###\n#### four\n##### five\n###### six\n\n* * *\nbody")
        titles = [n for n in w.tree if n.heading]
        assert [n.heading for n in titles] == [1, 2, 3, 4, 5, 6]
        assert [n.text for n in titles] == ["first", "second", "third", "four", "five", "six"]
        assert [n.face for n in titles] == [11, 12, 13, 13, 13, 13]
        assert [n.rect[3] for n in titles] == [24, 24, 20, 20, 20, 20]
        rule, = [n for n in w.tree if n.kind == 10]
        assert rule.rect[3] == .5 and rule.rect[2] == titles[0].rect[2]
        blocks = [n for n in w.tree if n.parent == rule.parent]
        gaps = [b.rect[1] - a.rect[1] - a.rect[3] for a, b in zip(blocks, blocks[1:])]
        assert gaps == [24, 20, 20, 20, 20, 32, 32], gaps
        draw(scene, w)
        assert p.clear(w) and not any(n.heading or n.kind == 10 for n in w.tree)
    print("preview: six heading levels, streamed underline, dividers, margins and paint")


def prose_tree(w, key):
    root = next(i for i, n in enumerate(w.tree) if n.key == key)
    left, top, _, _ = w.tree[root].rect
    rows = []
    for n in w.tree[root+1:]:
        if n.parent < root:
            break
        x, y, width, height = n.rect
        rows.append(replace(n, parent=n.parent-root, rect=(x-left, y-top, width, height)))
    return rows


def link_keys(scene):
    events = []

    def activate(url, thread):
        events.append((url, thread))

    def toggle(owner, block, at, checked):
        events.append((at, checked))

    def press(action, read_only=False):
        return w.task_event(action, toggle, read_only=read_only, on_link=activate)

    doc = "[one](/a) and [two](/a)\n\n- [ ] [three](/b)\n- [x] four"
    raw = snapshot().replace(b'  61 1 "user"', b'  61 1 "assistant" ' + json.dumps(doc).encode()
                             + b' 0\n  61 2 "user"')
    with closing(Display(scene, page=raw)) as page:
        w = page.window
        assert press("next")
        node, index = w.link_focus
        assert index == 0 and not w.task_focus
        assert press("enter") and events == [("/a", 0)]
        assert press("next") and w.link_focus == (node, 1)
        assert press("space") and events.pop() == ("/a", 0)
        assert press("next") and w.task_focus and not w.link_focus
        assert press("enter") and events == [("/a", 0)]
        assert press("space") and events.pop() == (doc.index("[ ]"), True)
        assert press("next") and w.link_focus and not w.task_focus
        assert press("enter") and events.pop() == ("/b", 0)
        draw(scene, w)
        assert press("next") and w.task_focus
        assert not press("next") and not w.task_focus and not w.link_focus
        assert press("previous", True) and w.link_focus
        assert press("space", True) and events.pop() == ("/b", 0)
        assert press("previous", True) and w.link_focus == (node, 1)
        w.send(25, 1, 1, 0, "[new](/z) and [two](/edited)")
        assert press("enter") and events.pop() == ("/edited", 0)
        w.send(25, 1, 1, 0, "[only](/single)")
        assert press("enter") and events.pop() == ("/single", 0)
        w.send(25, 1, 1, 0, "removed")
        assert not w.link_focus and not press("space")
        assert events == [("/a", 0)]


def invalid_link_geometry():
    for mode, payload in ((0, bytes(32)), (1, bytes(16)), (2, bytes(20)), (2, bytes(29)),
                          (2, struct.pack("<7i", 10, 9, 0, 0, 0, 0, 0)), (3, bytes(32))):
        try:
            with connect("split-black") as w:
                w.request(149, mode, 0xffffffff, 0, payload)
                assert w.task.wait(timeout=5) == 2
                assert w.task.stdout.read() == b""
        except subprocess.CalledProcessError as error:
            assert error.returncode == 2
        else:
            raise AssertionError("invalid link geometry accepted")


def link_geometry(scene):
    from paint import link_line_box

    doc = "[a 🦀 z](/one)"
    raw = snapshot().replace(b'  61 1 "user"', b'  61 1 "assistant" ' + json.dumps(doc).encode()
                             + b' 0\n  61 2 "user"')
    with closing(Display(scene, page=raw)) as page:
        w = page.window
        painter = draw(scene, w)
        node, _, layout, top = painter.links[0]
        assert layout.get_text() == "a 🦀 z"
        # End the synthetic line after a four-byte scalar, then extend
        # it by one collapsed space without changing the shaped run.
        item = SimpleNamespace(offset=0, length=6)
        line = SimpleNamespace(start_index=0, length=6, runs=[SimpleNamespace(item=item)])
        assert w.link_runs(node, 0, 2, line) == ((0, 2), -1)
        line.length = 7
        assert w.link_runs(node, 0, 2, line) == ((0, 2), 6)
        line.runs = []
        assert w.link_runs(node, 0, 2, line) == ((2, 2), 6)

        def probe(at, x, y, width=0, tracking=-2):
            data = struct.pack("<I7i", at, x, y, 12, -3, width, 7, tracking)
            return int.from_bytes(w.link_metrics(0, node, data, 4), "little")

        assert probe(1, -3, 0) == probe(1, 1, 11) == 2
        assert not any((probe(0, 0, 1), probe(1, 2, 0), probe(1, -4, 0),
                        probe(1, 0, -1), probe(1, 0, 12), probe(1, 0, 0, 1),
                        probe(1, -3, 0, tracking=-7), probe(8, 0, 0)))
        # The first run advances backwards. Only the far edge of the
        # collapsed space extends the union. Round line metrics to even.
        data = struct.pack("<9i", -1536, 1024, 3072, 1536, -512, 2048, -3072, 0, 512)
        assert struct.unpack("<4d", w.link_metrics(2, None, data, 32)) == (-1, -2, 5, 2)
        assert w.text_hit(node, 2) == 0
        assert w.link_motion(node, 2) == (0, 2)
        bounds = link_line_box(w, node, layout, top, 0, 2)
        assert bounds[2] > 0 and bounds[3] > 0
        assert w.link_motion(node, 2) == (0, 0)
        assert w.link_motion() == (-1, 1)


def link_hover(scene):
    from paint import Pango

    events = []

    def observe(url, rect):
        events.append((url, rect))

    def sample(painter, row, link):
        node, _, layout, top = painter.links[row]
        start = (node.marked[2] if node.marked else node.links)[link][0]
        box = layout.index_to_pos(start)
        point = (node.rect[0]+(box.x+box.width/2)/Pango.SCALE,
                 top+(box.y+box.height/2)/Pango.SCALE)
        assert painter.link_motion(w, point, observe)
        assert painter.link_at(w, *point) == node.links[link][2:]
        return point

    doc = "[alpha](/one) gap [beta](/two)\n\n[gamma](/three)"
    raw = snapshot().replace(b'  61 1 "user"', b'  61 1 "assistant" ' + json.dumps(doc).encode()
                             + b' 0\n  61 2 "user"')
    with closing(Display(scene, page=raw)) as page:
        w = page.window
        painter = draw(scene, w)
        point = sample(painter, 0, 0)
        x, y, width, height = events[0][1]
        assert x <= point[0] < x+width and y <= point[1] < y+height
        sample(painter, 0, 0)
        sample(painter, 0, 1)
        sample(painter, 1, 0)
        assert [u for u, _ in events] == ["/one", "/two", None, "/three"]
        w.send(25, 1, 1, 0, doc+" suffix")
        sample(draw(scene, w), 1, 0)
        assert len(events) == 4
        w.send(25, 1, 1, 0, doc.replace("/three", "/four"))
        sample(draw(scene, w), 1, 0)
        assert len(events) == 5 and events[-1][0] == "/four"
        assert not painter.link_motion(w, point, observe)
        assert not painter.link_motion(w, None, observe)
        assert events[5:] == [(None, None)]

        w.send(25, 1, 1, 0, "مرحبا [**src/app.rs**](/go) and [שלום](/next)")
        painter = draw(scene, w)
        for ordinal in (0, 1):
            point = sample(painter, 0, ordinal)
            x, y, width, height = events[-1][1]
            assert x <= point[0] < x+width and y <= point[1] < y+height

        w.send(25, 1, 1, 0, "[" + "alpha beta gamma delta "*10 + "](/wrap)")
        painter = draw(scene, w)
        sample(painter, 0, 0)
        node, _, layout, top = painter.links[0]
        assert layout.get_line_count() > 1
        second = layout.index_to_pos(layout.get_line_readonly(1).start_index)
        point = (node.rect[0]+2, top+(second.y+second.height/2)/Pango.SCALE)
        total = len(events)
        assert painter.link_motion(w, point, observe) and len(events) == total
        assert not painter.link_motion(w, None, observe)
        assert painter.link_motion(w, point, observe)
        assert events[-1][1][1] > top
        w.send(25, 1, 1, 0, "no links")
        assert not draw(scene, w).link_motion(w, point, observe)
        assert events[-1] == (None, None)


def detached_links(scene):
    # Each row references 256 KiB of targets. Measuring hidden rows must
    # release that space, or later copies of the same row grow taller.
    message = b"[x] "*256 + b"\\n\\n[x]: /" + b"u"*1003
    raw = snapshot(36)
    for i in range(1, 36):
        raw = raw.replace(f'"user" "Prompt {i}"'.encode(), b'"assistant" "'+message+b'"')
    with closing(Display(scene, page=raw)) as page:
        data = page.window.measured_rows()
        size, panes, slot, _, provider, count = struct.unpack_from("<6I", data)
        assert (size, panes, slot, count) == (len(data), 1, 0, 36)
        at = 24+provider
        heights = []
        for _ in range(35):
            role, height, n = struct.unpack_from("<III", data, at)
            assert role == 2 and height > 0
            heights.append(height)
            at += 12+n
        assert len(set(heights)) == 1, heights


def long_markdown(scene):
    cases = [
        "[start](a)\n\n" + "![image](foo)\n"*300 + "end",
        "# **First**\n\n" + "- [x] done\n"*40,
        "## Examples\n\n" + "> **bold** and `code`\n"*48 + "\n|A|B|\n|-|-|\n|x|y|",
        "Read [docs][x]\n\n" + "text "*1000 + "\n\n[x]: /reference",
        "~~~py\n" + "x = 1\n"*1000 + "~~~\n# Finished",
        "# " + "a "*32764 + "**go**",
    ]
    assert len(cases[-1].encode()) == 65536
    for source in cases:
        data = source.encode()
        saved = json.dumps(source, ensure_ascii=False).encode()
        raw = snapshot().replace(b'  61 1 "user"', b'  61 1 "assistant" '+saved+b' 0\n  61 2 "user"')
        with closing(Display(scene, page=raw)) as page:
            w = page.window
            handle = bind(w)
            before = w.editors()
            expected = prose_tree(w, "response-1")
            assert any(n.spans or n.links or n.heading or n.role == 7 for n in expected)
            offset = 0
            for stop in (4096, 4097, 16384, 32768, 49152, 65536):
                if offset < len(data):
                    chunk = data[offset:stop]
                    assert handle.append(w, offset, chunk)
                    offset += len(chunk)
                    if offset == 4097 and source.startswith("~~~"):
                        assert any(n.role == 7 for n in prose_tree(w, "live-reply-61"))
            assert prose_tree(w, "live-reply-61") == expected, len(data)
            assert w.editors() == before
            assert handle.clear(w)
    # The first list fits. A second list would exceed the shared tree.
    # Preserve the raw fallback, then reclaim the first list's nodes.
    with closing(Display(scene, page=snapshot())) as page:
        w = page.window
        left = bind(w)
        right = bind(w, 2, 62, OTHER)
        saved = w.editors()
        rows = b"- line\n"*800
        assert left.batch(w, rows+bytes(12), False)
        assert right.batch(w, rows+bytes(12), False)
        assert len(prose_tree(w, "live-reply-61")) == 2402
        assert body(w, 62) == rows.decode()
        assert left.clear(w)
        assert len(prose_tree(w, "live-reply-62")) == 2402
        assert w.editors() == saved and right.clear(w)
    # Leave room for the original and displayed text, but less than six
    # copies. A second expansion with thousands of pads must stay literal.
    with closing(Display(scene, page=snapshot()+b"#"+b"x"*760000+b"\n")) as page:
        w = page.window
        left = bind(w)
        right = bind(w, 2, 62, OTHER)
        data = b"**title** " + b"a "*30000
        assert left.batch(w, data+bytes(12), False)
        assert any(n.spans == ((0, 5, 7),) for n in prose_tree(w, "live-reply-61"))
        code = b"`a` "*14000
        assert right.batch(w, code+bytes(12), False)
        assert body(w, 62) == code.decode()
        # Rune trims the final paragraph space. The first pane keeps its emphasis.
        assert body(w, 61) == "title " + "a "*29999 + "a"
        assert any(n.spans == ((0, 5, 7),) for n in prose_tree(w, "live-reply-61"))
        assert left.clear(w) and right.clear(w)
    with closing(Display(scene, page=snapshot(2048))) as page:
        w = page.window
        left = bind(w)
        source = b"## Result\n\n" + b"paragraph **bold**\n\n"*120
        assert left.batch(w, source+bytes(12), False)
        for width in (1420, 470, 1600):
            w.send(16, x=width, y=760)
            assert abs(bottom(w)) < .1
            assert sum(bool(n.spans) for n in prose_tree(w, "live-reply-61")) == 120
        assert left.clear(w)
    print("preview: saved and live Markdown trees match through 64 KiB, shared node fallback and recovery")


def keyed_image_budget(scene):
    for count in (1500, 2200):
        with closing(Display(scene, page=snapshot())) as page:
            w = page.window
            handle = bind(w)
            key = "雪"*85 + "!"
            pixels = bytes([83, 21, 32, 255])
            source = b"![a](x)"*count
            assert w.markdown_image("x", 1, 1, pixels, key=key)
            assert handle.batch(w, source+bytes(12), False)
            rows = prose_tree(w, "live-reply-61")
            if count == 1500:
                assert len(rows) == 1+2*count
                assert sum(n.key == key and n.kind == 38 for n in rows) == count
            else:
                assert len(rows) == 1 and body(w) == source.decode()
            assert w.markdown_image("x", 1, 1, pixels)
            rows = prose_tree(w, "live-reply-61")
            assert len(rows) == 1+count and sum(n.kind == 38 for n in rows) == count
            assert handle.clear(w)


def custom_block_keys(scene):
    doc = "Alpha\n\nBeta\n\nGamma\n\nDelta"
    raw = snapshot().replace(b'  61 1 "user"', b'  61 1 "assistant" ' + json.dumps(doc).encode()
                             + b' 0\n  61 2 "user"')
    with closing(Display(scene, page=raw)) as page:
        w = page.window
        before = w.editors(), w.handover()
        owner = "response-1"

        def keys(name):
            return [n.key for n in prose_tree(w, name) if n.parent == 1]

        pairs = [(0, ""), (0, "ignored"), (7, "b0"), (7, "ignored"), (13, "b0"), (1, "b1")]
        w.markdown_block_keys({owner: pairs, "live-reply-61": [(0, "first")]})
        assert keys(owner) == ["b1", "b0", "b2", "b3"]
        live = bind(w)
        assert live.append(w, 0, doc.encode())
        assert keys("live-reply-61") == ["first", "b1", "b2", "b3"]
        assert keys(owner) == ["b1", "b0", "b2", "b3"]
        assert live.clear(w)
        w.markdown_block_keys({owner: [(0, "tasks")]}, replace=(1, 1, "- [ ] work"))
        events = []

        def toggle(*args):
            events.append(args)

        assert w.task_event("next", toggle)
        prefix = "雪\n\n"
        w.markdown_block_keys({owner: [(len(prefix.encode()), "tasks"), (0, "intro")]},
                              replace=(1, 1, prefix+"- [x] done"))
        assert w.task_event("space", toggle)
        assert events == [(owner, "tasks", 7, False)]
        assert keys(owner) == ["intro", "tasks"]
        assert (w.editors(), w.handover()) == before
        for bad in ([(-1, "a")], [(0, "~")], [(0, "a\tb")], [(0, "雪"*86)], [(0, "")]*8193):
            try:
                w.markdown_block_keys({owner: bad})
            except ValueError:
                continue
            raise AssertionError("accepted invalid key map")
        assert keys(owner) == ["intro", "tasks"]
        w.markdown_block_keys({})
        assert keys(owner) == ["b0", "b1"]


def keyed_images(scene):
    source = "Before.\n\n![Narrow](local.png)\n\nAfter."
    raw = snapshot().replace(b'  61 1 "user"', b'  61 1 "assistant" ' + json.dumps(source).encode()
                             + b' 0\n  61 2 "user"')
    with closing(Display(scene, page=raw)) as page:
        w = page.window
        pixels = bytes([33, 44, 55, 255]) * 7200
        w.markdown_dialect(prose_width=480, prose_center=True)
        w.markdown_margins(image=(18, 22))
        assert w.markdown_image("local.png", 120, 60, pixels, key="open-narrow")
        root, before, block, picture, after = prose_tree(w, "response-1")
        assert (block.key, block.kind, picture.key) == ("b1", 39, "open-narrow")
        assert block.rect[0] == (root.rect[2]-480)/2 and block.rect[2:] == (480, 60)
        assert picture.rect == (*block.rect[:2], 120, 60)
        assert block.rect[1] == before.rect[1]+before.rect[3]+18
        assert after.rect[1] == block.rect[1]+82
        hits = []

        def show(src, alt, node):
            hits.append((src, alt, node.key))

        assert w.task_event("next", on_image=show)
        assert w.markdown_image("local.png", 120, 60, pixels, key="open-narrow")
        assert w.task_event("space", on_image=show)
        assert hits == [("local.png", "Narrow", "open-narrow")]
        key = "雪"*85 + "!"
        assert w.markdown_image("local.png", 120, 60, pixels, key=key)
        assert not w.picture_focus and next(n for n in w.tree if n.picture).key == key
        for invalid in ("", "~", "a\tb", "a\nb", "a\0b", key+"x", 13):
            try:
                w.markdown_image("local.png", 120, 60, pixels, key=invalid)
            except ValueError:
                continue
            raise AssertionError(invalid)
        live = bind(w)
        assert live.append(w, 0, source.encode())
        assert prose_tree(w, "response-1") == prose_tree(w, "live-reply-61")
        assert w.markdown_image("local.png", 120, 60, pixels)
        assert all(n.key == "b1" and n.rect[2] == 480 for n in w.tree if n.picture)
        assert not any(n.kind == 39 for n in w.tree)
        draw(scene, w)


def image_actions(scene):
    from host import PICTURE
    source = "![](local.png)\n\n![Image preview](local.png)\n\n![Other](missing.png)"
    raw = snapshot().replace(b'  61 1 "user"', b'  61 1 "assistant" ' + json.dumps(source).encode()
                             + b' 0\n  61 2 "user"')
    with closing(Display(scene, page=raw)) as page:
        w = page.window
        pixels = bytes([12, 34, 56, 255]) * 5000
        assert w.markdown_image("local.png", 100, 50, pixels)
        hits = []

        def activate(src, alt, node):
            hits.append((src, alt, node.key))

        def action(mode, x=0, y=0):
            return w.task_event(mode, x=x, y=y, on_image=activate)

        def rings():
            return [op[0] for op in w.commands if op[1] == PICTURE and op[8]]

        first, second, missing = [n for n in w.tree if n.role == 8]
        x, y = first.rect[:2]
        assert w.cursor(x, y) is None and w.cursor(x, y, images=True) == "zoom-in"
        assert not w.task_event("down", x=x, y=y)
        assert action("next") and rings() == [first.ordinal]
        assert action("enter") and not hits
        assert action("space") and hits.pop() == ("local.png", "", first.key)
        assert action("next") and rings() == [second.ordinal]
        w.send(16, x=1400, y=1200)
        assert rings() == [w.picture_focus] and w.tree[w.picture_focus].key == second.key
        assert action("space") and hits.pop() == ("local.png", "Image preview", second.key)
        assert not action("next") and not rings()
        first, second, missing = [n for n in w.tree if n.role == 8]
        x, y = first.rect[:2]
        assert action("down", x, y) and not rings()
        assert action("up", *second.rect[:2]) and not hits
        assert action("down", x, y) and action("up", x+99, y+49)
        assert hits.pop() == ("local.png", "", first.key)
        assert not action("down", *missing.rect[:2])
        assert action("down", x, y)
        assert w.markdown_image("local.png", 100, 50, pixels)
        action("up", x, y)
        assert not hits
        assert w.markdown_image("local.png") and not w.picture_focus and not rings()


def ready_images(scene):
    from host import PICTURE
    from paint import Painter, cairo

    source = "before\n\n![Photo](local.png 'A &amp; B')\n\n![][ref]\n\n[ref]: second.png"
    raw = snapshot().replace(b'  61 1 "user"', b'  61 1 "assistant" ' + json.dumps(source).encode()
                             + b' 0\n  61 2 "user"')
    with closing(Display(scene, page=raw)) as page:
        w = page.window
        original = w.editors(), w.handover()
        assert not w.markdown_image("local.png")
        assert w.markdown_image("local.png", 160, 80, bytes([40, 80, 120, 255]) * 12800)
        assert w.markdown_image("second.png", 1, 1, bytes([200, 100, 50, 128]))
        first, second = [n for n in w.tree if n.picture]
        assert first.rect[2:] == (160, 80) and first.text == "Photo"
        assert first.picture_title == "A & B" and not second.picture_title
        x, y = first.rect[:2]
        assert w.table_motion((x+1, y+1))[1]
        assert w.table_motion(..., 499999)[1] and w.picture_help is None
        assert w.table_motion((x+2, y+2), 1)[0] and w.picture_help is first
        assert w.table_motion(None)[0] and w.picture_help is None
        assert w.table_motion((x+3, y+3))[1]
        w.table_motion(..., 499999)
        w.table_motion(None)
        w.table_motion((x+4, y+4))
        assert w.table_motion(..., 1)[1] and w.picture_help is None
        w.table_motion(None)
        assert second.text == "Image preview" and second.picture[3] == bytes([25, 50, 100, 128])
        assert [op[0] for op in w.commands if op[1] == PICTURE] == [first.ordinal, second.ordinal]
        surface = cairo.ImageSurface(cairo.FORMAT_ARGB32, 1420, 900)
        Painter(scene).draw(cairo.Context(surface), w)
        x, y = map(round, first.rect[:2])
        offset = (y + 40) * surface.get_stride() + (x + 80) * 4
        assert bytes(surface.get_data()[offset:offset + 4]) == bytes([120, 80, 40, 255])
        live = bind(w)
        assert live.append(w, 0, source.encode())
        assert sum(bool(n.picture) for n in w.tree) == 4
        assert w.markdown_image("local.png", 513, 512, bytes([9, 8, 7, 255]) * (513 * 512))
        updated = [n for n in w.tree if n.picture and n.text == "Photo"]
        assert len(updated) == 2 and all(n.picture[3][-4:] == bytes([7, 8, 9, 255]) for n in updated)
        for args in (("", 1, 1, bytes(4)), ("x", 1, 2, bytes(4)), ("x", 0, 1, b""),
                     ("x", 16385, 1, bytes(65540)), ("x", 1, 1, None)):
            try:
                w.markdown_image(*args)
            except ValueError:
                continue
            raise AssertionError("accepted invalid image")
        assert w.markdown_image("local.png") and w.markdown_image("second.png")
        assert not any(n.picture for n in w.tree)
        assert sum(n.text == "missing" for n in w.tree) == 2
        assert live.clear(w)
        assert (w.editors(), w.handover()) == original


def missing_modes(scene):
    data = (b"[before](u) ![A **B** &amp; C][a] ![](x) [after](v)\n\n"
            b"**![inline](i)**\n\n[a]: /u 'hint'")
    raw = snapshot().replace(b'  61 1 "user"', b'  61 1 "assistant" '+json.dumps(data.decode()).encode()
                             +b' 0\n  61 2 "user"')
    with closing(Display(scene, page=raw)) as page:
        w = page.window
        handle = bind(w)
        assert handle.append(w, 0, data)
        before = w.editors(), w.active, w.handover()
        for mode in ("glyph", "alt_text", "hidden", "glyph"):
            w.markdown_dialect(missing_image=mode)
            assert not w.markdown_dialect(missing_image=mode)
            rows = prose_tree(w, "live-reply-61")
            assert rows == prose_tree(w, "response-1")
            assert [n.text for n in rows if n.links] == ["before", " after"]
            assert any(n.text == "inline" and n.spans for n in rows)
            assert sum(n.rect[3] == 0 for n in rows) == 1 + (mode == "hidden")
            assert sum(n.role == 8 for n in rows) == (mode != "hidden")
            icons = [n for n in rows if n.text == "missing"]
            alts = [n for n in rows if n.text == "A B & C"]
            assert len(icons) == (mode == "glyph") and len(alts) == (mode != "hidden")
            if alts:
                assert alts[0].rect[0] == (22 if icons else 0)
                assert not alts[0].spans and not alts[0].links
            assert (w.editors(), w.active, w.handover()) == before
        assert handle.append(w, len(data), b"\n\nmore") and handle.clear(w)

    for count in (1500, 2200):
        with closing(Display(scene, page=snapshot())) as page:
            w = page.window
            handle = bind(w)
            source = b"![a](x)"*count
            assert handle.batch(w, source+bytes(12), False)
            for mode, cost in (("glyph", 3), ("alt_text", 2), ("hidden", 1), ("glyph", 3)):
                w.markdown_dialect(missing_image=mode)
                rows = prose_tree(w, "live-reply-61")
                if count*cost > 4096:
                    assert len(rows) == 1 and body(w) == source.decode()
                else:
                    assert len(rows) == 1+count*cost
            assert handle.clear(w)
    print("preview: glyph, alt text and hidden images, saved and streamed layout, node limits and recovery")


def image_budget(scene):
    # All these paragraphs fit, even though charging every opener for a
    # three-node image and a prose split would exhaust the workspace.
    cases = ((b"\\![x](u)"*1200, 0, 3), (b"!["*1500, 0, 3),
             (b"**"+b"![a](u)"*1200+b"**", 0, 3), (b"![](u)"*1200, 0, 1202),
             (b"![a](u)"*1100, 1100, 3302), (b"![a][id]"*1100+b"\n\n[id]: /dest", 1100, 3302))
    for suffix, images, count in cases:
        data = b"**go**\n\n"+suffix
        saved = json.dumps(data.decode()).encode()
        raw = snapshot().replace(b'  61 1 "user"', b'  61 1 "assistant" '+saved+b' 0\n  61 2 "user"')
        with closing(Display(scene, page=raw)) as page:
            rows = prose_tree(page.window, "response-1")
            assert len(rows) == count and sum(n.role == 8 for n in rows) == images
            assert any(n.text == "go" and n.spans == ((0, 2, 7),) for n in rows)
        with closing(Display(scene, page=snapshot())) as page:
            w = page.window
            before = w.editors()
            handle = bind(w)
            assert handle.batch(w, data+bytes(12), False)
            assert prose_tree(w, "live-reply-61") == rows
            assert w.editors() == before and handle.clear(w)

    # A failed expansion in the first pane must leave the entire budget
    # for the next pane, including space for its links and quoted nodes.
    for prefix in (b"", b"> ", b"- "):
        with closing(Display(scene, page=snapshot())) as page:
            w = page.window
            before = w.editors()
            left = bind(w)
            right = bind(w, 2, 62, OTHER)
            overflow = prefix+b"[lost](/drop) "+b"![x](u)"*2000
            assert left.batch(w, overflow+bytes(12), False)
            assert body(w) == overflow.decode()
            assert right.batch(w, b"> [ok](/keep) "+b"![y](s)"*1100+bytes(12), False)
            rows = prose_tree(w, "live-reply-62")
            assert sum(n.role == 8 for n in rows) == 1100
            assert [n.links for n in w.tree if n.links] == [((0, 2, "/keep", 0),)]
            assert left.clear(w)
            assert prose_tree(w, "live-reply-62") == rows
            assert w.editors() == before and right.clear(w)
    print("preview: resolved image rows, saved and live budgets, overflow rollback across panes")


def equations(scene):
    cases = [
        (r"$[a](url)$ $![x](src)$ $e&amp;f$ \(a*b*c\)", None),
        ("$$a*b*c$$", "a*b*c"),
        ("$$\n=\n- x\n> y\n$$", "=\n- x\n> y"),
        ("\\[\r\n\\int_0^1 x\\,dx\r\n\\]\t", r"\int_0^1 x\,dx"),
        ("> $\n> x_1\n> $", "x_1"),
        ("$$\nx\n\n$$", None),
        ("$$x$$ and $$y$$", None),
    ]
    for body, equation in cases:
        source = "**go**\n\n" + body
        saved = json.dumps(source).encode()
        raw = snapshot().replace(b'  61 1 "user"', b'  61 1 "assistant" '+saved+b' 0\n  61 2 "user"')
        with closing(Display(scene, page=raw)) as page:
            w = page.window
            handle = bind(w)
            expected = prose_tree(w, "response-1")
            assert sum(n.role == 7 for n in expected) == int(equation is not None), body
            texts = [n.text for n in expected if n.text]
            if equation is not None:
                assert texts == ["go", equation], texts
            elif "\n" not in body:
                assert texts == ["go", body] and not any(n.links for n in expected), texts
            for offset, byte in enumerate(source.encode()):
                assert handle.append(w, offset, bytes([byte]))
            assert prose_tree(w, "live-reply-61") == expected, body
            assert handle.clear(w)
    print("preview: saved equations and bytewise streams including quotes and CRLF")


def list_blocks(scene):
    for source, texts, count in (
        ("- Title\n  ===\n  ***\n  body\n- Next\n  ---", ["•", "Title", "body", "•", "Next"], 0),
        ("- root\n  - Nested\n    ---\n  ___\n  outer", ["•", "root", "•", "Nested", "outer"], 0),
        ("> - Quoted\n>   ===\n>   * * *\n>   tail", ["•", "Quoted", "tail"], 0),
        ("- [id]: /foo\n  ---\n- [id]: /bar\n  ===", ["•", "•", "==="], 0),
        ("-\t\t[x] *raw*\n\t\t- x\n- end", ["•", "  [x] *raw*\n  - x", "•", "end"], 1),
        ("- \t  \tkeep\n- next", ["•", "\tkeep", "•", "next"], 1),
        ("- go\n   ~~~\n\t\tx\n  ~~~", ["•", "go", " \tx"], 1),
        ("> -\t~~~\n> \tx\n> \t~~~", ["•", "x"], 1),
        ("> \t> -\t~~~\n> \t> \tx\n> \t> \t~~~", ["•", "x"], 1),
        (">\t- item\n>\t  ~~~\n>\t  x\n>\t  ~~~", ["•", "item", "x"], 1),
        ("> \t~~~\n> \tx\n> \t~~~", ["x"], 1),
        ("  ~~~\n\t\tx\n  ~~~", ["  \tx"], 1),
        ("-       [x] **raw**\n      - literal\n- end", ["•", "  [x] **raw**\n- literal", "•", "end"], 1),
        ("- first\n\n  **second**\n  ~~~py\n  - x\n  > y\n  ~~~\n  after\n- next",
         ["•", "first", "second", "- x\n> y", "after", "•", "next"], 1),
        ("9. ~~~\r\n   [a](url)\r\n   ~~~\r\n2. **ten**", ["9.", "[a](url)", "10.", "ten"], 1),
        ("- root\n  - inner\n    ~~~\n    x\n    ~~~\n\n  outer\n- end",
         ["•", "root", "•", "inner", "x", "outer", "•", "end"], 1),
        ("- a\n\n      beta\n        gamma\n\n  c\n- end", ["•", "a", "beta\n  gamma", "c", "•", "end"], 1),
        ("- [x] done\n  ## More\n  text\n- next", ["done", "More", "text", "•", "next"], 0),
        ("- ~~~\n  raw\n- next", ["•", "raw", "•", "next"], 1),
        ("- t\n  ~~~\n  [x]: url\n  ~~~\n- [x]", ["•", "t", "[x]: url", "•", "[x]"], 1),
        ("> - a\n>   ~~~\n>   x\n>   ~~~\n> - b", ["•", "a", "x", "•", "b"], 1),
    ):
        saved = json.dumps(source).encode()
        raw = snapshot().replace(b'  61 1 "user"', b'  61 1 "assistant" '+saved+b' 0\n  61 2 "user"')
        with closing(Display(scene, page=raw)) as page:
            w = page.window
            handle = bind(w)
            expected = prose_tree(w, "response-1")
            assert [n.text for n in expected if n.text] == texts, source
            assert sum(n.kind == 17 for n in expected) == int("•" in texts or "9." in texts)
            assert sum(n.role == 7 for n in expected) == count
            assert not any(n.links for n in expected)
            assert all(n.rect[3] == expected[n.parent-1].rect[3] for n in expected if n.kind == 19)
            if "Title" in texts:
                assert [(n.heading, n.text) for n in expected if n.heading] == [(1, "Title"), (2, "Next")]
            if "Nested" in texts:
                assert any(n.heading == 2 and n.text == "Nested" for n in expected)
                assert [n.rect[0] for n in expected if n.text in ("root", "Nested", "outer")] == [32, 64, 32]
            if "Quoted" in texts:
                assert any(n.heading == 1 and n.text == "Quoted" for n in expected)
            if any(t in texts for t in ("Title", "Nested", "Quoted", "===")):
                rule, = [n for n in expected if n.kind == 10]
                assert rule.rect[3] == .5 and rule.rect[2] > 0
            if "inner" in texts and "outer" in texts:
                assert [n.rect[0] for n in expected if n.text in ("root", "inner", "outer")] == [32, 64, 32]
            if "More" in texts:
                assert any(n.heading == 2 and n.text == "More" for n in expected)
                assert sum(n.kind == 21 for n in expected) == 1
            for offset, byte in enumerate(source.encode()):
                assert handle.append(w, offset, bytes([byte]))
            assert prose_tree(w, "live-reply-61") == expected, source
            assert handle.clear(w)
    print("preview: list blocks in saved and bytewise replies")


def item_tables(scene):
    for source, left, values, kinds in (
        ("- a|b\n  :-:|-:\n  **x**|y\\|z\n- next", [32], ["a", "b", "x", "y|z"], [28, 29]*2),
        ("- root\n  - a|b\n    -|-\n    c|d\n\n  after", [64], list("abcd"), [27]*4),
        ("> - a|b\n>   -|-\n>   only", [46], ["a", "b", "only", ""], [27]*4),
        ("1. intro\n\n   a|b\n   -|-\n   c|d\n\n   e|f\n   -:|:-:", [32, 32],
         list("abcdef"), [27]*4+[29, 28]),
        ("-\n  a|b\n  -|-\noutside", [32], ["a", "b"], [27]*2),
    ):
        saved = json.dumps(source).encode()
        raw = snapshot().replace(b'  61 1 "user"', b'  61 1 "assistant" '+saved+b' 0\n  61 2 "user"')
        with closing(Display(scene, page=raw)) as page:
            w = page.window
            handle = bind(w)
            expected = prose_tree(w, "response-1")
            assert [n.rect[0] for n in expected if n.kind == 24] == left, source
            cells = [n for n in expected if 27 <= n.kind <= 29]
            assert [n.text for n in cells] == values, source
            assert [n.kind for n in cells] == kinds, source
            if "after" in source:
                assert next(n.rect[0] for n in expected if n.text == "after") == 32
            if "outside" in source:
                assert next(n.rect[0] for n in expected if n.text == "outside") == 0
            if "**x**" in source:
                assert cells[2].spans and cells[2].rect[::2] == cells[0].rect[::2]
            for offset, byte in enumerate(source.encode()):
                assert handle.append(w, offset, bytes([byte]))
            assert prose_tree(w, "live-reply-61") == expected, source
            draw(scene, w)
            assert handle.clear(w)
    with closing(Display(scene, page=snapshot())) as page:
        w = page.window
        handle = bind(w)
        # Short rows expand to 128 cells. Reserve the expanded tree first.
        head = b"- " + b"a|"*128 + b"\n  " + b"-|"*128 + b"\n"
        large = head + b"  x\n"*16
        assert handle.append(w, 0, head)
        assert sum(n.kind == 27 for n in w.tree) == 128
        assert handle.append(w, len(head), large[len(head):])
        assert body(w) == large.decode() and not any(n.kind == 24 for n in w.tree)
        assert handle.clear(w)
    print("preview: list tables, nesting, row boundaries, bytewise replay and node budget")


def item_quotes(scene):
    for source, frames, text in (
        ("- >\t\tcode", [32], ["code"]),
        ("1. >\t\tcode", [32], ["   code"]),
        (">> - <pre>\r\n>>       ~~~\r> > |-|-|\r\n", [0, 14], []),
        ("- before\n  <pre>\n  > hide\n  </pre>\n  after", [], ["before", "after"]),
        ("- <widget>\n  hidden\n\n  visible", [], ["visible"]),
        ("> - <pre>\n>> outside\n> - tail", [0, 14], ["outside", "tail"]),
        ("- > - <div>\n  >   > hidden\n  > - visible", [32], ["visible"]),
        ("> - <pre>\n>   >> hidden\n>   </pre>\n>   after\n> - next", [0], ["after", "next"]),
        (">     code\n>\r> - x\n> tail", [0], ["code", "tail"]),
        ("- > - > **deep**", [32, 78], ["deep"]),
        ("- > - > - > go\n- end", [32, 78, 124], ["go", "end"]),
        ("> - > - > a", [0, 46, 92], ["a"]),
        ("- > - > x\n  > - y\n- z", [32, 78], ["x", "y", "z"]),
        ("- > - > # Header\n  >   > body", [32, 78], ["Header", "body"]),
        ("- > - > a|b\n  >   > -|-\n  >   > c|d", [32, 78], list("abcd")),
        ("- > - > ~~~\n  >   > > raw\n  >   > ~~~", [32, 78], ["> raw"]),
        ("- > - > a\n  >   >> b\n  >   >\n  >   > c", [32, 78, 92], ["a", "b", "c"]),
        ("1. > 2. > **b**\r\n   >    > tail", [32, 78], ["b tail"]),
        ("- > - > [id]: /inner\n\n[id]", [32, 78], ["id"]),
        ("- > one\n  > two\n- next", [32], ["one two", "next"]),
        ("- intro\n  > quote\n  lazy\n- next", [32], ["intro", "quote lazy", "next"]),
        ("- > # Heading\n  body\n- next", [32], ["Heading", "body", "next"]),
        ("- > a\n  >> b\n  >\n  > c", [32, 46], ["a", "b", "c"]),
        ("- > ~~~\n  > > literal\n  > ~~~\n- end", [32], ["> literal", "end"]),
        ("> - > first\n>   > second\n> - next", [0, 46], ["first second", "next"]),
        ("- > a|b\n  > -|-\n  > c|d", [32], list("abcd")),
        ("- > - first\n  > - second\n- next", [32], ["first", "second", "next"]),
        ("- parent\n  - > child\n    > line\n- next", [64], ["parent", "child line", "next"]),
        ("1. > one\n\n   > two", [32, 32], ["one", "two"]),
    ):
        saved = json.dumps(source).encode()
        raw = snapshot().replace(b'  61 1 "user"', b'  61 1 "assistant" '+saved+b' 0\n  61 2 "user"')
        with closing(Display(scene, page=raw)) as page:
            w = page.window
            handle = bind(w)
            expected = prose_tree(w, "response-1")
            assert [n.rect[0] for n in expected if n.kind == 23] == frames, source
            assert [n.text for n in expected if n.text and n.kind != 19] == text, source
            if "Heading" in source:
                assert next(n.rect[0] for n in expected if n.text == "body") == 32
            for offset, byte in enumerate(source.encode()):
                assert handle.append(w, offset, bytes([byte]))
            assert prose_tree(w, "live-reply-61") == expected, source
            draw(scene, w)
            assert handle.clear(w)
    with closing(Display(scene, page=snapshot())) as page:
        w = page.window
        handle = bind(w)
        large = b"- "+b">"*5000+b" text"
        assert handle.append(w, 0, large)
        assert body(w) == large.decode() and not any(n.kind == 23 for n in w.tree)
        assert handle.clear(w)
    print("preview: quoted list blocks, nesting, bytewise replay and node budget")


def dialect_scene(raw, options):
    keys = " ".join(options)
    modes = ("glyph", "alt_text", "hidden")
    values = " ".join(str(modes.index(v) if k == "missing_image" else int(v)) for k, v in options.items())
    return raw + f"table markdown_dialect {{\n{keys}\n{values}\n}}\n".encode()


def dialect_history(scene, options):
    head = snapshot(panes=4).split(b'  61 1 "user"')[0]
    rows = [f'  {60+p} {100*p+i} "assistant" "**row {i}** ![picture](x) <tag>\\nnext\\nmore" 0\n'
            for p in range(1, 5) for i in range(40)]
    raw = head + "".join(rows).encode() + b"}\n"
    with connect(scene, preview=raw) as w:
        w.send(17, 1, 400, 275)
        old = w.measured_rows()
        assert old and w.markdown_dialect(table_column_rules=0xffcc3380)
        assert w.measured_rows() == old
        assert w.markdown_dialect(stream_tables=True)
        assert w.measured_rows() == old
        assert w.markdown_dialect(**options)
        state, changed = w.handover(), w.measured_rows()
        assert changed and changed != old
        for body, saved in ((raw, changed), (dialect_scene(raw, options), old),
                            (dialect_scene(raw, options), changed)):
            with connect(scene, preview=body, state=state, measured=saved) as warm, \
                    connect(scene, preview=body, state=state) as cold:
                assert warm.tree == cold.tree and warm.scroll == cold.scroll
                assert warm.measured_rows() == cold.measured_rows()
                if body != raw:
                    assert changed == cold.measured_rows()


def live_dialect(scene):
    source = ('**go** https://a.test `http://[::1]:3000/api` [outer `https://inner.test`](dest)'
              '\nline <tag> $a*b*c$word\n\n<div>\nsettled\n</div>\n\n![diagram](u)\n\nTail <two> line 1\n')
    raw = snapshot().replace(b'  61 1 "user"', b'  61 1 "assistant" '+json.dumps(source).encode()
                             +b' 0\n  61 2 "user"')
    with closing(Display(scene, page=raw)) as page:
        w = page.window
        handle = bind(w)
        data = source.encode()
        assert handle.append(w, 0, data)
        before = w.editors(), w.active, w.handover()
        for mask in range(96):
            options = dict(html_as_text=bool(mask&1), hard_breaks=bool(mask&2),
                           autolink=not mask&4, autolink_code=bool(mask&8),
                           math_allow_suffix=bool(mask&16),
                           missing_image=("glyph", "alt_text", "hidden")[mask//32])
            assert w.markdown_dialect(**options) == (mask != 0)
            assert not w.markdown_dialect(**options)
            assert (w.editors(), w.active, w.handover()) == before
            live = prose_tree(w, "live-reply-61")
            row = next(n for n in live if n.text)
            assert ("<tag>" in row.text) == options["html_as_text"]
            assert ("\nline" in row.text) == options["hard_breaks"]
            assert ("$a*b*c$word" in row.text) == options["math_allow_suffix"]
            links = [(3, 17, "https://a.test", 0)] if options["autolink"] else []
            if options["autolink_code"]:
                links.append((24, 45, "http://[::1]:3000/api", 0))
            assert row.links == tuple(links + [(52, 82, "dest", 0)])
            assert any(n.text == "missing" for n in live) == (mask < 32)
            assert any(n.text == "diagram" for n in live) == (mask < 64)
            scene_options = options.copy()
            if mask < 32:
                del scene_options["missing_image"]
            with closing(Display(scene, page=dialect_scene(raw, scene_options))) as cold:
                other = cold.window
                assert bind(other).append(other, 0, data)
                assert live == prose_tree(other, "live-reply-61")
                assert prose_tree(w, "response-1") == prose_tree(other, "response-1")
        for args in ((96, 0, 0), (127, 0, 0), (224, 0, 0), (255, 0, 0), (352, 0, 0), (511, 0, 0), (2047, 0, 0), (4095, 0, 0), (32768, 0, 0), (4096, 1, 0), (0, 1, 0), (0, 0, 1)):
            w.request(114, *args, "")
            assert w.task.stdout.read(4) == bytes(4)
        assert not w.markdown_dialect(**options)
        tail = b"Tail <three> line 2\n"
        assert handle.append(w, len(data), tail)
        assert any("<three>" in n.text for n in prose_tree(w, "live-reply-61"))
        assert w.markdown_dialect()
        assert handle.append(w, len(data)+len(tail), b"more\n")
        assert any("line 2 more" in n.text for n in prose_tree(w, "live-reply-61"))
        assert handle.clear(w)
    dialect_history(scene, options)


def html_text(scene):
    # Rune html_as_text_tests. Styles and links use displayed UTF-8 offsets.
    attr = 'a <t title="&amp; `xx` $x$ *ab* [x](dest)">雪'
    cases = [
        ("Replace <name> with **it**.", ["Replace <name> with it."], [(20, 22, 7)], []),
        ("a *<x>* and ~~<y>~~", ["a <x> and <y>"], [(2, 5, 17), (10, 13, 33)], []),
        ("**<雪>**", ["<雪>"], [(0, 5, 7)], []),
        ("[click <here>](/url)", ["click <here>"], [], [(0, 12, "/url", 0)]),
        (attr, [attr], [], []),
        ("![<alt>](pic.png)", ["missing", "<alt>"], [], []),
        ("# Title <v2>", ["Title <v2>"], [], []),
        ("- [ ] task <v>\n- [~] active <x>", ["task <v>", "active <x>"], [], []),
        ("| a | <x> |\n|---|---|\n| **<z>** | y |", ["a", "<x>", "<z>", "y"], [(0, 3, 7)], []),
        ("<pre>\r\n **hi**\n\n[x](u)\r\n</pre>\n\nafter", ["<pre>\n **hi**\n\n[x](u)\n</pre>", "after"], [], []),
        ("> - intro\n>     <div>\n>   x\n>   </div>", ["•", "intro", "  <div>\nx\n</div>"], [], []),
        ("  <!--\na\n\nb\n-->\u2003", ["  <!--\na\n\nb\n-->"], [], []),
        ("<name>\n\nafter", ["<name>", "after"], [], []),
        ("<div>\nhttps://x.test\n</div>", ["<div>\nhttps://x.test\n</div>"], [], [(6, 20, "https://x.test", 0)]),
        ("Visit <https://example.com>.", ["Visit https://example.com."], [], [(6, 25, "https://example.com", 0)]),
    ]
    for source, texts, styles, links in cases:
        html_replay(scene, source, texts, styles, links)
    for hard, br in enumerate((" ", "\n")):
        for prefix, pad in (("", ""), ("> ", "> "), ("- ", "  ")):
            src = prefix+'hello <span\r\n'+pad+'class="a">x</span>\n'+pad+'end'
            expected = (["•"] if prefix == "- " else []) + ['hello <span'+br+'class="a">x</span>'+br+'end']
            html_replay(scene, src, expected, [], [], hard=hard)
        html_replay(scene, "a <tag>\nb\n\n<div>\nbody", ["a "+br+"b" if hard else "a  b"],
                    [], [], enabled=0, hard=hard)
    print("preview: HTML dialect, literal spans, line breaks, lists, links and bytewise replay")


def html_replay(scene, source, texts, styles, links, *, enabled=1, hard=0):
    saved = json.dumps(source).encode()
    raw = snapshot().replace(b'  61 1 "user"', b'  61 1 "assistant" '+saved+b' 0\n  61 2 "user"')
    raw += f"table markdown_dialect {{\nhtml_as_text hard_breaks\n{enabled} {hard}\n}}\n".encode()
    with closing(Display(scene, page=raw)) as page:
        w = page.window
        handle = bind(w)
        expected = prose_tree(w, "response-1")
        assert [n.text for n in expected if n.text] == texts, (source, [n.text for n in expected])
        assert [span for n in expected for span in n.spans] == styles, source
        assert [link for n in expected for link in n.links] == links, source
        for n in expected:
            if n.text and "\n" in n.text:
                assert n.rect[3] >= 22*(1+n.text.count("\n")), source
        for offset, byte in enumerate(source.encode()):
            assert handle.append(w, offset, bytes([byte]))
        assert prose_tree(w, "live-reply-61") == expected, source
        assert handle.clear(w)


def diff_contrast(scene):
    from host import BOX, RGBA_FILL, RGBA_TEXT, TEXT
    doc = "~~~diff\n@@\n+one\n-two\n context\n~~~"
    colors = dict(text=0, hunk=0, added_text=0, removed_text=0, added=0xffffff80, removed=0xff000080)

    def samples(w):
        fills, inks = [], []
        for i, verb, slot, _, b, _, _, e, f in w.commands:
            n = w.tree[i]
            if n.role == 0 and n.kind in (32, 33) and verb in (BOX, RGBA_FILL):
                assert verb == BOX or f == 255
                fills.append(e if verb == RGBA_FILL else w.palette[slot])
            if n.role == 2 and 30 <= w.tree[n.parent].kind <= 33 and verb in (TEXT, RGBA_TEXT):
                assert verb == TEXT or b & 255 == 255
                inks.append((b & 0xffffffff) >> 8 if verb == RGBA_TEXT else w.palette[slot])
        return fills, inks

    # Rune 6310d14246e7, black surface, translucent white and red row fills.
    expected = ([0xbcbcbc, 0xbc0000], [0x757575, 0x4c4c4c, 0xf6cbc4, 0x757575])
    with closing(Display(scene, page=snapshot())) as page:
        w = page.window
        live = bind(w)
        assert not w.diff_style()
        assert w.code_colors(fill=0)
        assert w.diff_style(**colors)
        for i, b in enumerate(doc.encode()):
            assert live.append(w, i, bytes([b]))
        assert samples(w) == expected
        draw(scene, w)
        original = list(w.tree)
        assert not w.diff_style(**colors)
        assert w.diff_style(**dict.fromkeys(colors, 0), increased=True)
        assert samples(w) == ([0, 0], [0x969696]*4)
        assert w.diff_style() and w.tree == original
        for invalid in (dict(text=-1), dict(hunk=1 << 32), dict(added=True), dict(increased=1)):
            try:
                w.diff_style(**invalid)
            except ValueError:
                continue
            raise AssertionError(invalid)

    raw = snapshot().replace(b'  61 1 "user" "Prompt 1"', b'  61 1 "assistant" '+json.dumps(doc).encode())
    styled = raw + b"table markdown_code_colors {\nfill border\n0 -1\n}\n"
    styled += b"table markdown_diff {\ntext hunk added_text removed_text added removed increased\n"
    styled += " ".join(map(str, colors.values())).encode()+b" 0\n}\n"
    with connect(scene, preview=styled) as w:
        assert samples(w) == expected and not w.diff_style(**colors)
        before = w.measured_rows()
        assert w.diff_style(increased=True) and before == w.measured_rows()
        assert w.diff_style(**colors) and samples(w) == expected


def diff_blocks(scene):
    from host import BOX, TEXT
    lines = ["diff a/x b/x", "index 123..abc", "--- a/x", "+++ b/x", "@@ -1 +1 @@",
             " keep", "-old", "+new 雪", "", "+++", "---", " +context", "+[x](url)"]
    styles = [31]*5 + [30, 33, 32, 30, 32, 33, 30, 32]
    for prefix, pad, tag in (("", "", "DiFf,example"), ("- ", "  ", "PaTCH"),
                             ("> ", "> ", "d&#105;ff"), ("- > ", "  > ", "diff")):
        source = prefix+"~~~"+tag+"\r\n"+"".join(pad+line+"\r\n" for line in lines)+pad+"~~~"
        saved = json.dumps(source, ensure_ascii=False).encode()
        raw = snapshot().replace(b'  61 1 "user"', b'  61 1 "assistant" '+saved+b' 0\n  61 2 "user"')
        with closing(Display(scene, page=raw)) as page:
            w = page.window
            handle = bind(w)
            expected = prose_tree(w, "response-1")
            card, = [n for n in expected if n.role == 7]
            assert card.kind == 35
            rows = [n for n in expected if n.role == 0 and 30 <= n.kind <= 33]
            assert [n.kind for n in rows] == styles, (prefix, rows)
            assert [n.key for n in rows] == [f"l{i}" for i in range(len(lines))]
            for i, row in enumerate(rows):
                child = expected[expected.index(row)+1]
                assert child.text == (lines[i] or " ") and child.wrap and not child.links and not child.spans
                assert row.rect[2] == card.rect[2]-2 and child.rect[0] == row.rect[0]+12
                assert row.rect[3] == child.rect[3] >= 20
            for index, node in enumerate(w.tree):
                if node.role == 0 and 30 <= node.kind <= 33:
                    fills = [ink for j, verb, ink, *_ in w.commands if j == index and verb == BOX]
                    assert fills == {32: [8], 33: [9]}.get(node.kind, [])
                    inks = [ink for j, verb, ink, *_ in w.commands if j == index+1 and verb == TEXT]
                    assert inks == [4 if node.kind == 31 else 3]
            data = source.encode()
            for offset in range(0, len(data)-3, 7):
                assert handle.append(w, offset, data[offset:min(offset+7, len(data)-3)])
            assert any(n.kind == 34 for n in prose_tree(w, "live-reply-61"))
            assert handle.append(w, len(data)-3, b"~~~")
            assert prose_tree(w, "live-reply-61") == expected
            draw(scene, w)
            assert handle.clear(w)
    for data in (b"~~~diff\n~~~", b"~~~patch\n+one\n\n~~~", b"~~~diff\n+"+b"word "*160):
        with closing(Display(scene, page=snapshot())) as page:
            w = page.window
            handle = bind(w)
            assert handle.batch(w, data+bytes(12), False)
            cells = [n for n in prose_tree(w, "live-reply-61") if n.role == 2]
            if len(data) > 100:
                assert len(cells) == 1 and cells[0].rect[3] > 20
            else:
                assert [n.text for n in cells] == ([" "] if b"diff" in data else ["+one", " "])
            assert handle.clear(w)
    with closing(Display(scene, page=snapshot())) as page:
        w = page.window
        handle = bind(w)
        before = w.editors()
        large = b"~~~diff\n"+b"+x\n"*3000+b"~~~"
        assert handle.batch(w, large+bytes(12), False)
        assert body(w) == large.decode() and not any(n.role == 7 for n in w.tree)
        assert handle.clear(w) and w.editors() == before
    print("preview: diff headers, tint, wrapping, list and quote rows, open fences and budget fallback")


def syntax_blocks(scene):
    from gi.repository import Pango
    from paint import style_ranges

    first = "let π = 42;"
    second = 'let s = "😀雪";'
    lines = first+"\n"+second
    source = "~~~Ru&#115;T,example\r\n"+lines.replace("\n", "\r\n")+"\r\n~~~"
    saved = json.dumps(source, ensure_ascii=False).encode()
    raw = snapshot().replace(b'  61 1 "user"', b'  61 1 "assistant" '+saved+b' 0\n  61 2 "user"')
    with closing(Display(scene, page=raw)) as page:
        w = page.window
        handle = bind(w)
        expected = prose_tree(w, "response-1")
        node, = [n for n in expected if n.role == 2]
        assert node.kind == 36 and node.text == lines
        assert node.spans == ((0, 4, 64), (4, 7, 79), (7, 9, 76), (9, 11, 66), (11, 12, 71),
                              (13, 17, 64), (17, 19, 79), (19, 21, 76), (21, 30, 65), (30, 31, 71))
        attrs = Pango.AttrList()
        style_ranges(attrs, node.spans, 0, 0, w.code_size, w.palette[10:])
        actual = [(a.start_index, a.end_index) for a in attrs.get_attributes()
                  if a.klass.type == Pango.AttrType.FOREGROUND]
        assert actual == [(a, b) for a, b, _ in node.spans]
        offset = 0
        for chunk, count in (("~~~rs\n"+first, 0), ("\n"+second, 5), ("\n", 10), ("~~~", 10)):
            assert handle.append(w, offset, chunk.encode())
            offset += len(chunk.encode())
            live, = [n for n in prose_tree(w, "live-reply-61") if n.role == 2]
            assert live.spans == node.spans[:count]
            if count:
                assert live.rect == node.rect
        assert prose_tree(w, "live-reply-61") == expected
        draw(scene, w)
        assert handle.clear(w)
    with closing(Display(scene, page=snapshot())) as page:
        w = page.window
        handle = bind(w)
        plain = ("~~~text\n"+lines+"\n~~~").encode()
        assert handle.append(w, 0, plain)
        live, = [n for n in prose_tree(w, "live-reply-61") if n.role == 2]
        assert not live.spans and live.rect == node.rect
        assert handle.clear(w)
    print("preview: saved and streaming syntax, UTF-8 spans, line completion and plain geometry")


def fallback_syntax(scene):
    lines = ["fn π() = 42;", "/* doc /* inner */", "more */", 'let x = r#"😀', '雪"#;']
    source = "~~~MoJo,example\r\n"+"\r\n".join(lines)+"\r\n~~~"
    saved = json.dumps(source, ensure_ascii=False).encode()
    raw = snapshot().replace(b'  61 1 "user"', b'  61 1 "assistant" '+saved+b' 0\n  61 2 "user"')
    with closing(Display(scene, page=raw)) as page:
        w = page.window
        expected = prose_tree(w, "response-1")
        node, = [n for n in expected if n.role == 2]
        assert node.kind == 36 and node.text == "\n".join(lines)
        spans = [(node.text.encode()[a:b].decode(), style) for a, b, style in node.spans]
        assert spans == [("fn", 64), ("π", 69), ("()", 71), ("=", 76), ("42", 66), (";", 71),
                         (lines[1], 67), (lines[2], 67), ("let", 64), ("=", 76),
                         ('r#"😀', 65), ('雪"#', 65), (";", 71)], spans
    # Keep the saved example out of the live window so the growing fence
    # exercises the retained line state on every successive append.
    with closing(Display(scene, page=snapshot())) as page:
        w = page.window
        handle = bind(w)
        offset = 0
        for i, line in enumerate(lines):
            chunk = (("~~~unknown-tag\n" if i == 0 else "\n")+line).encode()
            assert handle.append(w, offset, chunk)
            offset += len(chunk)
            live, = [n for n in prose_tree(w, "live-reply-61") if n.role == 2]
            limit = len("\n".join(lines[:i]).encode())
            assert live.spans == tuple(span for span in node.spans if span[1] <= limit)
        assert handle.append(w, offset, b"\n~~~")
        assert prose_tree(w, "live-reply-61") == expected
        draw(scene, w)
        assert handle.clear(w)
    print("preview: unknown tags, nested comments, raw strings and completed streaming lines")


def inline_code_colors(scene):
    import cairo
    from paint import style_ranges, Pango, PangoCairo

    def painted(fg, bg):
        surface = cairo.ImageSurface(cairo.FORMAT_ARGB32, 120, 40)
        ctx = cairo.Context(surface)
        layout = PangoCairo.create_layout(ctx)
        layout.set_text("abc", -1)
        attrs = Pango.AttrList()
        style_ranges(attrs, ((0, 3, 8),), 0, 0, 12902, inline_inks=(fg, bg))
        layout.set_attributes(attrs)
        PangoCairo.show_layout(ctx, layout)
        surface.flush()
        return any(bytes(surface.get_data()))

    assert not painted(0xabcdef00, 0)
    assert painted(255, 0) and painted(0, 255)
    doc = "`abc` `Ctrl+P`\n\n[`abc`](/a)\n\n`https://a.test`"
    colors = dict(inline_text=0, inline_bg=0x12345678)

    def inspect(w):
        nodes = [n for n in w.tree if any(f % 16 in (8, 9, 10) for _, _, f in n.spans)]
        assert [n.inline_inks for n in nodes] == [(0, 0x12345678), (None, None), (0, 0x12345678)]
        assert nodes[0].shortcuts and nodes[1].links
        assert not w.code_inks(**colors)
        draw(scene, w)
        before = w.measured_rows()
        assert w.code_inks() and before == w.measured_rows()
        assert all(n.inline_inks == (None, None) for n in w.tree)

    with closing(Display(scene, page=snapshot())) as page:
        w = page.window
        live = bind(w)
        assert live.append(w, 0, doc.encode())
        assert w.code_inks(**colors)
        for bad in (True, -1, 1 << 32):
            try:
                w.code_inks(inline_text=bad)
            except ValueError:
                continue
            raise AssertionError(bad)
        w.markdown_dialect(autolink_code=True)
        painter = draw(scene, w)
        node, _, layout, _ = painter.links[-1]
        assert node.links[0][2] == "https://a.test"
        assert not any(a.klass.type == Pango.AttrType.UNDERLINE for a in layout.get_attributes().get_attributes())
        painter.hover_node, painter.hover_index = node, 0
        surface = cairo.ImageSurface(cairo.FORMAT_ARGB32, 1200, 900)
        painter.draw(cairo.Context(surface), w)
        attrs = painter.links[-1][2].get_attributes().get_attributes()
        assert any(a.klass.type == Pango.AttrType.UNDERLINE for a in attrs)
        assert any(a.klass.type == Pango.AttrType.FOREGROUND_ALPHA and a.as_int().value == 65535 for a in attrs)
        inspect(w)

    raw = snapshot(40).replace(b'  61 40 "user" "Prompt 40"', b'  61 40 "assistant" '+json.dumps(doc).encode())
    raw += b"table markdown_code_inks {\ntext plain shell_fill shell_border shell_text inline_text inline_bg\n"
    raw += b"-1 -1 -1 -1 -1 0 305419896\n}\n"
    with connect(scene, preview=raw) as w:
        inspect(w)


def code_inks(scene):
    from host import RGBA_TEXT, TASK_PAINT
    doc = ('~~~BaSH,run\necho "hi" # test\n~~~\n\n~~~text\nplain\n~~~\n\n'
           '~~~rust\nfn main() {}\n~~~\n\n~~~diff\n+same\n~~~')
    colors = dict(text=0xf0123456, plain=0, shell=(0, 0xffffffff, 0x804015ab))

    def inspect(w):
        nodes = [n for n in w.tree if n.role == 7]
        assert len(nodes) == 4
        assert [(o[7], o[8] & 255) for o in w.commands if o[1] == TASK_PAINT
                and o[0] == nodes[0].ordinal] == [(0, 0), (0xffffff, 255)]
        runs = [(w.tree[o[0]], o[4] & 0xffffffff) for o in w.commands if o[1] == RGBA_TEXT]
        assert [color for _, color in runs] == [0x804015ab, 0, 0xf0123456]
        assert not runs[0][0].spans and runs[2][0].spans
        draw(scene, w)

    with closing(Display(scene, page=snapshot())) as page:
        w = page.window
        live = bind(w)
        assert not w.code_inks()
        assert w.code_inks(**colors)
        for i, b in enumerate(doc.encode()):
            assert live.append(w, i, bytes([b]))
        inspect(w)
        assert not w.code_inks(**colors)
        assert w.code_inks()
        assert next(n for n in w.tree if n.text.startswith("echo")).spans
        assert not any(o[1] == RGBA_TEXT for o in w.commands)
        for invalid in ((0, 1), (1, None, 2), (0, 0, -1), (0, 0, 1 << 32), True):
            try:
                w.code_inks(shell=invalid)
            except ValueError:
                continue
            raise AssertionError(invalid)

    raw = snapshot().replace(b'  61 1 "user" "Prompt 1"', b'  61 1 "assistant" '+json.dumps(doc).encode())
    values = (colors["text"], colors["plain"], *colors["shell"])
    styled = raw + b"table markdown_code_inks {\ntext plain shell_fill shell_border shell_text\n"
    styled += " ".join(map(str, values)).encode()+b"\n}\n"
    with connect(scene, preview=styled) as w:
        assert not w.code_inks(**colors)
        inspect(w)
        before = w.measured_rows()
        assert w.code_inks() and before == w.measured_rows()
        assert w.code_inks(**colors) and before == w.measured_rows()
        inspect(w)


def code_colors(scene):
    from host import BOX, TASK_PAINT

    def paints(w):
        return [(v, ink, e, f) for i, v, ink, _, _, _, _, e, f in w.commands
                if w.tree[i].role == 7 and v in (BOX, TASK_PAINT)]

    doc = "~~~\nplain\n~~~\n\n~~~diff\n+one\n-two\n~~~"
    with closing(Display(scene, page=snapshot())) as page:
        w = page.window
        assert bind(w).append(w, 0, doc.encode())
        tree, original = list(w.tree), paints(w)
        assert len(original) == 4 and not w.code_colors()
        assert w.code_colors(fill=0)
        assert paints(w) == [(TASK_PAINT, 0, 0, 768*1024), (BOX, 5, 352, 1)]*2
        assert w.code_colors(border=0xffffffff)
        assert paints(w) == [(BOX, 2, 384, 0), (TASK_PAINT, 0, 0xffffff, 704*1024+511)]*2
        assert w.code_colors(fill=0x31415980, border=0)
        assert not w.code_colors(fill=0x31415980, border=0)
        expected = [(TASK_PAINT, 0, 0x314159, 768*1024+128), (TASK_PAINT, 0, 0, 704*1024+256)]*2
        assert paints(w) == expected and w.tree == tree
        draw(scene, w)
        assert w.code_colors() and paints(w) == original and w.tree == tree
        for invalid in (-1, 1 << 32, True, 1.5):
            try:
                w.code_colors(fill=invalid)
            except ValueError:
                continue
            raise AssertionError(invalid)

    raw = snapshot().replace(b'  61 1 "user" "Prompt 1"', b'  61 1 "assistant" '+json.dumps(doc).encode())
    styled = raw + b"table markdown_code_colors {\nfill border\n"+str(0x31415980).encode()+b" 0\n}\n"
    with connect(scene, preview=styled) as w:
        assert paints(w) == expected
        rows_before = w.measured_rows()
        assert not w.code_colors(fill=0x31415980, border=0)
        assert w.code_colors() and paints(w) == original
        assert rows_before == w.measured_rows()


def code_frames(scene):
    from host import BOX, PUSH
    doc = "- ~~~\n  nested\n  ~~~\n\n~~~diff\n+new\n-old\n~~~"
    with closing(Display(scene, page=snapshot())) as page:
        w = page.window
        assert bind(w).append(w, 0, doc.encode())
        original = list(w.tree)
        assert not w.code_frame()
        assert w.code_frame(x=3.5, y=0, radius=4.25)
        assert not w.code_frame(x=3.5, y=0, radius=4.25)
        plain, diff = [n for n in w.tree if n.role == 7]
        assert plain.rect[3] == 22 and diff.rect[3] == 42
        for card in (plain, diff):
            ops = [(v,e,f) for i,v,_,_,_,_,_,e,f in w.commands if i == card.ordinal and v in (BOX, PUSH)]
            expected = [(BOX,272,0), (BOX,240,1)]
            if card is plain:
                expected.insert(0, (PUSH,272,0))
            assert ops == expected
        for node in w.tree:
            if node.text in ("nested", "+new", "-old"):
                owner = plain if node.text == "nested" else diff
                assert node.rect[0]-owner.rect[0] == 4.5
        draw(scene, w)
        assert w.code_frame() and original == w.tree

    raw = snapshot(40).replace(b'  61 40 "user" "Prompt 40"', b'  61 40 "assistant" '+json.dumps(doc).encode())
    styled = raw + b"table markdown_code_frame {\nx y radius\n224 0 272\n}\n"
    with connect(scene, preview=styled) as w:
        assert not w.code_frame(x=3.5, y=0, radius=4.25)
        old, state = w.measured_rows(), w.handover()
        assert struct.unpack_from("<I", old, 4)[0] & 32768
        assert w.code_frame(x=3.5, y=0, radius=0) and old == w.measured_rows()
        assert w.code_frame() and old != w.measured_rows()
    for body in (raw, styled):
        with connect(scene, preview=body, measured=old, state=state) as warm, \
                connect(scene, preview=body, state=state) as cold:
            assert warm.tree == cold.tree and warm.measured_rows() == cold.measured_rows()


def block_margins(scene):
    doc = "before\n\n### Third\n\n#### Fourth\n\ntext\n\n> - quoted\n\n---\n\nafter"
    opts = dict(paragraph=(2, 6), h3=(18.5, 3), list=(4, 26), quote=(4, 4), rule=(10, 9))
    with closing(Display(scene, page=snapshot())) as page:
        w = page.window
        assert bind(w).append(w, 0, doc.encode())
        initial = list(w.tree)
        assert not w.markdown_margins()
        assert w.markdown_margins(**opts) and not w.markdown_margins(**opts)
        def gaps():
            first = next(n for n in w.tree if n.key == "b0")
            blocks = [n.rect for n in w.tree if n.parent == first.parent]
            return [b[1]-a[1]-a[3] for a,b in zip(blocks, blocks[1:])]
        assert gaps() == [18.5, 18.5, 3, 6, 26, 9], gaps()
        assert w.markdown_margins(h4=(31, 1), **opts)
        assert gaps() == [18.5, 31, 1, 6, 26, 9], gaps()
        assert w.markdown_margins() and w.tree == initial
        for invalid in (dict(h1=(-1, 0)), dict(quote=(0, float("nan"))), dict(unknown=(1, 2))):
            try:
                w.markdown_margins(**invalid)
            except ValueError:
                continue
            raise AssertionError(invalid)

    raw = snapshot(40).replace(b'  61 40 "user" "Prompt 40"', b'  61 40 "assistant" '+json.dumps(doc).encode())
    styled = raw + (b"table markdown_margins {\nkind top bottom\n1 128 384\n4 1184 192\n"
                    b"9 256 1664\n10 256 256\n11 640 576\n}\n")
    with connect(scene, preview=styled) as w:
        assert not w.markdown_margins(**opts)
        old, state = w.measured_rows(), w.handover()
        assert struct.unpack_from("<I", old, 4)[0] & 16384
        assert w.markdown_margins() and old != w.measured_rows()
    for body in (raw, styled):
        with connect(scene, preview=body, measured=old, state=state) as warm, \
                connect(scene, preview=body, state=state) as cold:
            assert warm.tree == cold.tree and warm.measured_rows() == cold.measured_rows()


def list_margins(scene):
    # Rune's list_item_gap uses both adjacent edges, including quote descendants.
    cases = (
        ("- a\n- b\n- # heading\n- tail", [4, 28, 12]),
        ("1. a\n2. ## heading\n3. tail", [24, 10]),
        ("- ~~~\n  x\n  ~~~\n- b", [24]),
        ("- a\n- > # Heading\n- b", [28, 16]),
        ("- a\n\n  second\n- b", [12]),
        ("- a\n- ***\n- b", [32, 32]),
        ("- a\n- ![x](u)\n- b", [24, 24]),
        ("- a\n- > ~~~\n  > x\n  > ~~~\n- b", [16, 24]),
        ("- root\n  - child\n- end", [4]),
        ("- a\n- | x | y |\n  | --- | --- |\n  | a | b |\n- end", [12, 16]),
    )
    outer = (
        ("before\n\n- ***\n\nafter", [32, 32]),
        ("before\n\n- > # title\n\nafter", [28, 16]),
        ("# heading\n\n- # title\n\nafter", [12, 12]),
    )
    for source, gaps in cases + outer:
        saved = json.dumps(source, ensure_ascii=False).encode()
        raw = snapshot().replace(b'  61 1 "user"', b'  61 1 "assistant" ' + saved + b' 0\n  61 2 "user"')
        with closing(Display(scene, page=raw)) as page:
            w = page.window
            expected = prose_tree(w, "response-1")
            if (source, gaps) in outer:
                rows = [n for n in expected if n.kind == 17 or n.text in ("before", "heading", "after")]
            else:
                rows = [n for n in expected if n.kind == 18]
                if "child" in source:
                    parent, child, tail = rows
                    assert child.rect[1] - parent.rect[1] == 26.40625
                    assert child.rect[1] + child.rect[3] == parent.rect[1] + parent.rect[3]
                    rows = [parent, tail]
            actual = [b.rect[1] - a.rect[1] - a.rect[3] for a, b in zip(rows, rows[1:])]
            assert actual == gaps, (source, actual)
            handle = bind(w)
            data = source.encode()
            for at in range(0, len(data), 3):
                assert handle.append(w, at, data[at:at + 3])
            assert prose_tree(w, "live-reply-61") == expected, source
            assert handle.clear(w)


def sampled_tables(scene):
    from host import PUSH, POP, TEXT

    # The ninth tail row loses a byte-length tie, even with strong markup.
    # Selecting it in another column must admit the entire row.
    prefix = "|a|b|\n|-|-|\n" + "|i|x|\n" * 24 + "|iiiiiiiiii|z|\n" * 8
    tied = "|**WWWWWWWWWW**|x|\n"
    for last in ("|WWWWWWWWWWW|x|\n", "|WWWWWWWWWW|zz|\n", "|WWWWWWWWWW|雪|\n"):
        saved = json.dumps(prefix + tied + last, ensure_ascii=False).encode()
        raw = snapshot().replace(b'  61 1 "user"', b'  61 1 "assistant" ' + saved + b' 0\n  61 2 "user"')
        with closing(Display(scene, page=raw)) as page:
            w = page.window
            # Keep both tables inside the paint window for the clip assertions.
            w.send(16, x=1600, y=1400)
            handle = bind(w)
            at = 0
            for count, chunk in enumerate((prefix, tied, last), 32):
                data = chunk.encode()
                assert handle.append(w, at, data)
                at += len(data)
                live = prose_tree(w, "live-reply-61")
                cells = [node for node in live if node.kind == 27]
                assert len(cells) == 2 * (count + 1)
                width = cells[0].rect[2]
                assert all(n.rect[2] == width for n in cells[::2])
                if count == 32:
                    initial = width
                elif count == 33:
                    assert width == initial and cells[-2].text == "W" * 10
                    assert cells[-2].spans
                else:
                    assert width > initial
                    assert live == prose_tree(w, "response-1")
            clips = []
            painted = 0
            for index, verb, *_ in w.commands:
                if verb == PUSH:
                    clips.append(index)
                elif verb == POP:
                    assert clips.pop() == index
                elif verb == TEXT and w.tree[index].kind == 27:
                    assert clips[-1] == w.tree[index].parent
                    painted += 1
            assert painted == 2 * len(cells)
            draw(scene, w)
            assert handle.clear(w)


def streaming_tables(scene):
    options = dict(html_as_text=False, hard_breaks=False, autolink=True,
                   autolink_code=False, math_allow_suffix=False, missing_image="glyph",
                   stream_tables=True)

    def width(tree):
        return next(node.rect[2] for node in tree if node.kind == 27)

    for first, rest in (("", ""), ("> ", "> "), ("- ", "  "), ("- > ", "  > "),
                        ("> - ", ">   "), ("- > - > ", "  >   > ")):
        head = (first + "| Key | Value |\n" + rest + "|---|---|\n" + rest + "| a | 1 |\n")
        row = rest + "| crates/rune-kit/src/markdown/table.rs | smooth width glide |"
        source = (head + row).encode()
        saved = json.dumps(head + row).encode()
        raw = snapshot().replace(b'  61 1 "user"', b'  61 1 "assistant" ' + saved + b' 0\n  61 2 "user"')
        with closing(Display(scene, page=dialect_scene(raw, options))) as page:
            w = page.window
            assert not w.markdown_dialect(**options)
            handle = bind(w)
            expected = prose_tree(w, "response-1")
            assert handle.append(w, 0, head.encode())
            initial = width(prose_tree(w, "live-reply-61"))
            assert width(expected) > initial + 140
            for at in range(len(head), len(source), 5):
                assert handle.append(w, at, source[at:at + 5])
                assert width(prose_tree(w, "live-reply-61")) == initial
            live = prose_tree(w, "live-reply-61")
            assert any(n.text == "smooth width glide" for n in live)
            assert w.markdown_dialect()
            assert prose_tree(w, "live-reply-61") == expected
            assert w.markdown_dialect(stream_tables=True)
            assert prose_tree(w, "live-reply-61") == live
            assert handle.append(w, len(source), b"\r")
            assert width(prose_tree(w, "live-reply-61")) == initial
            assert handle.append(w, len(source)+1, b"\n")
            assert prose_tree(w, "live-reply-61") == expected
            assert prose_tree(w, "response-1") == expected
            assert handle.clear(w)

    with closing(Display(scene, page=snapshot())) as page:
        w = page.window
        handle = bind(w)
        assert w.markdown_dialect(stream_tables=True)
        source = b"- > |a|b|\n  > |-|-|\n  > |WWWWWWWWWW|z|\r\r- next"
        assert handle.append(w, 0, source)
        before = width(prose_tree(w, "live-reply-61"))
        assert handle.append(w, len(source), b"\n")
        assert width(prose_tree(w, "live-reply-61")) > before + 100
        assert handle.clear(w)

    # Every complete streaming row contributes even above the document threshold.
    with closing(Display(scene, page=snapshot())) as page:
        w = page.window
        handle = bind(w)
        source = b"|a|b|\n|-|-|\n" + b"|iiiiiiiiii|x|\n"*32 + b"|WWWWWWWWWW|x|\n"
        assert handle.append(w, 0, source)
        sampled = width(prose_tree(w, "live-reply-61"))
        assert w.markdown_dialect(stream_tables=True, missing_image="hidden")
        assert width(prose_tree(w, "live-reply-61")) > sampled + 100
        assert handle.clear(w)


def table_windows(scene):
    from host import BOX, PUSH, TEXT

    def inspect(w, count):
        tree = w.tree
        view = next(n for n in tree if n.key == "thread-61/conversation")
        top, height = view.rect[1::2]
        table = next(i for i, n in enumerate(tree) if n.kind == 24)
        x, y, width, extent = tree[table].rect
        rows = [i for i, n in enumerate(tree) if n.parent == table]
        assert len(rows) == 1 + min(count, max(33, 2 + int(tree[0].rect[3]*4000)//27925))
        expected = {rows[0]}
        cursor = y + .5
        for index in rows:
            left, start, span, size = tree[index].rect
            if index == rows[1] and start > cursor:
                assert len(rows) < count + 1 and start - .5 <= top - 2*height
                cursor = start
            assert (left, start, span) == (x + .5, cursor, width - 1)
            if count <= 32 or (start + size > top - 2*height and start - .5 < top + 3*height):
                expected.add(index)
            cursor = start + size + .5
        if cursor != y + extent:
            assert len(rows) < count + 1 and top + 3*height <= cursor - .5 < y + extent
        assert any(i == table and v == PUSH and e == 6 for i, v, *_, e, f in w.commands)
        assert any(i == table and v == BOX and (e, f) == (6, 1) for i, v, *_, e, f in w.commands)
        painted = set()
        rules = set()
        for i, verb, _, a, b, c, d, *_ in w.commands:
            if verb == TEXT and tree[i].kind == 27:
                painted.add(tree[tree[i].parent].parent)
            if verb == BOX and tree[i].kind == 26:
                rules.add(i)
                assert (b / 128, d) == (tree[i].rect[1] - .5, 64)
        assert painted == expected and rules == expected - {rows[0]}
        return {(i, tree[i].rect[1] - y) for i in painted}

    for count in (32, 33, 180):
        with closing(Display(scene, page=snapshot())) as page:
            w = page.window
            w.send(16, x=1200, y=460)
            handle = bind(w)
            data = b"|a|b|\n|-|-|\n" + b"".join(
                b"|" + (b"word " * 27 if i % 11 == 0 else b"test") + b"|x|\n"
                for i in range(count))
            assert handle.append(w, 0, data)
            bottom_rows = inspect(w, count)
            if count > 32:
                assert len(bottom_rows) < count + 1
            x, y = point(w, "timeline-61")
            for _ in range(12):
                w.send(17, 1, x, y)
            middle_rows = inspect(w, count)
            if count > 32:
                assert middle_rows != bottom_rows
            w.send(16, x=1600, y=720)
            inspect(w, count)
            assert handle.append(w, len(data), b"|new|row|\n\n**after table**")
            inspect(w, count+1)
            assert any(v == TEXT and w.tree[i].text == "after table" for i, v, *_ in w.commands)
            draw(scene, w)
            assert handle.clear(w)


def inline_isolation(scene):
    from io import BytesIO
    from host import marked_run
    from paint import Pango

    source = "مرحبا [**src/app.rs**](/go) \x60ls -l\x60 [שלום](/next)"
    logical = "مرحبا src/app.rs \u202f\u202fls -l\u202f\u202f שלום"
    marked = "مرحبا \u2066src/app.rs\u2069 \u2066\u202f\u202fls -l\u202f\u202f\u2069 שלום"
    with closing(Display(scene, page=snapshot())) as page:
        w = page.window
        handle = bind(w)
        assert handle.append(w, 0, source.encode())
        painter = draw(scene, w)
        node, _, layout, top = painter.links[0]
        assert node.text == logical and node.links == ((11, 21, "/go", 0), (40, 48, "/next", 0))
        assert layout.get_text() == marked and layout.get_alignment() == Pango.Alignment.RIGHT
        assert node.marked == (marked, ((14, 24, 7), (31, 37, 15), (37, 42, 8), (42, 48, 15)),
                               ((14, 24, "/go", 0), (52, 60, "/next", 0)))
        for k, (a, b, url, _) in enumerate(node.marked[2]):
            rect = layout.index_to_pos(a)
            assert painter.link_at(w, node.rect[0]+(rect.x+rect.width/2)/Pango.SCALE,
                                   top+(rect.y+rect.height/2)/Pango.SCALE) == (url, 0)
            assert w.text_hit(node, node.links[k][0]) == k
            assert w.text_hit(node, a, marked=True) == k
            assert w.text_hit(node, b, marked=True) == -1
        assert w.text_hit(node, 53, marked=True) == -1
        assert w.text_hit(node, 11, marked=True) == -1
        assert handle.clear(w)
        assert w.text_hit(node, 14, marked=True) == -1

    # Adjacent units retain distinct marks. Broader ranges include both
    # boundary marks while a range inside one unit excludes its marks.
    with closing(Display(scene, page=snapshot())) as page:
        w = page.window
        handle = bind(w)
        data = b"**a.rs and b.rs** [a](a)[b](b)"
        for i, byte in enumerate(data):
            assert handle.append(w, i, bytes([byte]))
        node = next(n for n in w.tree if n.links)
        assert node.marked == ("\u2066a.rs\u2069 and \u2066b.rs\u2069 \u2066a\u2069\u2066b\u2069",
                               ((0, 25, 7),), ((29, 30, "a", 0), (36, 37, "b", 0)))
        assert handle.clear(w)

    raw = "\u2066x\u2069".encode()
    for packet in (raw[:-1], raw, raw+struct.pack("<II", 1, 4), raw+struct.pack("<II", 3, 8)):
        try:
            marked_run(BytesIO(packet), 7, 1, ((0, 1, 7),), ())
        except ValueError:
            continue
        raise AssertionError("accepted malformed isolate projection")


def table_scroll(scene):
    from host import PUSH
    from paint import Pango

    def positions():
        return [n.rect[0] for n in w.tree if n.kind in (25, 26)]

    def ramps():
        a, b, c, d = next(op[3:7] for op in w.commands if op[0] == view.ordinal and op[1] == PUSH)
        if not c:
            return a, b, c
        assert d & 16384
        left, right = struct.unpack("<ee", struct.pack("<HH", a, b))
        return left, right, c

    with closing(Display(scene, page=snapshot())) as page:
        w = page.window
        w.send(16, x=1200, y=600)
        assert w.markdown_dialect(scroll_wide=True)
        doc = b"|Name|B|\n|-|-|\n|" + b"long word "*18 + b"|[last](/end)|\n"
        assert bind(w).append(w, 0, doc+b"\n"+doc)
        view, other = [n for n in w.tree if n.kind == 37]
        assert view.key == "scroll" and w.tree[view.parent].key == "b0"
        x, y = view.rect[:2]
        x, y = x+10, y+10
        initial = positions()
        assert ramps() == (0, 24, 1536)
        assert not w.table_scroll(x, y, 10) and not w.table_scroll(0, 0, -10)
        assert w.table_scroll(x, y, -7.5)
        assert positions() == [v-7.5 for v in initial[:2]] + initial[2:]
        assert ramps() == (48, 24, 1536)
        draw(scene, w)
        assert w.table_scroll(x, y, -4000) and not w.table_scroll(x, y, -1)
        assert ramps() == (24, 0, 1536)
        painter = draw(scene, w)
        node, _, layout, top = painter.links[0]
        rect = layout.index_to_pos(0)
        link = node.rect[0]+(rect.x+rect.width/2)/Pango.SCALE, top+(rect.y+rect.height/2)/Pango.SCALE
        assert painter.link_at(w, *link) == ("/end", 0)
        assert w.table_scroll(x, y, 4000) and positions() == initial
        assert painter.link_at(w, *link) is None
        assert draw(scene, w).link_at(w, *link) is None
        assert w.markdown_dialect(scroll_wide=True, table_fade=0)
        assert not any(ramps())
        for delta in (float("nan"), float("inf"), 33554432-.001):
            try:
                w.table_scroll(x, y, delta)
            except ValueError:
                continue
            raise AssertionError(delta)

    with closing(Display(scene, page=snapshot())) as page:
        w = page.window
        w.send(16, x=1200, y=460)
        assert w.markdown_dialect(scroll_wide=True)
        doc = "|אב " + "long word "*18 + "|B|\n|-|-|\n" + "|x|y|\n"*1200
        assert bind(w).append(w, 0, doc.encode())
        view = next(n for n in w.tree if n.kind == 37)
        assert ramps() == (24, 0, 1536)
        x, y = point(w, "timeline-61")
        left = positions()[0]
        assert w.table_scroll(view.rect[0]+10, y, 48)
        assert positions()[0] == left+48
        for _ in range(16):
            w.send(17, 1, x, y)
        assert positions()[0] == left+48
        assert w.table_scroll(view.rect[0]+10, y, -48)
        assert positions()[0] == left


    fields = dict(html_as_text=False, hard_breaks=False, autolink=True, autolink_code=False,
                  math_allow_suffix=False, missing_image="glyph", stream_tables=False,
                  table_tabular_figures=True, table_widest_first=False, table_full_width=False,
                  table_column_rules=-1, table_flush_left=False, table_column_align=True,
                  table_pad_x=10000, table_pad_y=6000, table_head_pad_x=10000,
                  table_head_pad_y=6000, table_row_hover=-1, scroll_wide=True, table_fade=12000)
    with closing(Display(scene, page=dialect_scene(snapshot(), fields))) as page:
        assert not page.window.markdown_dialect(scroll_wide=True, table_fade=12)


    fields["table_text_width"] = 300000
    with closing(Display(scene, page=dialect_scene(snapshot(), fields))) as page:
        assert not page.window.markdown_dialect(scroll_wide=True, table_fade=12, table_text_width=300)
    raw = snapshot(40).replace(b'  61 40 "user" "Prompt 40"',
                               b'  61 40 "assistant" ' + json.dumps(doc).encode())
    with connect(scene, preview=dialect_scene(raw, fields)) as w:
        old, state = w.measured_rows(), w.handover()
        assert struct.unpack_from("<I", old, 8) == (300000,)
    for width in (300, 510):
        body = dialect_scene(raw, dict(fields, table_text_width=width*1000))
        with connect(scene, preview=body, measured=old, state=state) as warm, \
                connect(scene, preview=body, state=state) as cold:
            assert warm.tree == cold.tree and warm.measured_rows() == cold.measured_rows()


def prose_measure(scene):
    from host import BOX

    def blocks():
        root = next(n.parent for n in w.tree if n.key == "b0")
        origin = w.tree[root].rect[0]
        return [(n.rect[0]-origin, n.rect[2]) for n in w.tree if n.parent == root]

    options = dict(scroll_wide=True, table_full_width=True, table_text_width=416)
    doc = ("# Title\n\nA plain paragraph.\n\n> Quoted\n\n- one\n- two\n\n---\n\n"
           "~~~\nexample\n~~~\n\n|Name|B|\n|-|-|\n|test|ok|\n")
    with closing(Display(scene, page=snapshot())) as page:
        w = page.window
        w.send(16, x=1200, y=800)
        assert bind(w).append(w, 0, doc.encode())
        assert not w.markdown_dialect(prose_center=True)
        for width in (None, 0, -1, float("nan"), float("inf")):
            assert not w.markdown_dialect(prose_width=width, prose_center=True)
        assert w.markdown_dialect(**options, prose_width=220)
        assert blocks() == [(0, 220)]*4 + [(0, 416)]*3
        assert w.markdown_dialect(**options, prose_width=220, prose_center=True)
        assert blocks() == [(98, 220)]*7
        assert not w.markdown_dialect(**options, prose_width=220, prose_center=True)
        draw(scene, w)
        assert w.markdown_dialect(**options, prose_width=510, prose_center=True)
        assert blocks() == [(0, 416)]*7
        assert w.markdown_dialect(scroll_wide=True, prose_width=220, prose_center=True)
        viewport = next(n for n in w.tree if n.kind == 37 and w.tree[n.parent].key == "b6")
        outer = w.tree[viewport.parent]
        assert outer.key == "b6" and outer.rect[2] == 416 and viewport.rect[2] < 220
        assert abs(viewport.rect[0]-outer.rect[0]-(416-viewport.rect[2])/2) <= 1/64
        assert w.markdown_dialect(**options, prose_width=510, prose_center=True)
        for bad in (dict(prose_width=True), dict(prose_width="wide"), dict(prose_width=65505),
                    dict(prose_center=1)):
            try:
                w.markdown_dialect(**bad)
            except (TypeError, ValueError):
                continue
            raise AssertionError(bad)
        assert blocks() == [(0, 416)]*7

    for prefix, inset in (("> ", 14), ("  ", 32)):
        table = "|Name|B|\n|-|-|\n|" + "long word "*8 + "|two|\n"
        body = ("- Item\n\n" if inset == 32 else "") + "".join(prefix+s for s in table.splitlines(True))
        with closing(Display(scene, page=snapshot())) as page:
            w = page.window
            w.send(16, x=1200, y=800)
            assert w.markdown_dialect(**options, prose_width=220, prose_center=True)
            assert bind(w).append(w, 0, body.encode())
            frame = next(n for n in w.tree if n.kind == 24)
            parent = next(n for n in w.tree if n.key == "b0")
            assert frame.rect[0] == parent.rect[0]+inset
            assert frame.rect[2] == 220-inset

    with closing(Display(scene, page=snapshot())) as page:
        w = page.window
        w.send(16, x=1200, y=800)
        assert w.markdown_dialect(prose_width=120)
        assert bind(w).append(w, 0, "שלום עולם\n\n> שלום עולם\n".encode())
        assert blocks() == [(296, 120)]*2
        quote = next(n for n in w.tree if n.kind == 23)
        assert quote.rect[3] == 22.40625
        rule = next(op for op in w.commands if op[0] == quote.ordinal and op[1] == BOX)
        assert rule[3]/128 == quote.rect[0]+118

    fields = dict(html_as_text=False, hard_breaks=False, autolink=True, autolink_code=False,
                  math_allow_suffix=False, missing_image="glyph", stream_tables=False,
                  table_tabular_figures=True, table_widest_first=False, table_full_width=True,
                  table_column_rules=-1, table_flush_left=False, table_column_align=True,
                  table_pad_x=8000, table_pad_y=6000, table_head_pad_x=10000, table_head_pad_y=6000,
                  table_row_hover=-1, scroll_wide=True, table_fade=24000, table_text_width=416000,
                  prose_width=220000, prose_center=True)
    raw = snapshot(40).replace(b'  61 40 "user" "Prompt 40"',
                               b'  61 40 "assistant" ' + json.dumps(doc).encode())
    with connect(scene, preview=dialect_scene(raw, fields)) as w:
        assert not w.markdown_dialect(**options, prose_width=220, prose_center=True,
                                      table_cell_padding=(8, 6), table_header_pad=(10, 6))
        old, state = w.measured_rows(), w.handover()
        assert struct.unpack_from("<II", old, 24) == (416000, 440001)
    directed = dialect_scene(raw, dict(fields, dir_tentative=2))
    with connect(scene, preview=directed, measured=old, state=state) as warm, \
            connect(scene, preview=directed, state=state) as cold:
        assert not warm.markdown_dialect(**options, prose_width=220, prose_center=True,
                                         table_cell_padding=(8, 6), table_header_pad=(10, 6),
                                         dir_tentative="rtl")
        assert warm.measured_rows() == cold.measured_rows() != old
        assert warm.tree == cold.tree
    wrapped = dialect_scene(raw, dict(fields, dir_tentative=2, wrap_anywhere=True))
    with connect(scene, preview=wrapped, measured=old, state=state) as warm, \
            connect(scene, preview=wrapped, state=state) as cold:
        assert not warm.markdown_dialect(**options, prose_width=220, prose_center=True,
                                         table_cell_padding=(8, 6), table_header_pad=(10, 6),
                                         dir_tentative="rtl", wrap_anywhere=True)
        assert warm.measured_rows() == cold.measured_rows() != old
        assert warm.tree == cold.tree
    code = dialect_scene(raw, dict(fields, dir_tentative=0, wrap_anywhere=False, wrap_code=True,
                                   wide_fade=17375, shortcut_keycaps=False))
    with connect(scene, preview=code, measured=old, state=state) as warm, \
            connect(scene, preview=code, state=state) as cold:
        assert not warm.markdown_dialect(**options, prose_width=220, prose_center=True,
                                         table_cell_padding=(8, 6), table_header_pad=(10, 6),
                                         wrap_code=True, wide_fade=17.375, shortcut_keycaps=False)
        assert warm.measured_rows() == cold.measured_rows() != old
        assert warm.tree == cold.tree
        warm.markdown_code_wrap({"response-40": {0: False}})
        assert warm.measured_rows() is None
        warm.markdown_code_wrap({})
        assert warm.measured_rows() == cold.measured_rows()
    for width in (0, 120, 220):
        body = dialect_scene(raw, dict(fields, prose_width=width*1000))
        with connect(scene, preview=body, measured=old, state=state) as warm, \
                connect(scene, preview=body, state=state) as cold:
            assert warm.tree == cold.tree and warm.measured_rows() == cold.measured_rows()

    inline_padding_history(scene, fields, options)


def inline_padding_history(scene, fields, options):
    # The same pane and text can wrap differently after a style change.
    source = snapshot(40).replace(b'  61 40 "user" "Prompt 40"',
        b'  61 40 "assistant" "`hello` `hello` `hello` `hello`"')
    base = dict(fields, dir_tentative=0, wrap_anywhere=False, wrap_code=False,
                wide_fade=12000, shortcut_keycaps=True)
    neutral = dialect_scene(source, base)
    padded = dialect_scene(source, dict(base, inline_code_pad=8000))
    with connect(scene, preview=neutral) as w:
        state, default_rows = w.handover(), w.measured_rows()
        assert w.markdown_dialect(**options, prose_width=220, prose_center=True,
                                  table_cell_padding=(8, 6), table_header_pad=(10, 6),
                                  inline_code_pad=8)
        padded_rows = w.measured_rows()
        assert struct.unpack_from("<I", padded_rows, 4)[0] & 65536
        assert struct.unpack_from("<f", padded_rows, 32)[0] == 8
        assert w.markdown_dialect(**options, prose_width=220, prose_center=True,
                                  table_cell_padding=(8, 6), table_header_pad=(10, 6),
                                  inline_code_pad=8, inline_code_font=(1.25, 530))
        scaled_rows = w.measured_rows()
        assert struct.unpack_from("<I", scaled_rows, 4)[0] & 131072
        assert struct.unpack_from("<ff", scaled_rows, 36) == (1.25, 530)
    scaled = dialect_scene(source, dict(base, inline_code_pad=8000, inline_code_scale=1250,
                                        inline_code_weight=530))
    expected = {neutral: default_rows, padded: padded_rows, scaled: scaled_rows}
    for body, saved in ((padded, default_rows), (padded, padded_rows), (neutral, padded_rows),
                        (scaled, padded_rows), (scaled, scaled_rows), (padded, scaled_rows)):
        with connect(scene, preview=body, measured=saved, state=state) as warm, \
                connect(scene, preview=body, state=state) as cold:
            assert warm.tree == cold.tree
            assert warm.measured_rows() == cold.measured_rows()
            assert cold.measured_rows() == expected[body]


def table_fixed(scene):
    from host import BOX, PUSH

    def table():
        return next(n for n in w.tree if n.kind == 37)

    def ring():
        return [op for op in w.commands if op[1] == BOX and w.tree[op[0]].kind in (24, 37)]

    opts = dict(scroll_wide=True, table_row_hover=0x12345678)
    with closing(Display(scene, page=snapshot())) as page:
        w = page.window
        w.send(16, x=1200, y=600)
        doc = b"|A|B|C|\n|-|-|-|\n|" + b"long word "*18 + b"|two|ok|\n"
        assert bind(w).append(w, 0, doc)
        for widest in (False, True):
            assert w.markdown_dialect(**opts, table_text_width=300, table_widest_first=widest)
            assert table().rect[2] == 300
            narrow = table().rect[3]
            assert w.markdown_dialect(**opts, table_text_width=510, table_widest_first=widest)
            view = table()
            assert view.rect[2] == 416 and view.rect[3] < narrow
            assert next(n.rect[2] for n in w.tree if n.kind == 24) == 510
            border = ring()
            assert len(border) == 1 and border[0][0] == view.ordinal
            assert next(op[-2] for op in w.commands if op[0] == view.ordinal and op[1] == PUSH) == 6
            x, y = view.rect[:2]
            assert w.table_scroll(x+8, y+8, -60)
            assert ring() == border
            draw(scene, w)
            assert w.table_scroll(x+8, y+8, 60)
        assert w.markdown_dialect(**opts, table_text_width=300, table_full_width=True)
        assert table().rect[2] == 416
        assert next(n.rect[2] for n in w.tree if n.kind == 24) == 300
        for bad in (0, -1, True, float("inf"), 65505):
            try:
                w.markdown_dialect(**opts, table_text_width=bad)
            except ValueError:
                continue
            raise AssertionError(bad)


    for first, rtl in (("Name", False), ("אב", True)):
        with closing(Display(scene, page=snapshot())) as page:
            w = page.window
            w.send(16, x=1200, y=600)
            doc = f"|{first}|B|C|\n|:-:|-:|:-|\n|" + "long word "*10 + "|two|ok|\n|test|hi|3|\n"
            assert bind(w).append(w, 0, doc.encode())
            for width, widest, ramp in ((416, False, 4800), (416, True, 0),
                                        (416.001, True, 4800), (416.5, True, 219.25),
                                        (416.501, True, 219), (417, True, 152.25)):
                assert w.markdown_dialect(scroll_wide=True, table_text_width=width,
                                          table_widest_first=widest, table_full_width=True)
                view = table()
                x, y = view.rect[:2]
                a, b, _, d = next(op[3:7] for op in w.commands if op[0] == view.ordinal and op[1] == PUSH)
                assert bool(d & 16384) == bool(ramp)
                actual = struct.unpack("<ee", struct.pack("<HH", a, b))
                assert actual == ((ramp, 0) if rtl else (0, ramp)), (width, rtl, actual)
                step = 8 if rtl else -8
                assert w.table_scroll(x+8, y+8, step) == (width > 416.5)
                if width > 416.5:
                    assert w.table_scroll(x+8, y+8, -step)
                draw(scene, w)


def table_hover(scene):
    import cairo
    from host import BOTTOM_FILL, RGBA_FILL
    from paint import Painter, Pango

    def fills():
        return [(i, e, f & 255, f >> 8) for i, v, _, a, b, c, d, e, f in w.commands if v == BOTTOM_FILL]

    def pixels():
        width, height = w.tree[0].rect[2:]
        surface = cairo.ImageSurface(cairo.FORMAT_ARGB32, int(width), int(height))
        Painter(scene).draw(cairo.Context(surface), w)
        surface.flush()
        return bytes(surface.get_data())

    def center(row):
        x, y, width, height = row.rect
        return x+width/2, y+height/2

    color = 0xff000080
    opts = dict(table_row_hover=color, table_column_rules=0x123456ff)
    with closing(Display(scene, page=snapshot())) as page:
        w = page.window
        assert bind(w).append(w, 0, b"|A|B|\n|-|-|\n|[one](/a)|two|\n|three|four|\n")
        header, first, last = [n for n in w.tree if n.kind in (25, 26)]
        assert w.table_motion(..., 750000) == (True, False)
        assert w.table_motion(center(first)) == (False, False)
        assert w.markdown_dialect(**opts) and not w.markdown_dialect(**opts)
        tree = w.tree
        initial = pixels()
        assert w.table_motion(center(header)) == (False, False)
        assert w.table_motion(center(first)) == (True, False)
        assert fills() == [(first.ordinal, 0xff0000, 128, 0)] and initial != pixels()
        assert w.tree is tree and w.table_motion(center(first)) == (False, False)
        assert any(op[1] == RGBA_FILL for op in w.commands)
        painter = draw(scene, w)
        node, _, layout, top = painter.links[0]
        rect = layout.index_to_pos(0)
        link = node.rect[0]+(rect.x+rect.width/2)/Pango.SCALE, top+(rect.y+rect.height/2)/Pango.SCALE
        assert w.table_motion(link) == (False, False)
        assert painter.link_at(w, *link) == ("/a", 0)
        assert w.table_motion(center(last), 25000) == (True, True)
        assert fills() == [(first.ordinal, 0xff0000, 80, 0), (last.ordinal, 0xff0000, 128, 704)]
        assert pixels() != initial
        assert w.table_motion(None, 50000) == (True, True)
        assert [f[2] for f in fills()] == [12, 40]
        assert w.table_motion(..., 50000) == (True, False)
        assert not fills() and pixels() == initial
        assert w.table_motion((center(first)[0], first.rect[1]-.25)) == (False, False)
        assert w.table_motion(center(last)) == (True, False)
        assert w.markdown_dialect(table_row_hover=0x336699ff)
        assert fills() == [(last.ordinal, 0x336699, 255, 704)]
        assert w.markdown_dialect() and not fills()
        for bad in (-1, True, 0x100000000, "red"):
            try:
                w.markdown_dialect(table_row_hover=bad)
            except ValueError:
                continue
            raise AssertionError(bad)

    fields = dict(html_as_text=False, hard_breaks=False, autolink=True, autolink_code=False,
                  math_allow_suffix=False, missing_image="glyph", stream_tables=False,
                  table_tabular_figures=True, table_widest_first=False, table_full_width=False,
                  table_column_rules=-1, table_flush_left=False, table_column_align=True,
                  table_pad_x=10000, table_pad_y=6000, table_head_pad_x=10000,
                  table_head_pad_y=6000, table_row_hover=color)
    with closing(Display(scene, page=dialect_scene(snapshot(), fields))) as page:
        w = page.window
        assert not w.markdown_dialect(table_row_hover=color)
        w.send(16, x=1200, y=460)
        assert bind(w).append(w, 0, b"|a|b|\n|-|-|\n"+b"|one|two|\n"*1200)
        rows = [n for n in w.tree if n.kind == 26]
        assert w.table_motion(..., 750000) == (True, False)
        assert w.table_motion(center(rows[0])) == (False, False)
        pos = center(rows[-1])
        assert w.table_motion(pos) == (True, False)
        assert fills() == [(rows[-1].ordinal, 0xff0000, 128, 704)]
        x, y = point(w, "timeline-61")
        for _ in range(16):
            w.send(17, 1, x, y)
        assert len(fills()) == 1 and fills()[0][-1] == 0
        target = w.tree[fills()[0][0]]
        assert target.rect[1] <= pos[1] < target.rect[1]+target.rect[3]
        assert w.table_motion(None, 100000) == (True, False) and not fills()


def table_padding(scene):
    source = "|a|b|\n|-|-|\n" + "|word word|x|\n"*120
    raw = snapshot(40).replace(b'  61 40 "user" "Prompt 40"',
                               b'  61 40 "assistant" ' + json.dumps(source).encode())
    fields = dict(html_as_text=False, hard_breaks=False, autolink=True, autolink_code=False,
                  math_allow_suffix=False, missing_image="glyph", stream_tables=False,
                  table_tabular_figures=True, table_widest_first=False, table_full_width=False,
                  table_column_rules=-1, table_flush_left=False, table_column_align=True,
                  table_pad_x=3250, table_pad_y=2500)
    inherited = dialect_scene(raw, fields)
    custom = dialect_scene(raw, dict(fields, table_head_pad_x=17750, table_head_pad_y=8250))
    with connect(scene, preview=raw) as w:
        w.send(16, x=1200, y=460)
        legacy = w.measured_rows()
        assert w.markdown_dialect(table_cell_padding=(3.25, 2.5))
        assert not w.markdown_dialect(table_cell_padding=(3.25, 2.5), table_header_pad=(3.25, 2.5))
        shared = w.measured_rows()
        assert w.markdown_dialect(table_cell_padding=(3.25, 2.5), table_header_pad=(17.75, 8.25))
        changed = w.measured_rows()
        assert len({legacy, shared, changed}) == 3
        state = w.handover()
        assert struct.unpack_from("<I4f", changed, 4) == (257, 3.25, 2.5, 17.75, 8.25)
        header = next(n for n in w.tree if n.kind == 25)
        body = [n for n in w.tree if n.kind == 26]
        assert header.rect[3] == 38.90625 and body[0].rect[3] == 27.40625
        assert len(body) == 2 + int(5*460/27.90625)
        assert w.markdown_dialect(table_cell_padding=(2.3, 1.1), table_header_pad=(5.1, 10.3))
        assert w.markdown_dialect(table_cell_padding=(-1, float("inf")), table_header_pad=(float("nan"), -2))
        assert not w.markdown_dialect(table_cell_padding=(0, 0))
        try:
            w.markdown_dialect(table_header_pad=(1, 8388608))
        except ValueError:
            assert not w.markdown_dialect(table_cell_padding=(0, 0))
        else:
            raise AssertionError("unrepresentable table padding")
        assert w.markdown_dialect() and w.measured_rows() == legacy
        for invalid in (None, "12", (0,), (True, 0), (0, 1, 2)):
            try:
                w.markdown_dialect(table_cell_padding=invalid)
            except TypeError:
                continue
            raise AssertionError(invalid)
    for page, saved in ((custom, legacy), (raw, changed), (inherited, changed), (custom, changed)):
        with connect(scene, preview=page, state=state, measured=saved) as warm, \
                connect(scene, preview=page, state=state) as cold:
            assert warm.tree == cold.tree and warm.scroll == cold.scroll
            assert warm.measured_rows() == cold.measured_rows()


def table_insets(scene):
    from host import TEXT, RGBA_FILL
    options = dict(html_as_text=False, hard_breaks=False, autolink=True, autolink_code=False,
                   math_allow_suffix=False, missing_image="glyph", stream_tables=False,
                   table_tabular_figures=True, table_widest_first=False, table_full_width=False,
                   table_column_rules=0xffcc3380, table_flush_left=True, table_column_align=False)
    dialect_history(scene, options)
    for first, rtl, count in (("alpha", False, 1), ("אב", True, 1),
                              ("alpha", False, 1200), ("אב", True, 1200)):
        with closing(Display(scene, page=dialect_scene(snapshot(), options))) as page:
            w = page.window
            w.send(16, x=1200, y=460)
            assert not w.markdown_dialect(**options)
            # The body determines the direction of this numeric header.
            source = "|1|2|3|\n|:-:|-:|:-|\n" + f"|{first}|99|ok|\n"*count
            handle = bind(w)
            source = source.encode()
            for offset in range(0, len(source), 10000):
                assert handle.append(w, offset, source[offset:offset+10000])
            def geometry():
                table = next(n for n in w.tree if n.kind == 24)
                cells = [n for n in w.tree if 27 <= n.kind <= 29]
                return table.rect[2], [(n.rect[0]-table.rect[0], n.rect[2]) for n in cells]
            width, flush = geometry()
            assert all(n.kind != 28 and n.kind != 29 for n in w.tree)
            assert all(a == (2 if rtl else 0) for i,v,_,a,*_ in w.commands
                       if v == TEXT and w.tree[i].kind == 27)
            assert any(v == RGBA_FILL for _,v,*_ in w.commands)
            assert w.markdown_dialect()
            plain_width, plain = geometry()
            assert plain_width == width+10
            assert [n.kind for n in w.tree if 27 <= n.kind <= 29][:3] == [28, 29, 27]
            assert len(plain) == len(flush) and len(plain) >= 6
            for (x, size), (before, old_size) in zip(flush, plain):
                assert size == old_size and x == before-(0 if rtl else 10)
            assert w.markdown_dialect(**options)
            assert geometry() == (width, flush)
            for name in ("table_flush_left", "table_column_align"):
                try:
                    w.markdown_dialect(**{name: 1})
                except TypeError:
                    continue
                raise AssertionError(name)


def table_leading(scene):
    from host import TEXT
    from paint import Pango

    # Neutral Rune rows use 22.4 points per line, snapped once per cell.
    source = b"|H|V|\n|-|-|\n|[one&#10;two&#10;three](/a)|z|\n|[x](/b)|y|\n"
    with closing(Display(scene, page=snapshot())) as page:
        w = page.window
        assert bind(w).append(w, 0, source)
        for figures in (True, False):
            w.markdown_dialect(table_tabular_figures=figures)
            table = next(n for n in w.tree if n.kind == 24)
            rows = [(n.rect[1]-table.rect[1], n.rect[3]) for n in w.tree if n.kind in (25, 26)]
            assert rows == [(.5, 34.40625), (35.40625, 79.203125), (115.109375, 34.40625)]
            assert table.rect[3] == 150.015625
            leading = [op[-1] for op in w.commands if op[1] == TEXT and 27 <= w.tree[op[0]].kind <= 29]
            assert leading == [-22938]*6
            painter = draw(scene, w)
            node, _, layout, top = painter.links[0]
            assert node.text == "one\ntwo\nthree" and node.rect[3] == 67.203125
            assert layout.get_line_count() == 3
            assert layout.get_size()[1] == 3*round(22.4*Pango.SCALE)
            for pos in (0, 4, 8):
                rect = layout.index_to_pos(pos)
                x = node.rect[0]+(rect.x+rect.width/2)/Pango.SCALE
                y = top+(rect.y+rect.height/2)/Pango.SCALE
                assert painter.link_at(w, x, y) == ("/a", 0)


def table_tracking(scene):
    from paint import Pango

    def width(w):
        return next(n.rect[2] for n in w.tree if n.kind == 24)

    doc = "|[alpha](/a)|\n|-|\n|ab|\n"
    raw = snapshot(40).replace(b'  61 40 "user" "Prompt 40"',
                               b'  61 40 "assistant" ' + json.dumps(doc).encode())
    saved = raw + b"table markdown_table_font {\nsize weight line_height tracking\n14000 400 22400 500\n}\n"
    with connect(scene, preview=raw) as w:
        original, state = w.measured_rows(), w.handover()
        natural = width(w)
        assert w.table_font(tracking=.5) and not w.table_font(tracking=.5)
        assert width(w) == natural + 2.5
        packet = w.measured_rows()
        assert struct.unpack_from("<I", packet, 4)[0] & 8388608
        assert struct.unpack_from("<f", packet, 8)[0] == .5
        assert all(n.table_tracking == (.5 if 27 <= n.kind <= 29 else 0) for n in w.tree)
        painter = draw(scene, w)
        node, _, layout, top = next(link for link in painter.links if link[0].kind == 27)
        attrs = layout.get_attributes().get_attributes()
        assert [a.as_int().value for a in attrs if a.klass.type == Pango.AttrType.LETTER_SPACING] == [512]
        pos = layout.index_to_pos(4)
        assert painter.link_at(w, node.rect[0]+(pos.x+pos.width/2)/Pango.SCALE, top+10) == ("/a", 0)
        assert w.table_font(tracking=-.25) and width(w) == natural - 1.25
        assert w.table_font() and width(w) == natural and w.measured_rows() == original
    with connect(scene, preview=saved, state=state, measured=original) as w:
        assert not w.table_font(tracking=.5) and w.measured_rows() == packet
    with connect(scene, preview=raw, state=state, measured=packet) as w:
        assert w.measured_rows() == original

    with closing(Display(scene, page=snapshot())) as page:
        w = page.window
        assert w.table_font(13, 440, 16, -.04)
        live = bind(w)
        data = b"|A|\n|-|\n" + b"|small|\n"*96
        assert live.append(w, 0, data)
        assert live.append(w, len(data), b"|tracked sample|\n")
        compact = width(w)
        assert w.table_font(13, 440, 16, .25)
        assert abs(width(w)-compact-14*.29) < 1/64


def table_font(scene):
    from host import TEXT, RGBA_TEXT

    def labels(w):
        return [op[6:] for op in w.commands
                if op[1] in (TEXT, RGBA_TEXT) and 27 <= w.tree[op[0]].kind <= 29]

    doc = "|[Name](/a)|\n|-|\n|[Value](/b) `abc`|\n"
    raw = snapshot(40).replace(b'  61 40 "user" "Prompt 40"',
                               b'  61 40 "assistant" ' + json.dumps(doc).encode())
    saved = raw + b"table markdown_table_font {\nsize weight line_height\n13250 500 19750\n}\n"
    with connect(scene, preview=raw) as w:
        original, state = w.measured_rows(), w.handover()
        assert not w.table_font()
        assert w.table_font(13.25, 500, 19.75)
        assert labels(w) == [(13568, 670, -20224), (13568, 500, -20224)]
        packet = w.measured_rows()
        assert struct.unpack_from("<I", packet, 4)[0] & 4194304
        assert struct.unpack_from("<fff", packet, 8) == (13.25, 500, 19.75)
        assert w.table_colors(header_text=0x112233ff)
        assert w.table_header_weight(600)
        assert labels(w) == [(13568, 600, -20224), (13568, 500, -20224)]
        layouts = [layout for n, _, layout, _ in draw(scene, w).links if 27 <= n.kind <= 29]
        assert [layout.get_font_description().get_size() for layout in layouts] == [13568, 13568]
        assert [int(layout.get_font_description().get_weight()) for layout in layouts] == [600, 500]
        assert w.table_header_weight() and w.table_font() and w.measured_rows() == original
    with connect(scene, preview=saved, state=state, measured=original) as w:
        assert not w.table_font(13.25, 500, 19.75)
        assert w.measured_rows() == packet
    with connect(scene, preview=raw, state=state, measured=packet) as w:
        assert w.measured_rows() == original

    with closing(Display(scene, page=snapshot())) as page:
        w = page.window
        w.send(16, x=1200, y=460)
        assert bind(w).append(w, 0, b"|Header|\n|-|\n" + b"|body|\n"*120)
        for size, leading in ((10, 14), (20, 30), (14, 22.4)):
            assert w.table_font(size, 400, leading)
            rows = [n for n in w.tree if n.kind == 26]
            step = round(leading*64)/64 + 12.5
            assert len(rows) == max(33, 2 + int(460*5/step))
            assert all(n.rect[3] == step-.5 for n in rows)
            assert next(n.rect[3] for n in w.tree if n.kind == 24) == step*121+.5


def table_min_column(scene):
    def widths(w):
        return [n.rect[2] for n in w.tree if 27 <= n.kind <= 29][:2]

    # Both long words are in the body, beyond the mounted header.
    body = "|" + "m"*35 + "|" + "w"*35 + "|\n"
    doc = "|A|B|\n|-|-|\n" + body + "|one|two|\n"*96
    raw = snapshot(40).replace(b'  61 40 "user" "Prompt 40"',
                               b'  61 40 "assistant" ' + json.dumps(doc).encode())
    saved = raw + b"table markdown_table_min_column {\nmillipoints\n280250\n}\n"
    with connect(scene, preview=raw) as w:
        original, state = w.measured_rows(), w.handover()
        assert not w.table_min_column()
        assert w.table_min_column(280.25) and widths(w) == [280.25, 280.25]
        packet = w.measured_rows()
        assert struct.unpack_from("<I", packet, 4)[0] & 2097152
        assert struct.unpack_from("<f", packet, 8)[0] == 280.25
        assert w.table_min_column(-1) and not w.table_min_column(0)
        for value in (float("inf"), float("-inf"), float("nan")):
            assert not w.table_min_column(value)
        assert w.table_min_column() and w.measured_rows() == original
    with connect(scene, preview=saved, state=state, measured=original) as w:
        assert not w.table_min_column(280.25)
        assert w.measured_rows() == packet
        assert widths(w) == [280.25, 280.25]
    with connect(scene, preview=raw, state=state, measured=packet) as w:
        assert w.measured_rows() == original

    with closing(Display(scene, page=snapshot())) as page:
        w = page.window
        assert w.table_min_column(280.25)
        assert bind(w).append(w, 0, doc.encode())
        assert widths(w) == [280.25, 280.25]
        assert w.markdown_dialect(scroll_wide=True, table_text_width=240)
        fixed = widths(w)
        assert min(fixed) > 280.25
        assert w.table_min_column(0) and widths(w) == fixed


def motion_fields(motion):
    return dict(html_as_text=False, hard_breaks=False, autolink=True, autolink_code=False,
                  math_allow_suffix=False, missing_image="glyph", stream_tables=True,
                  table_tabular_figures=True, table_widest_first=False, table_full_width=False,
                  table_column_rules=-1, table_flush_left=False, table_column_align=True,
                  table_pad_x=10000, table_pad_y=6000, table_head_pad_x=10000, table_head_pad_y=6000,
                  table_row_hover=-1, scroll_wide=True, table_fade=24000, table_text_width=416000,
                  prose_width=0, prose_center=False, dir_tentative=0, wrap_anywhere=False, wrap_code=False,
                  wide_fade=12000, shortcut_keycaps=True, inline_code_pad=3500, inline_code_scale=900,
                  inline_code_weight=400, streaming_motion=motion)


def windowed_rows(scene):
    options = dict(stream_tables=True, scroll_wide=True, table_text_width=416,
                   table_growth=True, windowed_rows=True)
    fields = dict(motion_fields(True), table_growth=True, windowed_cards=False, windowed_rows=True)
    doc = b"|H|V|\n|---|---|\n" + b"".join(f"|{j:03}|two|\n".encode() for j in range(92))
    chunk = b"".join(f"|{j:03}|two|\n".encode() for j in range(92, 104))

    def geometry(w):
        table = next(n for n in w.tree if n.kind == 37)
        return table.rect[3]*64, w.scroll[0]

    # Rune's 392 point viewport, 45 saved turns and 34 measured body rows.
    # The remaining rows use 34.9 points until they enter the measured window.
    for held in (False, True):
        raw = dialect_scene(snapshot(45), fields) if held else snapshot(45)
        with closing(Display(scene, page=raw)) as page:
            w = page.window
            w.send(16, x=1200, y=650)
            assert w.markdown_dialect(**options) == (not held)
            live = bind(w)
            assert live.append(w, 0, doc)
            assert geometry(w) == (207771, 460027)
            if held:
                w.send(17, 1, 340, 290)
                assert geometry(w) == (207771, 456955)
            assert live.append(w, len(doc), chunk)
            expected = ((234576, 460027), (234578, 460164), (234579, 460380))
            if held:
                expected = ((234577, 456956), (234579, 456956), (234580, 456956))
            for frame, pair in enumerate(expected):
                if frame:
                    assert w.table_motion(..., 16000) == (True, True)
                assert geometry(w) == pair
            for _ in range(120):
                if not w.table_motion(..., 16000)[1]:
                    break
            else:
                raise AssertionError("windowed table did not settle")
            assert geometry(w) == ((234580, 456956) if held else (234579, 486835))
            assert w.markdown_dialect(**dict(options, windowed_rows=False))
            assert geometry(w)[0] == (35.40625 + 104*34.90625)*64


    # A single append longer than the initial overscan needs more rows
    # as the clip opens, even without a second append or a wheel event.
    with closing(Display(scene, page=snapshot(45))) as page:
        w = page.window
        w.send(16, x=1200, y=650)
        assert w.markdown_dialect(**options)
        live = bind(w)
        start = doc + chunk[:-len(b"|103|two|\n")]
        extra = b"".join(f"|{j:03}|two|\n".encode() for j in range(103, 158))
        assert live.append(w, 0, start)
        assert live.append(w, len(start), extra)
        for _ in range(400):
            if not w.table_motion(..., 16000)[1]:
                break
        else:
            raise AssertionError("long append did not settle")
        assert geometry(w) == (355210, 607466)


def windowed_cards(scene):
    from host import RGBA_FILL

    options = dict(stream_tables=True, scroll_wide=True, table_text_width=416,
                   table_growth=True, windowed_cards=True)
    fields = dict(motion_fields(True), table_growth=True, windowed_cards=True)
    for count in (32, 33, 64, 300):
        raw = dialect_scene(snapshot(45), fields)
        with closing(Display(scene, page=raw)) as page:
            w = page.window
            w.send(16, x=1200, y=650)
            assert not w.markdown_dialect(**options)
            w.table_card(dark=True)
            w.table_colors(rules=0x224488ff)
            doc = "|H|V|\n|---|---|\n" + "".join(f"|{j:03}|{'two'*9}|\n" for j in range(count))
            assert bind(w).append(w, 0, doc.encode())
            for _ in range(40):
                w.table_motion(..., 16000)
            vp = next(n for n in w.tree if n.key == "thread-61/conversation")
            tail = next(n for n in w.tree if n.text == f"{count-1:03}")
            index = w.tree[tail.parent].parent
            row = w.tree[index]
            # Rune's 392 point viewport includes a two point bottom inset.
            height = 37 if count > 32 else 36
            assert (row.rect[1]-vp.rect[1], row.rect[3]) == (390-height, height)
            if count <= 33:
                first = next(n for n in w.tree if n.text == "000")
                assert w.tree[w.tree[first.parent].parent].rect[3] == 73-height
            rules = [op for op in w.commands if op[0] == index and op[1] == RGBA_FILL
                     and op[6:] == (128, 0x224488, 255)]
            assert [op[4] for op in rules] == ([row.rect[1]*128] if count > 32 else [])
            assert w.markdown_dialect(**dict(options, windowed_cards=False))
            w.table_card(dark=True)
            for _ in range(60):
                w.table_motion(..., 16000)
            assert [n for n in w.tree if n.kind == 26][-1].rect[3] == 36


def streaming_bottom(scene):
    from host import GROWTH_PUSH

    def position(slot):
        pane = next(n for n in w.tree if n.key == f"thread-{61+slot}/conversation")
        table = [n for n in w.tree if n.kind == 37][slot]
        shown = next((op[3]/64 for op in w.commands
                      if op[0] == table.ordinal and op[1] == GROWTH_PUSH), table.rect[3])
        return table.rect[1] + shown - pane.rect[1] - pane.rect[3]

    row = b"|one|two|\n"
    doc = b"|H|V|\n|---|---|\n" + row*12
    for count in (1, 45):
        with closing(Display(scene, page=snapshot(count))) as page:
            w = page.window
            w.send(16, x=1200, y=650)
            w.markdown_dialect(stream_tables=True, scroll_wide=True, table_text_width=416, table_growth=True)
            left, right = bind(w), bind(w, 2, 62, OTHER)
            assert left.append(w, 0, doc) and right.append(w, 0, doc)
            start = w.scroll.copy()
            assert left.append(w, len(doc), row*4)
            assert right.append(w, len(doc), row*2)
            assert w.scroll == start
            assert position(0) == position(1) == 0
            for _ in range(7):
                w.table_motion(..., 16000)
                assert position(0) == position(1) == 0
            assert w.scroll[0] == start[0] + 3316
            w.send(17, 1, 340, 290)
            held = w.scroll[0]
            assert held == start[0] + 3316 - 48*64
            assert left.append(w, len(doc) + len(row)*4, row*2)
            w.table_motion(..., 1000000)
            assert w.scroll[0] == held and position(1) == 0
            for _ in range(6):
                w.send(17, 0, 340, 290)
            assert position(0) == 0 and w.scroll[0] == start[0] + 6*2234


def streaming_growth(scene):
    from host import GROWTH_PUSH, GROWTH_POP

    options = dict(stream_tables=True, scroll_wide=True, table_text_width=416, table_growth=True)
    start = b"|H|V|\n|---|---|\n|one|two|\n"
    row = b"|more|two|\n"
    for saved in (False, True):
        raw = dialect_scene(snapshot(), dict(motion_fields(True), table_growth=True)) if saved else snapshot()
        with closing(Display(scene, page=raw)) as page:
            w = page.window
            w.send(16, x=1200, y=900)
            assert w.markdown_dialect(**options) == (not saved)
            live = bind(w)
            assert live.append(w, 0, start)
            assert live.append(w, len(start), row)
            # Rune's default GrowthSpec for an ordinary Markdown child.
            for height, ramp in ((4500, 0), (4560, 17613), (4695, 18637), (4878, 19251)):
                masks = [op for op in w.commands if op[1] == GROWTH_PUSH]
                assert len(masks) == sum(op[1] == GROWTH_POP for op in w.commands) == 1
                assert masks[0][3:5] == (height, ramp)
                assert w.table_motion(..., 16000) == (True, True)
            assert w.markdown_dialect(**options, streaming_motion=False)
            assert not any(op[1] == GROWTH_PUSH for op in w.commands)
            assert w.table_motion(..., 16000) == (False, False)
            try:
                w.markdown_dialect(table_growth=1)
            except TypeError:
                pass
            else:
                raise AssertionError("integer growth setting accepted")


def streaming_motion_preference(scene):
    from types import SimpleNamespace
    from host import TASK_TICK, TASK_ENTER, TASK_EXIT, BLOCK_EXIT

    fields = motion_fields(False)
    options = dict(stream_tables=True, scroll_wide=True, table_text_width=416)

    def header():
        return next(n.rect[2] for n in w.tree if n.kind == 25)

    def still():
        assert not any(op[1] in (TASK_TICK, TASK_ENTER, TASK_EXIT, BLOCK_EXIT) for op in w.commands)
        assert w.table_motion(..., 16000) == (False, False)

    for saved in (False, True):
        raw = dialect_scene(snapshot(), fields) if saved else snapshot()
        with closing(Display(scene, page=raw)) as page:
            w = page.window
            w.send(16, x=1200, y=900)
            assert w.markdown_dialect(**options, streaming_motion=False) == (not saved)
            live = bind(w)
            head = b"|A|B|\n|-|-|\n|short|two|\n"
            partial = b"|" + b"m"*80 + b"|two|"
            assert live.append(w, 0, head)
            old = header()
            assert live.append(w, len(head), partial)
            assert header() == old
            still()
            assert live.append(w, len(head+partial), b"\n")
            assert header() > 1000
            still()
            assert w.markdown_dialect(**options)
            chunk = b"|" + b"m"*120 + b"|two|\n"
            assert live.append(w, len(head+partial)+1, chunk)
            assert w.table_motion(..., 16000) == (True, True)
            mid = header()
            assert w.markdown_dialect(**options, streaming_motion=False)
            assert header() > mid
            still()
            assert not w.markdown_dialect(**options, streaming_motion=False)

    with closing(Display(scene, page=snapshot())) as page:
        w = page.window
        assert w.markdown_dialect(streaming_motion=False)
        rows = w.measured_rows()
        assert w.markdown_dialect() and w.measured_rows() == rows
        assert w.markdown_dialect(streaming_motion=False)
        live = bind(w)
        assert live.append(w, 0, b"plain")
        still()
        assert live.batch(w, b"\n\n# More"+struct.pack("<III", 0, 5, 0), False)
        still()
        batch = b"\n\n- [ ] item"+struct.pack("<III", 0, 13, 0)
        assert live.poll(w, SimpleNamespace(seconds=None, review=None, batch=batch), False, False)
        still()
        assert w.markdown_dialect()
        assert live.append(w, 25, b"\n\n# Next")
        assert w.entering_tasks
        try:
            w.markdown_dialect(streaming_motion=1)
        except TypeError:
            pass
        else:
            raise AssertionError("integer motion setting accepted")


def streaming_table_rtl(scene):
    from host import TABLE_BAR

    def viewport():
        return next(n.rect for n in w.tree if n.kind == 37)

    def header():
        return next(n.rect for n in w.tree if n.kind == 25)

    def thumb():
        return next(op for op in w.commands if op[1] == TABLE_BAR)

    prefix = "|א|ב|\n|---|---|\n".encode()
    extra = b"|" + b"m"*80 + b"|two|\n"
    for count in (5, 48):
        with closing(Display(scene, page=snapshot())) as page:
            w = page.window
            w.send(16, x=1200, y=900)
            assert w.markdown_dialect(scroll_wide=True, table_text_width=416, stream_tables=True)
            assert w.table_scroll_bar(0x123456cc, 0xabcdefee)
            handle = bind(w)
            doc = prefix + b"|" + b"m"*count + b"|two|\n"
            assert handle.append(w, 0, doc)
            x, y, width, _ = viewport()
            left = x + width - 416
            w.table_motion((left+386, y+66), 384000)
            if count == 48:
                assert w.table_bar_pointer("press", left+386, y+66)
            assert handle.append(w, len(doc), extra)
            assert w.table_motion(..., 16000) == (True, True)
            vx, _, vw, _ = viewport()
            hx, _, hw, _ = header()
            assert abs(hx+hw+.5-vx-vw) <= 1/64
            if count == 5:
                assert vw < 416 and thumb()[8] > 0
                assert abs(thumb()[5]/128-105.5) <= 1/64
            else:
                w.table_motion(..., 16000)
                assert w.table_bar_pointer("move", left+320, y+70)
                w.table_motion(..., 16000)
                # Rune uses the live travel and the right-relative grip.
                assert abs(header()[0]-left+289.421875) <= 1/64
                assert abs(thumb()[3]/128-left-146.75) <= 1/64
                assert w.table_bar_pointer("release", left+320, y+70)
            changed, pending = w.table_motion(..., 1500000)
            assert changed
            if pending:
                assert w.table_motion(..., 500000) == (True, False)
            assert w.table_motion(..., 16000) == (False, False)


def streaming_row_entry(scene):
    # Rune mounts each new row at its measured width. Already mounted
    # cells spring independently unless the old viewport excluded them.
    def row(a, b):
        return b"|" + b"m"*a + b"|" + b"m"*b + b"|\n"

    def cells():
        return [n.rect[2] for n in w.tree if n.kind == 27]

    with closing(Display(scene, page=snapshot())) as page:
        w = page.window
        w.send(16, x=1200, y=900)
        w.markdown_dialect(scroll_wide=True, table_text_width=416, stream_tables=True)
        handle = bind(w)
        head = b"|H|V|\n|---|---|\n" + row(4, 4)
        assert handle.append(w, 0, head)
        initial = cells()
        assert handle.append(w, len(head), row(70, 8))
        mounted = cells()
        assert mounted[:4] == initial
        assert mounted[4] > 800 and mounted[5] > initial[1]
        for _ in range(4):
            assert w.table_motion(..., 16000) == (True, True)
        middle = cells()
        assert 416 < middle[0] < mounted[4] and middle[4:] == mounted[4:]
        assert handle.append(w, len(head + row(70, 8)), row(80, 20) + row(60, 12))
        next_frame = cells()
        assert next_frame[:6:2] == middle[::2]
        assert next_frame[6] == next_frame[8] > mounted[4]
        assert len(set(next_frame[1::2])) == 1 and next_frame[1] > mounted[5]
        assert w.table_motion(..., 16000) == (True, True)
        current = cells()
        assert middle[0] < current[0] < current[4] < current[6]
        assert current[4] > middle[4]
        assert w.table_motion(..., 1000000) == (True, False)
        assert cells() == next_frame[-2:]*5


def streaming_table_motion(scene):
    from host import TABLE_BAR, TASK_TICK

    def widths():
        return [node.rect[2] for node in w.tree if node.kind == 27][:2]

    def ticks():
        return sum(op[1] == TASK_TICK for op in w.commands)

    head = b"|A|B|\n|-|-|\n|short|two|\n"
    chunk = b"|" + b"m"*80 + b"|two|"
    for overlay in (False, True):
        with closing(Display(scene, page=snapshot())) as page:
            w = page.window
            w.send(16, x=1200, y=900)
            assert w.markdown_dialect(scroll_wide=True, table_text_width=416, stream_tables=True)
            if overlay:
                assert w.table_scroll_bar(0x123456cc, 0xabcdefee)
            handle = bind(w)
            assert handle.append(w, 0, head)
            initial = widths()
            assert handle.append(w, len(head), chunk)
            assert widths() == initial and not ticks()
            assert handle.append(w, len(head+chunk), b"\n")
            assert widths() == initial and ticks() == 1
            assert w.table_motion(..., 16000) == (True, True)
            first = widths()
            assert initial[0] < first[0] and first[1] == initial[1]
            more = b"|" + b"m"*105 + b"|two|\n"
            assert handle.append(w, len(head+chunk)+1, more)
            assert widths() == first
            assert w.table_motion(..., 16000) == (True, True)
            second = widths()
            assert first[0] < second[0]
            assert w.table_motion(..., 1000000) == (True, False)
            assert widths()[0] > second[0] and not ticks()
            assert any(op[1] == TABLE_BAR for op in w.commands) == overlay
            assert w.table_motion(..., 16000) == (False, False)
            assert handle.clear(w)
            assert not handle.append(w, 0, head)
            assert not widths() and not ticks()


def table_scroll_bar(scene):
    from host import TABLE_BAR

    def thumbs():
        return [op for op in w.commands if op[1] == TABLE_BAR]

    def center():
        x, y, width, height = thumbs()[0][3:7]
        return (x + width/2)/128, (y + height/2)/128

    colors = 0x123456cc, 0xabcdefee
    doc = b"|A|B|\n|-|-|\n|" + b"m"*120 + b"|[last](/end)|\n"
    saved = b"table markdown_table_scroll_bar {\nthumb thumb_hover\n%d %d\n}\n" % colors
    for settings in (b"", saved):
        with closing(Display(scene, page=snapshot()+settings)) as page:
            w = page.window
            w.send(16, x=1200, y=600)
            assert bind(w).append(w, 0, doc+b"\n"+doc)
            assert w.markdown_dialect(scroll_wide=True, table_text_width=240)
            layout = w.measured_rows()
            assert w.table_scroll_bar(*colors) == (not settings)
            assert w.measured_rows() == layout
            first, second = thumbs()
            assert first[6] == 512 and first[8] == second[8] == 0
            x, y = center()
            w.table_motion((x, y-3), 140000)
            assert not w.table_bar_pointer("press", x, y-3)
            w.table_motion(..., 200000)
            assert thumbs()[0][7:] == (colors[1] >> 8, 238)
            assert not w.table_bar_pointer("press", x+100, y)
            assert w.table_bar_pointer("press", x, y-3)
            assert w.table_bar_pointer("move", 2000, -10)
            assert thumbs()[0][3] > first[3] and thumbs()[1] == second
            assert not w.table_scroll(x, y, -10)
            assert w.table_bar_pointer("cancel")
            assert not w.table_bar_pointer("move", x, y)
            w.table_motion(None, 800000)
            assert thumbs()[0][8] == 204
            w.table_motion(..., 200000)
            assert thumbs()[0][8] == 0
            assert w.table_scroll(x, y, 50)
            assert w.table_bar_pointer("press", *center())
            assert w.table_bar_pointer("move", -50, -50)
            assert thumbs()[0][3] == first[3]
            assert w.table_bar_pointer("release", -50, -50)
            assert w.table_bar_pointer("press", *center())
            assert w.table_scroll_bar() and not thumbs()
            assert not w.table_bar_pointer("move", x, y)
            assert w.table_scroll_bar(*colors) and thumbs()[0][8] == 0
            assert not w.table_bar_pointer("press", *center())


def table_presets(scene):
    from host import RGBA_TEXT, TABLE_BODY, TABLE_SHADOW, TASK_PAINT

    def table(w):
        return next(n for n in w.tree if n.kind == 24)

    def card(w):
        return [op for op in w.commands if op[1] in (TABLE_BODY, TABLE_SHADOW)]

    doc = "before\n\n|A|B|\n|-|-|\n|one|two|\n|three|four|\n\nafter"
    raw = snapshot(40).replace(b'  61 40 "user" "Prompt 40"',
                               b'  61 40 "assistant" ' + json.dumps(doc).encode())
    dark = raw + b"table markdown_table_card {\ndark\n1\n}\n"
    like = dict(size=13.25, weight=500, line_height=19.75, tracking=.25,
                row_height=31.5, cell_pad=7.25, rule=0x123456aa, header_text=0x56789aff)
    adapted = dark + (f"table markdown_table_like {{\nsize weight line_height tracking row_height cell_pad rule header_text\n"
                      f"13250 500 19750 250 31500 7250 {like['rule']} {like['header_text']}\n}}\n").encode()
    with connect(scene, preview=raw) as w:
        original, state = w.measured_rows(), w.handover()
        assert w.table_card() and not w.table_card()
        packet = w.measured_rows()
        before, after = [n.rect for n in w.tree if n.text in ("before", "after")]
        x, y, width, height = table(w).rect
        assert (width, height) == (526, 109)
        assert y-before[1]-before[3] == after[1]-y-height == 16
        assert [op[7:] for op in card(w)] == [(0x1c1d20, (512 << 8) | 255), (0xffffff, 13), (0, 107)]
        assert w.table_card(False) and w.measured_rows() == packet
        assert [op[7:] for op in card(w)] == [(0xffffff, (512 << 8) | 255), (0, 26), (0x12161f, 41)]
        assert w.table_like(**like) and not w.table_like(**like) and not card(w)
        copied = w.measured_rows()
        assert table(w).rect[2:] == (width, 96.5)
        assert [op[7] for op in w.commands if op[1] == TASK_PAINT and op[0] == table(w).ordinal] == [0x123456]
        assert w.table_outline(None) and w.table_card() and w.table_like(**like)
        assert table(w).rect[2:] == (width, 96)
        assert not [op for op in w.commands if op[1] == TASK_PAINT and op[0] == table(w).ordinal]
        draw(scene, w)
    with connect(scene, preview=dark, state=state, measured=original) as w:
        assert w.measured_rows() == packet and not w.table_card()
    with connect(scene, preview=adapted, state=state, measured=packet) as w:
        assert w.measured_rows() == copied and not w.table_like(**like)
        assert w.table_like(**dict(like, row_height=1))
        assert table(w).rect[3] == 61.25
        assert {op[4] & 0xffffffff for op in w.commands if op[1] == RGBA_TEXT} == {like["header_text"]}


def table_body(scene):
    from host import BODY_CLIP, BODY_POP, RGBA_FILL, TABLE_BODY, TABLE_DRAW, TABLE_SHADOW

    def layers(w):
        return [op for op in w.commands if TABLE_BODY <= op[1] <= BODY_POP]

    fill = 0xabcdefef
    shadows = ((0, 1, 2, 0, 0x12345680, False), (0, 0, 0, .5, 0xabcdef44, True),
               (-2.5, 1, 3, 1, 0x11223340, False))
    doc = "|A|B|\n|-|-|\n|one|two|\n|three|four|\n"
    raw = snapshot(40).replace(b'  61 40 "user" "Prompt 40"',
                               b'  61 40 "assistant" ' + json.dumps(doc).encode())
    saved = raw + f"table markdown_table_body {{\nfill radius\n{fill} 4000\n}}\n".encode()
    saved += b"table markdown_table_shadows {\nx y blur spread color inset\n"
    for x, y, blur, spread, color, inset in shadows:
        saved += f"{int(x*1000)} {y*1000} {blur*1000} {int(spread*1000)} {color} {int(inset)}\n".encode()
    saved += b"}\n"
    with connect(scene, preview=raw) as w:
        original, state = w.measured_rows(), w.handover()
        assert w.table_body(fill, 4, shadows) and not w.table_body(fill, 4, shadows)
        packet = w.measured_rows()
        assert struct.unpack_from("<I", packet, 4)[0] & (1 << 25)
        assert w.table_body(0, 0) and w.measured_rows() == packet
        assert w.table_body() and not w.table_body() and not layers(w)
        assert w.measured_rows() == original
    with connect(scene, preview=saved, state=state, measured=original) as w:
        assert w.measured_rows() == packet and not w.table_body(fill, 4, shadows)
        assert w.table_colors(rules=0x224488ff, header_rule=0x336699ff, header_fill=0x112233ff)
        ops = layers(w)
        assert [op[1] for op in ops] == [TABLE_BODY, TABLE_SHADOW, TABLE_SHADOW, TABLE_SHADOW,
                                        TABLE_DRAW, BODY_CLIP, BODY_POP]
        assert ops[0][3:7] == ops[-2][3:7] and ops[-2][7] == 512
        for op, (x, y, blur, spread, color, inset) in zip(ops[1:4], shadows, strict=True):
            assert op[3:] == (x*128, y*128, blur*128, spread*128, color >> 8, (color & 255)+256*inset)
        rule, = [op for op in w.commands if op[1] == RGBA_FILL and w.tree[op[0]].kind in (25, 26)]
        assert rule[6:] == (128, 0x224488, 255)
        draw(scene, w)
    with connect(scene, preview=raw, state=state, measured=packet) as w:
        assert w.measured_rows() == original


def table_frame(scene):
    from host import BOTTOM_FILL, PUSH, TASK_PAINT

    def layers(w):
        return [op for op in w.commands if op[1] == TASK_PAINT and w.tree[op[0]].kind in (24, 37)]

    def size(w):
        return next(n.rect[2:] for n in w.tree if n.kind == 24)

    fill, ring = 0x112233ff, 0x55667780
    doc = "|A|B|\n|-|-|\n|one|two|\n"
    raw = snapshot(40).replace(b'  61 40 "user" "Prompt 40"',
                               b'  61 40 "assistant" ' + json.dumps(doc).encode())
    framed = raw + f"table markdown_table_frame {{\nfill ring pad\n{fill} {ring} 3250\n}}\n".encode()
    with connect(scene, preview=raw) as w:
        original, state = w.measured_rows(), w.handover()
        width, height = size(w)
        assert w.table_frame(fill, ring, 0) and not w.table_frame(fill, ring, .5)
        assert size(w) == (width, height)
        assert w.table_frame(fill, ring, 3.25)
        assert size(w) == (width+5.5, height+5.5)
        packet = w.measured_rows()
        assert struct.unpack_from("<I", packet, 4)[0] & (1 << 24)
        assert w.table_frame(0, 0, 3.25) and not layers(w) and w.measured_rows() == packet
        assert w.table_outline() and w.measured_rows() == original
        assert w.table_outline(None) and w.table_frame(fill, ring, 3.25)
        assert w.measured_rows() == packet
    with connect(scene, preview=framed, state=state, measured=original) as w:
        assert w.measured_rows() == packet and not w.table_frame(fill, ring, 3.25)
        for fixed in (False, True):
            if fixed:
                assert w.markdown_dialect(scroll_wide=True, table_text_width=300, table_row_hover=fill)
            bg, edge = layers(w)
            assert w.tree[bg[0]].kind == (37 if fixed else 24) and bg[:7] == edge[:7]
            assert bg[7:] == (fill >> 8, (768 << 10) | 255)
            assert edge[7:] == (ring >> 8, (768 << 10) | 512 | 128)
            clip = next(op for op in w.commands if op[0] == bg[0] and op[1] == PUSH)
            assert w.commands.index(edge) < w.commands.index(clip)
            draw(scene, w)
        x, y, width, height = next(n.rect for n in w.tree if n.kind == 26)
        assert w.table_motion((x+width/2, y+height/2))[0]
        assert [op[8] >> 8 for op in w.commands if op[1] == BOTTOM_FILL] == [352]
        draw(scene, w)
    with connect(scene, preview=raw, state=state, measured=packet) as w:
        assert w.measured_rows() == original


def table_outline(scene):
    from host import BOX, PUSH, RGBA_FILL, TASK_PAINT

    def table(w):
        return next(n for n in w.tree if n.kind == 24)

    def edges(w, verb):
        return [op for op in w.commands if op[1] == verb and w.tree[op[0]].kind in (24, 37)]

    doc = "|A|B|\n|-|-|\n" + "|one|two|\n"*96
    raw = snapshot(40).replace(b'  61 40 "user" "Prompt 40"',
                               b'  61 40 "assistant" ' + json.dumps(doc).encode())
    bare = raw + b"table markdown_table_outline {\ncolor\n-1\n}\n"
    with connect(scene, preview=raw) as w:
        original, state = w.measured_rows(), w.handover()
        size = table(w).rect[2:]
        assert w.table_outline(0) and not edges(w, BOX) and not edges(w, TASK_PAINT)
        assert w.measured_rows() == original and table(w).rect[2:] == size
        assert w.table_outline(None) and not w.table_outline(None)
        assert table(w).rect[2:] == (size[0]-1, size[1]-.5)
        packet = w.measured_rows()
        assert struct.unpack_from("<I", packet, 4)[0] & 1048576
        assert w.table_outline() and w.measured_rows() == original
    with connect(scene, preview=bare, state=state, measured=original) as w:
        assert w.measured_rows() == packet
        assert w.table_colors(rules=0x223344ff, header_rule=0xaabbccff)
        assert w.markdown_dialect(scroll_wide=True, table_text_width=300, table_full_width=True)
        assert all(op[7] == 0 for op in edges(w, PUSH))
        end, = edges(w, RGBA_FILL)
        x, y, width, height = table(w).rect
        assert end[3:7] == (128*x, 128*(y+height-.5), 128*width, 64)
        assert end[7:] == (0x223344, 255)
        assert w.table_outline(0xfedcba80)
        ring, = edges(w, TASK_PAINT)
        assert w.tree[ring[0]].kind == 37 and ring[7:] == (0xfedcba, (768 << 10) | 384)
        assert not edges(w, RGBA_FILL)
        draw(scene, w)
    with connect(scene, preview=raw, state=state, measured=packet) as w:
        assert w.measured_rows() == original


def table_colors(scene):
    from host import RGBA_FILL, RGBA_TEXT

    def bands(w):
        return [(op[7] << 8) | op[8] for op in w.commands
                if op[1] == RGBA_FILL and w.tree[op[0]].kind in (25, 26)]

    rule, first, fill = 0x2266afff, 0xed9e35bb, 0x67991177
    doc = "|[H](/a) `value`|\n|---|\n|row|\n|more|\n"
    raw = snapshot(40).replace(b'  61 40 "user" "Prompt 40"',
                               b'  61 40 "assistant" ' + json.dumps(doc).encode())
    raw += (f"table markdown_table_colors {{\nrules header_rule header_fill header_text\n"
            f"{rule} -1 {fill} -1\n}}\n").encode()
    with connect(scene, preview=raw) as w:
        assert bands(w) == [fill, rule, rule]
        tree, history = w.tree, w.measured_rows()
        style = dict(rules=rule, header_rule=first, header_fill=fill, header_text=0x91234a00)
        assert w.table_colors(**style) and not w.table_colors(**style)
        assert bands(w) == [fill, first, rule]
        assert [op[4] & 0xffffffff for op in w.commands if op[1] == RGBA_TEXT] == [style["header_text"]]
        attrs = draw(scene, w).links[-1][2].get_attributes().to_string()
        assert "0 1 foreground-alpha 65535" in attrs and "1 4294967295 foreground-alpha 1" in attrs
        assert w.table_colors(rules=rule, header_rule=0, header_fill=0)
        assert bands(w) == [rule]
        assert w.table_colors() and not bands(w)
        assert w.tree == tree and w.measured_rows() == history

    with closing(Display(scene, page=snapshot())) as page:
        w = page.window
        w.send(16, x=1200, y=460)
        assert w.table_colors(rules=rule, header_rule=first)
        live = bind(w)
        assert live.append(w, 0, doc.encode())
        assert bands(w) == [first, rule]
        assert live.append(w, len(doc.encode()), b"|more|\n" * 96)
        assert 0 < len(bands(w)) < 98 and set(bands(w)) == {rule}


def table_rules(scene):
    import cairo
    from host import RGBA_FILL
    from paint import Painter

    def rules(w):
        return [op for op in w.commands if op[1] == RGBA_FILL]

    def pixels(w):
        width, height = w.tree[0].rect[2:]
        surface = cairo.ImageSurface(cairo.FORMAT_ARGB32, int(width), int(height))
        Painter(scene).draw(cairo.Context(surface), w)
        surface.flush()
        return bytes(surface.get_data())

    # A one-em estimate per RTL letter pushes the following rule too far.
    with closing(Display(scene, page=snapshot())) as page:
        w = page.window
        assert bind(w).append(w, 0, "|אאאא|.|الاسم|אל|زه|.|\n|-|-|-|-|-|-|\n|.|אאאא|1234|.|.|السلام عليكم|\n".encode())
        widths = [n.rect[2] for n in w.tree if n.kind == 27]
        assert len(widths) == 12 and widths[:6] == widths[6:]
        assert abs(widths[3]-(1397+1171-41)*14/2048) <= 1/64
        for actual, units in zip(widths[:2], (1397, 1286), strict=True):
            assert abs(actual-4*units*14/2048) <= 1/64
        with (HERE / "build/desktop.faces").open("rb") as faces:
            if int.from_bytes(faces.read(4), "little") == 5:
                assert abs(widths[2]-36.328125) <= 1/64
                assert abs(widths[4]-11.234375) <= 1/64
                assert abs(widths[5]-64.09375) <= 1/64

    color = 0x3366ccff
    for first, rtl in (("Name", False), ("الاسم", True)):
        source = f"|{first}|Score|Status|\n|:---|:---:|---:|\n|alpha|98|ok|\n|beta|100|done|\n".encode()
        with closing(Display(scene, page=snapshot())) as page:
            w = page.window
            assert bind(w).append(w, 0, source)
            assert not rules(w)
            # Compare the same settled table before and after changing rules.
            w.table_motion(..., 1000000)
            assert not w.entering_tasks
            for full in (False, True):
                w.markdown_dialect(table_full_width=full)
                plain, before = w.tree, pixels(w)
                assert w.markdown_dialect(table_column_rules=color, table_full_width=full)
                assert not w.markdown_dialect(table_column_rules=color, table_full_width=full)
                assert plain == w.tree and before != pixels(w)
                lines = rules(w)
                assert len(lines) == 6
                for i, _, _, x, y, width, height, rgb, alpha in lines:
                    row = w.tree[i]
                    assert row.kind in (25, 26) and (width, rgb, alpha) == (64, color >> 8, 255)
                    assert (y, height) == tuple(v*128 for v in row.rect[1::2])
                    cells = [cell.rect for cell in w.tree if cell.parent == i]
                    edges = [left+(size-.5 if rtl else 0) for left, _, size, _ in cells[1:]]
                    assert min(abs(x/128-edge) for edge in edges) <= 1/64
                assert w.markdown_dialect(table_widest_first=True, table_full_width=full,
                                          table_column_rules=color)
                assert len(rules(w)) == 6
                assert all(abs(a[3]-b[3]) <= 2 for a, b in zip(lines, rules(w), strict=True))
                assert w.markdown_dialect(table_full_width=full, table_column_rules=0xffffff00)
                assert pixels(w) == before
            for bad in (-1, True, "red", 1 << 32):
                try:
                    w.markdown_dialect(table_column_rules=bad)
                except ValueError:
                    continue
                raise AssertionError(bad)

    options = dict(html_as_text=False, hard_breaks=False, autolink=True, autolink_code=False,
                   math_allow_suffix=False, missing_image="glyph", stream_tables=False,
                   table_tabular_figures=True, table_widest_first=False, table_full_width=False,
                   table_column_rules=0xffffffff)
    raw = dialect_scene(snapshot(), options)
    with closing(Display(scene, page=raw)) as page:
        w = page.window
        assert not w.markdown_dialect(**options)
        assert bind(w).append(w, 0, b"|Only|\n|---|\n|one|\n")
        assert not rules(w)
    with closing(Display(scene, page=snapshot())) as page:
        w = page.window
        w.send(16, x=1200, y=460)
        assert bind(w).append(w, 0, b"|a|b|\n|-|-|\n" + b"|one|two|\n"*1200)
        before = w.tree
        assert w.markdown_dialect(table_column_rules=0)
        assert w.tree == before and 1 < len(rules(w)) <= 69
        assert all(op[-2:] == (0, 0) for op in rules(w))


def table_widths(scene):
    from host import TEXT

    options = dict(html_as_text=False, hard_breaks=False, autolink=True, autolink_code=False,
                   math_allow_suffix=False, missing_image="glyph", stream_tables=True,
                   table_tabular_figures=True, table_widest_first=True, table_full_width=True)
    dialect_history(scene, options)

    def columns(w):
        cells = [(n.rect[0], n.rect[2]) for n in w.tree if 27 <= n.kind <= 29]
        assert cells and cells == cells[:3]*(len(cells)//3)
        return cells[:3]

    for first, rtl in (("A", False), ("אב", True)):
        with closing(Display(scene, page=snapshot())) as page:
            w = page.window
            handle = bind(w)
            header = f"|{first}|B|C|\n|:-|:-:|-:|\n".encode()
            assert handle.append(w, 0, header + b"|one two|333|4444|\n")
            natural = columns(w)
            assert w.markdown_dialect(table_full_width=True)
            expanded = columns(w)
            assert all(a[1] < b[1] for a, b in zip(natural, expanded))
            assert w.markdown_dialect(**options)
            assert not w.markdown_dialect(**options)
            for j, ((x, width), (_, base), (left, room)) in enumerate(zip(columns(w), natural, expanded)):
                align = 2-j if rtl else j
                assert width == base and abs(x-left-(room-width)*align/2) <= 1/32
            flags = [f for i, v, _, _, _, f, *_ in w.commands if v == TEXT and w.tree[i].kind == 28]
            assert flags and all(f & 32 for f in flags)
            draw(scene, w)
            assert w.markdown_dialect() and columns(w) == natural
            assert handle.clear(w)
            row = b"|one two|" + b"three four five "*4 + b"|" + b"six seven "*4 + b"|\n"
        with closing(Display(scene, page=snapshot())) as page:
            w = page.window
            handle = bind(w)
            w.send(16, x=1200, y=460)
            assert handle.append(w, 0, header + row*100)
            assert sum(n.kind == 26 for n in w.tree) < 100
            assert columns(w)[0][1] < natural[0][1]
            assert w.markdown_dialect(table_widest_first=True)
            short, middle, end = columns(w)
            assert short[1] == natural[0][1] and abs(middle[1]-end[1]) <= 1/64
            assert handle.clear(w)


def table_figures(scene):
    from host import TEXT
    from paint import Pango, field_bank

    options = dict(html_as_text=False, hard_breaks=False, autolink=True, autolink_code=False,
                   math_allow_suffix=False, missing_image="glyph", stream_tables=True,
                   table_tabular_figures=False)
    # Four repeated glyphs at 14 points, with 2048 design units per em.
    # Inter Regular and SemiBold each supply their own tabular figures.
    source = (b"|.|.|\n|-|-|\n|[1111](/a)|[8888](/b)|\n\n"
              b"|[1111](/a)|[8888](/b)|\n|-|-|\n|.|.|\n\n[1111](/plain)")
    with closing(Display(scene, page=snapshot())) as page:
        w = page.window
        handle = bind(w)
        assert handle.append(w, 0, source)
        for enabled in (True, False, True):
            settings = dict(options, table_tabular_figures=enabled)
            w.markdown_dialect(**settings)
            assert not w.markdown_dialect(**settings)
            widths = [1328, 1328, 1325, 1325] if enabled else [833, 1267, 866, 1311]
            frames = [(w.tree[i], flags, weight) for i, v, _, _, _, flags, _, weight, _ in w.commands
                      if v == TEXT and w.tree[i].links]
            assert [weight for _, _, weight in frames] == [400, 400, 670, 670, 400]
            assert all(bool(flags & 32) == enabled for _, flags, _ in frames[:4])
            assert not frames[-1][1] & 32
            painter = draw(scene, w)
            for (node, _, layout, top), units in zip(painter.links[:4], widths, strict=True):
                expected = 4*units*14/2048
                assert abs(node.rect[2]-expected) <= 1/64
                assert ("tnum=1" in layout.get_attributes().to_string()) == enabled
                if field_bank()[1]:
                    assert abs(layout.get_size()[0]/Pango.SCALE-expected) <= 1/64
                x = node.rect[0]+node.rect[2]/2
                assert painter.link_at(w, x, top+10) == node.links[0][2:]
        assert handle.clear(w)

    # A sampled row beyond the mounted pool determines both column widths.
    with closing(Display(scene, page=dialect_scene(snapshot(), options))) as page:
        w = page.window
        handle = bind(w)
        assert handle.append(w, 0, b"|.|.|\n|-|-|\n|1111|8888|\n" + b"|1|8|\n"*200)
        cells = [n for n in w.tree if n.kind == 27]
        assert not any(n.text == "1111" for n in cells)
        assert cells[0].rect[2] < cells[1].rect[2]
        assert w.markdown_dialect()
        assert all(n.rect[2] == 36.328125 for n in w.tree if n.kind == 27)
        assert handle.clear(w)
    dialect_history(scene, options)


def reveal_lines(scene):
    import cairo
    from host import PUSH
    from paint import Painter, edge_mask

    doc = "Intro\n\nfirst  \nsecond  \nthird  \nfourth"
    raw = snapshot().replace(b'  61 1 "user"', b'  61 1 "assistant" ' +
                             json.dumps(doc).encode()+b' 0\n  61 2 "user"')
    with closing(Display(scene, page=raw)) as page:
        w = page.window
        w.markdown_dialect(prose_width=810)
        original = prose_tree(w, "response-1")
        for lines, height in ((-1, 0), (.00001, 0), (1, 22.40625), (1.5, 33.59375)):
            w.markdown_reveal_lines({"response-1": lines})
            root, intro, clip, body = prose_tree(w, "response-1")
            assert intro.rect == original[1].rect and body.rect == original[2].rect
            assert clip.key == "b1" and clip.clip and clip.rect[3] == height
            assert root.rect[3] == clip.rect[1]+height
        push = next(op for op in w.commands if op[:2] == (clip.ordinal, PUSH))
        assert push[3:7] == (0, int.from_bytes(struct.pack("<e", 16.8), "little"), 1, 16384)
        surface = cairo.ImageSurface(cairo.FORMAT_A8, 32, 32)
        ctx = cairo.Context(surface)
        ctx.mask(edge_mask(ctx, (0, 0, 32, 32), *push[3:7], vertical=True))
        pixels = bytes(surface.get_data())
        assert pixels[0] == 255 and 0 < pixels[24*32] < 255 and pixels[-1] < 3
        assert all(pixels[i] == pixels[i+31] for i in range(0, 1024, 32))
        Painter(scene).draw(cairo.Context(cairo.ImageSurface(cairo.FORMAT_ARGB32, 1420, 900)), w)
        assert bind(w).append(w, 0, doc.encode())
        w.markdown_reveal_lines({"response-1": 0, "live-reply-61": 2})
        assert prose_tree(w, "response-1")[-2].rect[3] == 0
        assert prose_tree(w, "live-reply-61")[-2].rect[3] == 44.796875
        for limits in ({"response-1": float("nan")}, {"response-1": None}, {}):
            w.markdown_reveal_lines(limits)
            assert [n.rect for n in prose_tree(w, "response-1")] == [n.rect for n in original]


def table_header_weight(scene):
    from paint import Pango

    def check(w, header, strong):
        painter = draw(scene, w)
        layouts = [layout for node, _, layout, _ in painter.links if 27 <= node.kind <= 29]
        assert [int(layout.get_font_description().get_weight()) for layout in layouts] == [header, 400]
        for layout in layouts:
            weights = [a.as_int().value for a in layout.get_attributes().get_attributes()
                       if a.klass.type == Pango.AttrType.WEIGHT]
            assert weights == [strong]

    doc = "|[Header](/h) **Bold**|\n|-|\n|[Body](/b) **Bold**|"
    with closing(Display(scene, page=snapshot())) as page:
        w = page.window
        assert bind(w).append(w, 0, doc.encode())
        assert not w.table_header_weight()
        check(w, 670, 670)
        assert w.table_header_weight(670)
        assert w.markdown_strong(weight=400)
        check(w, 670, 400)
        assert w.table_header_weight(500)
        assert not w.table_header_weight(500)
        check(w, 500, 400)
        assert w.markdown_strong(weight=800)
        check(w, 500, 800)
        # Crossing a CSS face boundary must survive integer quantization.
        assert w.table_header_weight(500.25)
        assert w.markdown_strong(weight=400.25)
        check(w, 501, 401)
        assert w.table_header_weight(500)
        assert w.markdown_strong(weight=800)
        for bad in (0, True, -1, 1001, "500", float("nan"), float("inf")):
            try:
                w.table_header_weight(bad)
            except ValueError:
                continue
            raise AssertionError(bad)
        assert not w.table_header_weight(500)
        assert w.table_header_weight()
        check(w, 800, 800)
        assert w.markdown_strong()
        check(w, 670, 670)

    raw = snapshot(40).replace(b'  61 40 "user" "Prompt 40"', b'  61 40 "assistant" '+json.dumps(doc).encode())
    styled = raw + b"table markdown_table_header {\nweight\n500\n}\n"
    with connect(scene, preview=raw) as w:
        state, legacy = w.handover(), w.measured_rows()
        assert w.table_header_weight(670) and w.measured_rows() == legacy
        assert w.table_header_weight(500)
        current = w.measured_rows()
        assert struct.unpack_from("<I", current, 4)[0] & 524288
        assert w.table_header_weight() and w.measured_rows() == legacy
    for body, saved in ((styled, legacy), (styled, current), (raw, current)):
        with connect(scene, preview=body, measured=saved, state=state) as warm, \
                connect(scene, preview=body, state=state) as cold:
            assert warm.tree == cold.tree
            assert warm.measured_rows() == cold.measured_rows() == (current if body == styled else legacy)
            check(warm, 500 if body == styled else 670, 670)


def strong_style(scene):
    from paint import Pango

    doc = "**Bold words in body text**"
    with closing(Display(scene, page=snapshot())) as page:
        w = page.window
        w.markdown_dialect(prose_width=156)
        live = bind(w)
        assert live.append(w, 0, (doc+"\n\n**one [link](/a) `abc` two**").encode())
        base = next(n for n in w.tree if n.text == "Bold words in body text")
        assert base.rect[3] == 44.796875
        assert not w.markdown_strong()
        assert w.markdown_strong(weight=400, color=0)
        assert next(n for n in w.tree if n.text == base.text).rect[3] == 22.40625
        assert not w.markdown_strong(weight=400, color=0)
        painter = draw(scene, w)
        node, _, layout, _ = painter.links[-1]
        assert node.strong_style == (400, 0)
        attrs = layout.get_attributes().get_attributes()
        start = (node.marked[2] if node.marked else node.links)[0][0]
        alpha = [a for a in attrs if a.klass.type == Pango.AttrType.FOREGROUND_ALPHA]
        assert any(a.start_index <= start < a.end_index and a.as_int().value == 65535 for a in alpha)
        assert any(a.as_int().value == 1 for a in alpha)
        for bad in (dict(weight=True), dict(weight=0), dict(weight=1001), dict(weight=float("nan")),
                    dict(color=-1), dict(color=True), dict(color=1 << 32)):
            try:
                w.markdown_strong(**bad)
            except ValueError:
                continue
            raise AssertionError(bad)
        assert w.markdown_strong()
        assert next(n for n in w.tree if n.text == base.text) == base

    with closing(Display(scene, page=snapshot())) as page:
        w = page.window
        assert bind(w).append(w, 0, b"|[Header words](/h)|\n|-|\n|.|")
        for weight, width in ((400, 92.9375), (670, 94.96875), (400, 92.9375)):
            assert w.markdown_strong(weight=weight, color=0xff1122ff)
            node, _, layout, _ = draw(scene, w).links[0]
            assert node.rect[2] == width
            assert int(layout.get_font_description().get_weight()) == weight

    raw = snapshot(40).replace(b'  61 40 "user" "Prompt 40"', b'  61 40 "assistant" '+json.dumps(doc).encode())
    styled = raw + b"table markdown_strong {\nweight color\n400 0\n}\n"
    with connect(scene, preview=raw) as w:
        state, legacy = w.handover(), w.measured_rows()
        assert w.markdown_strong(weight=400)
        current = w.measured_rows()
        assert struct.unpack_from("<I", current, 4)[0] & 262144
        assert w.markdown_strong(weight=400, color=0)
        assert w.measured_rows() == current
        assert w.markdown_strong() and w.measured_rows() == legacy
    for body, saved in ((styled, legacy), (styled, current), (raw, current)):
        with connect(scene, preview=body, measured=saved, state=state) as warm, \
                connect(scene, preview=body, state=state) as cold:
            assert warm.tree == cold.tree
            assert warm.measured_rows() == cold.measured_rows() == (current if body == styled else legacy)


def inline_code_font(scene):
    from paint import Pango

    with closing(Display(scene, page=snapshot())) as page:
        w = page.window
        w.markdown_dialect(prose_width=220)
        source = b"[go](/a) `hello` `hello` `hello` `hello`\n\n### [`value`](/b)\n\n`Ctrl+P` `hello`"
        assert bind(w).append(w, 0, source)
        original = w.tree
        caps = next(n.shortcuts for n in original if n.shortcuts)
        for scale, weight, body, heading in ((1, 400, 44.796875, 21), (1, 700, 44.796875, 21),
                                             (.75, 350, 22.40625, 20), (1.125, 530, 50.40625, 22.5),
                                             (1.25, 600, 56, 25), (1.5, 800, 67.203125, 30)):
            options = dict(prose_width=220, inline_code_font=(scale, weight))
            assert w.markdown_dialect(**options)
            assert not w.markdown_dialect(**options)
            assert next(n.shortcuts for n in w.tree if n.shortcuts) == caps
            painter = draw(scene, w)
            assert len(painter.links) == 2
            for n, _, layout, _ in painter.links:
                assert n.inline_code_font == (scale, weight)
                assert n.rect[3] == (heading if n.heading else body)
                assert abs(layout.get_size().height/Pango.SCALE-n.rect[3]) < 1/64
                if n.heading:
                    attr = next(a for a in layout.get_attributes().get_attributes()
                                if a.klass.type == Pango.AttrType.WEIGHT)
                    assert attr.as_int().value == weight
        for bad in ((0, 400), (1, 0), (1, 1001), (float("nan"), 400), (1, True), (1,), "large"):
            try:
                w.markdown_dialect(inline_code_font=bad)
            except (ValueError, TypeError):
                continue
            raise AssertionError(bad)
        assert w.markdown_dialect(prose_width=220)
        assert w.tree == original


def inline_code_padding(scene):
    from paint import Pango

    with closing(Display(scene, page=snapshot())) as page:
        w = page.window
        w.markdown_dialect(prose_width=220)
        words = b" ".join([b"`hello`"]*4)
        assert bind(w).append(w, 0, b"[go](/a) "+words+b"\n\n"+words)
        original = w.tree
        for pad in (0, 1.25, 3.5, 4, 8, 13.375, -2):
            assert w.markdown_dialect(prose_width=220, inline_code_pad=pad)
            assert not w.markdown_dialect(prose_width=220, inline_code_pad=pad)
            node, _, layout, _ = draw(scene, w).links[0]
            assert node.inline_code_pad == max(0, pad)
            assert layout.get_line_count() == (2 if pad >= 8 else 1)
            assert prose_tree(w, "live-reply-61")[-1].rect[3] == (44.796875 if pad >= 8 else 22.40625)
            widths = [layout.index_to_pos(i).width for a, b, f in node.marked[1]
                      if f == 15 for i in range(a, b, 3)]
            assert widths == [max(0, pad)*Pango.SCALE/2]*16
        for value in (float("inf"), float("nan"), 0):
            assert not w.markdown_dialect(prose_width=220, inline_code_pad=value)
        assert w.markdown_dialect(prose_width=220)
        assert w.tree == original

    with closing(Display(scene, page=snapshot())) as page:
        w = page.window
        assert bind(w).append(w, 0, b"| h |\n|---:|\n| `cargo test` |\n")
        for pad, width in ((3.5, 102.609375), (7.5, 110.609375), (0, 95.609375)):
            w.markdown_dialect(prose_width=220, inline_code_pad=pad)
            assert next(n.rect[2] for n in w.tree if n.kind == 26) == width
            draw(scene, w)


def linked_code(scene):
    from paint import Pango

    with closing(Display(scene, page=snapshot())) as page:
        w = page.window
        w.markdown_dialect(prose_width=526, autolink_code=True)
        stream = bind(w)
        source = b"[`Ctrl+P`](/go)"
        for i, byte in enumerate(source):
            assert stream.append(w, i, bytes([byte]))
        node = next(n for n in w.tree if n.links)
        assert node.text == "\u2066Ctrl+P\u2069" and not node.shortcuts
        assert node.marked == ("\u2066"+node.text+"\u2069", ((3, 15, 10),), ((3, 15, "/go", 0),))
        painter = draw(scene, w)
        assert w.text_hit(node, 6, marked=True) == 0
        assert w.text_hit(node, 15, marked=True) == -1
        _, _, layout, top = next(hit for hit in painter.links if hit[0].ordinal == node.ordinal)
        kinds = {a.klass.type for a in layout.get_attributes().get_attributes()}
        assert {Pango.AttrType.FAMILY, Pango.AttrType.UNDERLINE} <= kinds
        assert Pango.AttrType.BACKGROUND not in kinds
        pos = layout.index_to_pos(6)
        assert painter.link_at(w, node.rect[0]+(pos.x+pos.width/2)/Pango.SCALE,
                               top+(pos.y+pos.height/2)/Pango.SCALE) == ("/go", 0)
        repeated = b"\n\n" + b" ".join([b"[`hello`](/go)"]*11)
        assert stream.append(w, len(source), repeated)
        node = prose_tree(w, "live-reply-61")[-1]
        assert len(node.links) == 11 and node.rect[3] == 22.40625
        assert stream.append(w, len(source+repeated), b"\n\n`https://example.org`")
        node = prose_tree(w, "live-reply-61")[-1]
        assert node.links[0][2] == "https://example.org"
        assert [face for _, _, face in node.spans] == [15, 8, 15]


def heading_shortcuts(scene):
    chord = "`Ctrl+Shift+P`"
    doc = "\n\n".join(["#" * i + " " + chord for i in range(1, 7)] + [chord])
    raw = snapshot().replace(b'  61 1 "user"', b'  61 1 "assistant" ' +
                             json.dumps(doc).encode()+b' 0\n  61 2 "user"')
    with closing(Display(scene, page=raw)) as page:
        w = page.window
        w.markdown_dialect(prose_width=810)
        nodes = [n for n in prose_tree(w, "response-1") if n.shortcuts]
        assert [n.heading for n in nodes] == [1, 2, 3, 4, 5, 6, 0]
        assert [n.shortcuts[0][0] for n in nodes] == [123, 108.5, 94, 94, 94, 94, 101]
        assert [n.shortcut_style for n in nodes] == [
            (21, 3, 8.5, 5, 12.75, 62),
            (18, 2.5, 7.5, 4.5, 11.25, 55),
            *[(16, 2.5, 6.5, 3.5, 9.75, 48)] * 4,
            (17, 2.5, 7, 4, 10.5, 51)]
        draw(scene, w)
        w.markdown_dialect(prose_width=810, shortcut_keycaps=False)
        assert not any(n.shortcuts for n in prose_tree(w, "response-1"))
        w.markdown_block_keys({}, replace=(1, 1, "## " + "Try `Ctrl+Shift+P` now. " * 6))
        assert prose_tree(w, "response-1")[-1].rect[3] == 48
        w.markdown_dialect(prose_width=810)
        assert prose_tree(w, "response-1")[-1].rect[3] == 72
        draw(scene, w)


def shortcut_borders(scene):
    import cairo
    from paint import keycap_border
    from unittest.mock import patch

    surface = cairo.ImageSurface(cairo.FORMAT_ARGB32, 24, 24)
    ctx = cairo.Context(surface)
    ctx.set_line_width(3)
    keycap_border(ctx, (2, 2, 20, 20), 4, 0xff0000, 255)
    surface.flush()
    pixels = surface.get_data().cast("I")
    assert ctx.get_line_width() == 3
    assert not any(pixels[y*24+12] for y in (1, 3, 12, 20, 22))
    # Cairo quantizes opposite half-pixel edges to adjacent coverage levels.
    edges = [pixels[y*24+12] >> 24 for y in (2, 21)]
    assert all(118 <= value <= 137 for value in edges) and 254 <= sum(edges) <= 257

    def inspect(w):
        nodes = [n for n in w.tree if n.shortcut_border]
        assert len(nodes) == 1 and nodes[0].shortcuts
        with patch("paint.keycap_border", wraps=keycap_border) as border:
            draw(scene, w)
            assert border.call_count == 2
            first, second = (call.args for call in border.call_args_list)
            assert first[1][2:] == (29, 17) and second[1][2:] == (22, 17)
            assert second[1][0] - first[1][0] == 32
            assert first[2:] == second[2:] == (4, w.palette[3], 255)
        assert not w.code_inks(forced_colors=True, inline_bg=0)
        before = w.measured_rows()
        assert w.code_inks() and before == w.measured_rows()
        assert not any(n.shortcut_border for n in w.tree)

    doc = "`Alt+F4`\n\n[`Esc`](/a)\n\n`abc`"
    with closing(Display(scene, page=snapshot())) as page:
        w = page.window
        live = bind(w)
        assert w.code_inks(forced_colors=True, inline_bg=0)
        assert live.append(w, 0, doc.encode())
        inspect(w)
        try:
            w.code_inks(forced_colors=1)
        except TypeError:
            pass
        else:
            raise AssertionError("accepted a non-boolean forced colors flag")

    raw = snapshot(40).replace(b'  61 40 "user" "Prompt 40"', b'  61 40 "assistant" '+json.dumps(doc).encode())
    raw += b"table markdown_code_inks {\ntext plain shell_fill shell_border shell_text inline_text inline_bg forced_colors\n"
    raw += b"-1 -1 -1 -1 -1 -1 0 1\n}\n"
    with connect(scene, preview=raw) as w:
        inspect(w)


def shortcut_keycaps(scene):
    import cairo
    from paint import Painter

    doc = "Press `Ctrl+Shift+P`, then `⌘K ⌘S`. [`Esc`](/a) `Option A`"
    raw = snapshot().replace(b'  61 1 "user"', b'  61 1 "assistant" ' +
                             json.dumps(doc).encode()+b' 0\n  61 2 "user"')
    with closing(Display(scene, page=raw)) as page:
        w = page.window
        w.markdown_dialect(prose_width=810)
        node = prose_tree(w, "response-1")[-1]
        assert node.shortcuts == (
            (101, ((("CTRL", 1, 37), ("SHIFT", 40.5, 40), ("P", 83, 17)),)),
            (82, ((("⌘", 1, 17), ("K", 20.5, 17)), (("⌘", 44.5, 17), ("S", 64, 17)))))
        assert "Ctrl+Shift+P" in node.text and "⌘K ⌘S" in node.text
        assert node.links[0][2] == "/a"
        painter = Painter(scene)
        surface = cairo.ImageSurface(cairo.FORMAT_ARGB32, 1420, 900)
        painter.draw(cairo.Context(surface), w)
        _, _, layout, _ = next(hit for hit in painter.links if hit[0].ordinal == node.ordinal)
        positions = [layout.index_to_pos(a) for a, _, face in node.marked[1] if face == 9]
        assert [(p.width, p.height) for p in positions] == [(101*1024, 17*1024), (82*1024, 17*1024)]
        assert w.markdown_dialect(prose_width=810, shortcut_keycaps=False)
        plain = prose_tree(w, "response-1")[-1]
        assert not plain.shortcuts and plain.text == node.text and plain.links == node.links
        assert w.markdown_dialect(prose_width=810)
        assert prose_tree(w, "response-1")[-1] == node
        stream = bind(w)
        assert stream.append(w, 0, b"Press `Esc")
        assert not prose_tree(w, "live-reply-61")[-1].shortcuts
        assert stream.append(w, 10, b"`")
        assert prose_tree(w, "live-reply-61")[-1].shortcuts == ((32.5, ((("ESC", 1, 30.5),),)),)


def wide_fade(scene):
    from host import PUSH

    def ramps():
        pairs = []
        for index, verb, _, a, b, *_ in w.commands:
            if verb == PUSH and w.tree[index].kind == 37:
                pairs.append(struct.unpack("<ee", struct.pack("<HH", a, b)))
        return pairs

    doc = b"~~~\n"+b"x"*120+b"\n~~~\n\n|A|B|\n|-|-|\n|"+b"long word "*18+b"|end|\n"
    with closing(Display(scene, page=snapshot())) as page:
        w = page.window
        assert w.markdown_dialect(scroll_wide=True)
        assert bind(w).append(w, 0, doc)
        assert ramps() == [(0, 12), (0, 24)]
        assert not w.markdown_dialect(scroll_wide=True, wide_fade=12)
        view = next(n for n in w.tree if n.kind == 37)
        assert w.table_scroll(view.rect[0]+8, view.rect[1]+8, -7.5)
        assert ramps() == [(24, 12), (0, 24)]
        assert w.markdown_dialect(scroll_wide=True, wide_fade=17.375, table_fade=0)
        assert ramps() == [(34.75, 17.375), (0, 0)]
        assert w.markdown_dialect(scroll_wide=True, wide_fade=0, table_fade=6)
        assert ramps() == [(0, 0), (0, 6)]
        for value in (-2, float("nan"), float("inf")):
            assert not w.markdown_dialect(scroll_wide=True, wide_fade=value, table_fade=6)
        assert w.markdown_dialect(scroll_wide=True, wide_fade=.00001)
        assert ramps()[0] == struct.unpack("<ee", struct.pack("<ee", .00002, .00001))
        draw(scene, w)
        assert w.markdown_dialect(scroll_wide=True)
        assert ramps() == [(24, 12), (0, 24)]
        assert w.markdown_dialect(scroll_wide=True, wrap_code=True)
        assert ramps() == [(0, 24)]


def code_wrap(scene):
    token = "x"*120
    doc = f"~~~\n{token}\n~~~"
    raw = snapshot().replace(b'  61 1 "user"', b'  61 1 "assistant" ' +
                             json.dumps(doc).encode()+b' 0\n  61 2 "user"')

    def body(w, key="response-1"):
        return next(n for n in prose_tree(w, key) if n.face == 5 and n.text)

    with closing(Display(scene, page=raw)) as page:
        w = page.window
        assert w.markdown_dialect(scroll_wide=True)
        assert body(w).rect == (13, 13, 936, 20)
        view = next(n for n in w.tree if n.key == "scroll")
        x, y = view.rect[0]+8, view.rect[1]+8
        assert w.table_scroll(x, y, -38) and body(w).rect[0] == -25
        assert w.markdown_dialect(scroll_wide=True, wrap_code=True)
        assert not w.markdown_dialect(scroll_wide=True, wrap_code=True)
        assert w.tree[view.ordinal].key == "scroll" and not w.tree[view.ordinal].clip
        assert not w.table_scroll(x, y, -50) and body(w).rect == (13, 13, 500, 40)
        w.markdown_code_wrap({"response-1": {(0, token): False}})
        assert body(w).rect == (-25, 13, 936, 20)
        w.markdown_block_keys({}, replace=(1, 1, doc.replace("x", "y")))
        assert body(w).rect == (13, 13, 500, 40)
        w.markdown_code_wrap({"response-1": {0: False}})
        assert body(w).rect[3] == 20
        assert bind(w).append(w, 0, doc.encode())
        assert body(w, "live-reply-61").rect[3] > 20
        w.markdown_code_wrap({"live-reply-61": {0: False}})
        assert body(w, "live-reply-61").rect[3] == 20 and body(w).rect[3] > 20
        w.markdown_code_wrap({})
        assert body(w, "live-reply-61").rect[3] > 20
        for rules in ({0: 1}, {-1: True}, {0: True, (0, token): False}, {(0, "界"*22000): True}):
            try:
                w.markdown_code_wrap({"response-1": rules})
            except (TypeError, ValueError):
                continue
            raise AssertionError("invalid wrap rule accepted")


def unicode_wrap(scene):
    # Pinned Rune text boxes at 13 point mono and scale one.
    cases = (("界"*52, 811.203125), ("é"*110, 858), ("e\u0301"*110, 858),
             ("한글"*29, 904.8125), ("ｱ"*123, 959.40625), ("abc\txy"*17, 1045.203125),
             ("👩‍💻"*36, 561.609375), ("مرحبا"*21, 557.203125),
             ("a🇯🇵"*41, 959.40625), ("x❤️"*46, 1094.640625))
    with closing(Display(scene, page=snapshot())) as page:
        w = page.window
        doc = "\n\n".join(f"~~~\n{text}\n~~~" for text, _ in cases)
        assert w.markdown_dialect(scroll_wide=True)
        assert bind(w).append(w, 0, doc.encode())
        for text, width in cases:
            node = next(n for n in w.tree if n.text == text)
            assert abs(node.rect[2]-width) <= 1/64 and node.rect[3] == 20
        draw(scene, w)
        assert w.markdown_dialect(wrap_anywhere=True)
        assert all(next(n for n in w.tree if n.text == text).rect[3] >= 40 for text, _ in cases)
    with closing(Display(scene, page=snapshot())) as page:
        w = page.window
        w.send(16, x=640, y=1200)
        assert w.markdown_dialect(wrap_anywhere=True)
        doc = "👩‍💻"*36 + "\n\n" + "界"*52
        assert bind(w).append(w, 0, doc.encode())
        for text in doc.split("\n\n"):
            assert next(n for n in w.tree if n.text == text).rect[3] == 67.203125


def emergency_wrap(scene):
    from paint import Pango

    token = "x"*96
    doc = f"[{token}](/go)\n\n~~~\n{token}\n~~~\n\n~~~diff\n+{token}\n~~~"
    with closing(Display(scene, page=snapshot())) as page:
        w = page.window
        assert bind(w).append(w, 0, doc.encode())
        assert draw(scene, w).links[0][2].get_line_count() == 1
        assert w.markdown_dialect(wrap_anywhere=True)
        assert not w.markdown_dialect(wrap_anywhere=True)
        painter = draw(scene, w)
        node, _, layout, top = painter.links[0]
        assert layout.get_line_count() > 1 and node.rect[3] > 40
        pos = layout.index_to_pos(90)
        assert pos.y > 0
        assert painter.link_at(w, node.rect[0]+(pos.x+pos.width/2)/Pango.SCALE,
                               top+(pos.y+pos.height/2)/Pango.SCALE) == ("/go", 0)
        code = next(n for n in w.tree if n.text == token and not n.links)
        assert code.rect[3] >= 40
        assert w.markdown_dialect(wrap_anywhere=True, scroll_wide=True)
        view, = [n for n in w.tree if n.kind == 37]
        body = next(n for n in w.tree if n.text == token and not n.links)
        assert body.text == token and body.rect[3] == 20 and body.rect[2] > view.rect[2]
        assert next(n for n in w.tree if n.text == "+"+token).rect[3] >= 40
        assert w.table_scroll(view.rect[0]+5, view.rect[1]+5, -10)
        assert w.tree[body.ordinal].rect[0] == body.rect[0]-10
        draw(scene, w)
        assert w.markdown_dialect()
        assert draw(scene, w).links[0][2].get_line_count() == 1

    with closing(Display(scene, page=snapshot())) as page:
        w = page.window
        w.send(16, x=1200, y=460)
        data = "|Name|Token|\n|-|-|\n" + f"|id|{token}|\n"*120
        assert bind(w).append(w, 0, data.encode())
        assert sum(n.kind == 26 for n in w.tree) < 120
        base = next(n.rect[3] for n in w.tree if n.kind == 24)
        assert w.markdown_dialect(wrap_anywhere=True)
        assert next(n.rect[3] for n in w.tree if n.kind == 24) >= base+120*22
        assert w.markdown_dialect()
        assert next(n.rect[3] for n in w.tree if n.kind == 24) == base


def tentative_direction(scene):
    table = b"|1|2|3|\n|:-|:-:|-:|\n|4|5|6|\n"

    def check(w, reverse, right):
        root = next(n for n in w.tree if n.key == "live-reply-61")
        cells = [n.rect[0] - root.rect[0] for n in w.tree if 27 <= n.kind <= 29]
        assert len(cells) == 6 and (min(cells) > root.rect[2]/2) == right
        for row in (cells[:3], cells[3:]):
            assert row == sorted(row, reverse=reverse)

    with closing(Display(scene, page=snapshot())) as page:
        w = page.window
        handle = bind(w)
        assert handle.append(w, 0, table)
        check(w, False, False)
        assert w.markdown_dialect(dir_tentative="rtl")
        assert not w.markdown_dialect(dir_tentative="rtl")
        check(w, True, True)
        # The first strong paragraph moves the table to the left.
        # The numeric cells still follow the prompt until reset.
        assert handle.append(w, len(table), b"\nHello")
        check(w, True, False)
        w.request(114, 3 << 16, 0, 0, "")
        assert w.task.stdout.read(4) == bytes(4)
        assert not w.markdown_dialect(dir_tentative="rtl")
        assert w.markdown_dialect()
        check(w, False, False)
        assert handle.clear(w)
    with closing(Display(scene, page=snapshot())) as page:
        w = page.window
        assert w.markdown_dialect(dir_tentative="ltr")
        handle = bind(w)
        assert handle.append(w, 0, "שלום\n\n".encode() + table)
        check(w, True, True)


def table_direction(scene):
    from host import TEXT

    def inspect(w, rtl):
        cells = [(w.tree[i], align, flags) for i, verb, _, align, _, flags, *_ in w.commands
                 if verb == TEXT and 27 <= w.tree[i].kind <= 29]
        assert cells and len(cells) % 3 == 0
        for j in range(0, len(cells), 3):
            row = cells[j:j+3]
            left = [n.rect[0] for n, _, _ in row]
            assert left == sorted(left, reverse=rtl)
            assert [a for _, a, _ in row] == ([2, 1, 0] if rtl else [0, 1, 2])
            for node, _, flags in row:
                if node.text.isdecimal():
                    assert bool(flags & 16) == rtl
        return cells

    # Rune numeric_table_inherits_the_last_strong_paragraph_direction,
    # plus document fallback, code, links, paths and explicit isolates.
    for before, header, after, rtl in (
        ("English\n\nمرحبا\n\n", "1", "", True),
        ("", "1", "\nשלום", True),
        ("", "1", "", False),
        ("", "\x60foo\x60 /a/b renderView() مرحبا", "", True),
        ("", "[abc](abc) שלום", "", True),
        ("", "$alpha beta$ שלום", "", True),
        ("", "[abc](dest) שלום", "", False),
        ("", "\u2066foo\u2069 שלום", "", True),
        ("", "مرحبا English", "", True),
        ("", "English مرحبا", "", False),
    ):
        source = f"{before}|{header}|2|3|\n|:-|:-:|-:|\n|4|5|6|\n{after}"
        raw = snapshot().replace(b'  61 1 "user"',
            b'  61 1 "assistant" ' + json.dumps(source).encode() + b' 0\n  61 2 "user"')
        with closing(Display(scene, page=raw)) as page:
            w = page.window
            assert len(inspect(w, rtl)) == 6
            handle = bind(w)
            assert handle.append(w, 0, source.encode())
            assert len(inspect(w, rtl)) == 12
            assert handle.clear(w)

    with closing(Display(scene, page=snapshot())) as page:
        w = page.window
        handle = bind(w)
        # A strong row outside the mounted pool still directs the header.
        source = "|1|2|3|\n|:-|:-:|-:|\n|القيمةالقيمة|5|6|\n" + "|4|5|6|\n"*200
        assert handle.append(w, 0, source.encode())
        inspect(w, True)
        assert not any(n.text == "القيمةالقيمة" for n in w.tree)
        assert handle.append(w, len(source.encode()), b"|[go](/end)|5|6|\n")
        cells = inspect(w, True)
        node, align, flags = cells[-3]
        assert node.text == "go" and align == 2 and not flags & 16
        painter = draw(scene, w)
        x, y, width, height = node.rect
        assert painter.link_at(w, x+width-5, y+height/2) == ("/end", 0)
        assert painter.link_at(w, x+5, y+height/2) is None
        assert handle.clear(w)


def mounted_tables(scene):
    from host import TEXT

    # The unbounded tree would require 6,005 nodes for the table alone.
    data = ("|a|b|\n|-|-|\n" + "".join(
        f"|r{i:04d}|{value}|\n" for i, value in enumerate(
            ["verywidecolumn"] + ["x"]*1198 + ["[**last**](/end)"]))).encode()
    with closing(Display(scene, page=snapshot())) as page:
        w = page.window
        w.send(16, x=1200, y=460)
        handle = bind(w)
        assert handle.append(w, 0, data)
        for step in range(2):
            tree = w.tree
            table = next(n for n in tree if n.kind == 24)
            assert table.rect[3] == 41922.90625
            assert sum(n.kind == 26 for n in tree) == 67
            view = next(n for n in tree if n.key == "thread-61/conversation")
            top, height = view.rect[1::2]
            origin = table.rect[1] + 34.90625
            expected = [f"r{i:04d}" for i in range(1200)
                        if origin + (i+1)*34.90625 > top - 2*height
                        and origin + i*34.90625 < top + 3*height]
            actual = [tree[i].text for i, verb, *_ in w.commands
                      if verb == TEXT and tree[i].kind == 27 and tree[i].text.startswith("r")]
            assert actual == expected and actual
            if step == 0:
                last = next(n for n in tree if n.text == "last")
                assert last.spans and last.links == ((0, 4, "/end", 0),)
                width = table.rect[2]
                x, y = point(w, "timeline-61")
                for _ in range(55):
                    w.send(17, 1, x, y)
            else:
                assert table.rect[2] == width
                assert not any(n.text == "last" for n in tree)
        assert handle.clear(w)


def table_history(scene):
    # The detached measurement must agree with actual mounted rows.
    # Cover unsampled text, width changes, markup and forced breaks.
    samples = ("x&#10;"*5+"x", "alphanumeric", "WWWWWWWWWW", "長い単語" * 10, "word " * 44,
               "a&#10;b", "a&#13;b", "a&#x2028;b", "&#10;", "\x60inline code\x60", "")
    for cell in samples:
        source = "|a|b|\n|-|-|\n" + "|iiiiiiiiiiiiii|x|\n"*32 + f"|{cell}|x|\n"
        raw = snapshot(40).replace(b'  61 40 "user" "Prompt 40"',
                                   b'  61 40 "assistant" ' + json.dumps(source).encode())
        with connect(scene, preview=raw) as w:
            for width in (1200, 1670):
                w.send(16, x=width, y=700)
                packet = w.measured_rows()
                _, _, provider_bytes, count = struct.unpack_from("<4I", packet, 8)
                assert count == 40
                at = 24 + provider_bytes
                for _ in range(count):
                    role, height, size = struct.unpack_from("<3I", packet, at)
                    at += 12 + size
                mounted = next(n for n in w.tree if n.key == "message-40")
                assert role == 2 and height == round(64 * mounted.rect[3]), (cell, width, height, mounted)
                assert sum(n.kind == 26 for n in w.tree) == 33


def markdown(scene):
    code_frames(scene)
    code_colors(scene)
    inline_code_colors(scene)
    code_inks(scene)
    block_margins(scene)
    quote_styles(scene)
    list_markers(scene)
    task_styles(scene)
    task_hover_motion(scene)
    task_hover(scene)
    task_cursor(scene)
    task_focus_ring(scene)
    task_rebind(scene)
    task_mark_motion(scene)
    task_color(scene)
    block_clips(scene)
    prose_exit(scene)
    prose_entry(scene)
    task_entry(scene)
    task_exit(scene)
    task_activation(scene)
    table_history(scene)
    inline_isolation(scene)
    table_scroll(scene)
    table_fixed(scene)
    prose_measure(scene)
    table_hover(scene)
    table_padding(scene)
    table_insets(scene)
    table_leading(scene)
    table_tracking(scene)
    table_font(scene)
    table_min_column(scene)
    streaming_bottom(scene)
    windowed_cards(scene)
    windowed_rows(scene)
    streaming_growth(scene)
    streaming_motion_preference(scene)
    streaming_table_rtl(scene)
    streaming_row_entry(scene)
    streaming_table_motion(scene)
    table_scroll_bar(scene)
    table_presets(scene)
    table_body(scene)
    table_frame(scene)
    table_outline(scene)
    table_colors(scene)
    table_rules(scene)
    table_widths(scene)
    table_figures(scene)
    reveal_lines(scene)
    table_header_weight(scene)
    strong_style(scene)
    inline_code_font(scene)
    inline_code_padding(scene)
    linked_code(scene)
    heading_shortcuts(scene)
    shortcut_borders(scene)
    shortcut_keycaps(scene)
    wide_fade(scene)
    code_wrap(scene)
    unicode_wrap(scene)
    emergency_wrap(scene)
    tentative_direction(scene)
    table_direction(scene)
    mounted_tables(scene)
    table_windows(scene)
    streaming_tables(scene)
    sampled_tables(scene)
    list_margins(scene)
    fallback_syntax(scene)
    syntax_blocks(scene)
    diff_blocks(scene)
    diff_contrast(scene)
    item_quotes(scene)
    list_blocks(scene)
    item_tables(scene)
    equations(scene)
    ready_images(scene)
    image_actions(scene)
    custom_block_keys(scene)
    keyed_images(scene)
    keyed_image_budget(scene)
    missing_modes(scene)
    image_budget(scene)
    link_keys(scene)
    invalid_link_geometry()
    link_geometry(scene)
    link_hover(scene)
    detached_links(scene)
    long_markdown(scene)
    with closing(Display(scene, page=snapshot())) as page:
        w = page.window
        saved = w.editors()
        p = bind(w)
        data = b"![alt](pending"
        assert p.append(w, 0, data)
        assert any(n.text == data.decode() for n in w.tree)
        assert not any(n.text == "missing" for n in w.tree)
        assert p.append(w, len(data), b")\r\nnext")
        assert any(n.text == "missing" and n.role == 3 for n in w.tree)
        assert any(n.text == "alt" for n in w.tree) and any(n.text == "next" for n in w.tree)
        draw(scene, w)
        assert p.clear(w) and w.editors() == saved
        assert not any(n.text == "missing" for n in w.tree)
    with closing(Display(scene, page=snapshot())) as page:
        w = page.window
        saved = w.editors()
        p = bind(w)
        dense = b"![x](u)"*2000
        assert p.batch(w, dense+bytes(12), False)
        assert body(w) == dense.decode() and w.editors() == saved
        assert p.clear(w)
    with closing(Display(scene, page=snapshot())) as page:
        w = page.window
        p = bind(w)
        size = 0
        for part in (b"before\n<pre>", b"\n[hidden](/raw)\n\n# masked", b"\n</pr",
                     b"e>\nafter [ok](/visible)"):
            assert p.append(w, size, part)
            size += len(part)
            assert not any("hidden" in n.text or "masked" in n.text for n in w.tree)
            assert any(n.text == "before" for n in w.tree)
        node, = [n for n in w.tree if n.links]
        assert node.text == "after ok" and node.links == ((6, 8, "/visible", 0),)
        assert p.clear(w)
    with closing(Display(scene, page=snapshot())) as page:
        w = page.window
        p = bind(w)
        data = b"Read [docs][x]\n\n[x]: <https://a"
        assert p.append(w, 0, data)
        assert any(n.text.startswith("Read [docs][x]") and not n.links for n in w.tree)
        assert p.append(w, len(data), b">")
        node, = [n for n in w.tree if n.links]
        assert node.text == "Read docs" and node.links == ((5, 9, "https://a", 0),)
        draw(scene, w)
        assert p.clear(w)
        assert not any(n.links for n in w.tree)
    with closing(Display(scene, page=snapshot())) as page:
        w = page.window
        p = bind(w)
        data = b"start [**bold**](https://a"
        assert p.append(w, 0, data)
        assert any(n.text == "start [bold](https://a" and not n.links for n in w.tree)
        assert p.append(w, len(data), b") and <https://b/a_b>")
        node, = [n for n in w.tree if n.links]
        assert node.text == "start bold and https://b/a_b"
        assert node.spans == ((6, 10, 7),)
        assert node.links == ((6, 10, "https://a", 0), (15, 28, "https://b/a_b", 0))
        draw(scene, w)
        assert p.clear(w) and not any(n.links for n in w.tree)
    with closing(Display(scene, page=snapshot())) as page:
        w = page.window
        p = bind(w)
        data = b"keep ~~old~"
        assert p.append(w, 0, data)
        assert any(n.text == data.decode() and not n.spans for n in w.tree)
        assert p.append(w, len(data), b"~ ~ok~ ~~*`x`*~~")
        node, = [n for n in w.tree if n.text.startswith("keep old ok ")]
        assert node.spans == ((5, 8, 33), (9, 11, 33), (12, 18, 47),
                              (18, 19, 56), (19, 25, 47))
        draw(scene, w)
    with closing(Display(scene, page=snapshot())) as page:
        w = page.window
        p = bind(w)
        data = b"start **bold _more"
        assert p.append(w, 0, data)
        assert any(n.text == data.decode() and not n.spans for n in w.tree)
        assert p.append(w, len(data), b"_** *`**`*")
        node, = [n for n in w.tree if n.text.startswith("start bold more ")]
        assert node.spans == ((6, 11, 7), (11, 15, 23), (16, 22, 15),
                              (22, 24, 24), (24, 30, 15))
        draw(scene, w)
    with closing(Display(scene, page=snapshot())) as page:
        w = page.window
        p = bind(w)
        offset = 0
        for part in (b"# title\r", b"\n## next\r", b"more\r", b"---\r", b"\n# last"):
            assert p.append(w, offset, part)
            offset += len(part)
            assert any(n.heading == 1 and n.text == "title" for n in w.tree)
        assert [(n.heading, n.text) for n in w.tree if n.heading] == [
            (1, "title"), (2, "next"), (2, "more"), (1, "last")]
        draw(scene, w)
    with closing(Display(scene, page=snapshot())) as page:
        w = page.window
        p = bind(w)
        data = "雪 **bold** `abc`".encode()
        assert p.append(w, 0, data)
        node, = [n for n in w.tree if n.spans and n.text.startswith("雪 ")]
        assert node.spans == ((4, 8, 7), (9, 15, 15), (15, 18, 8), (18, 24, 15))
        draw(scene, w)
        assert p.append(w, len(data), b"\n\n# **head**\n\n> x|y\n> -|-\n> **a**|b")
        assert any(n.heading and n.spans == ((0, 4, 7),) for n in w.tree)
        assert any(n.kind == 27 and n.spans == ((0, 1, 7),) for n in w.tree)
        assert p.clear(w) and not any(n.text.startswith("雪 ") and n.spans for n in w.tree)
    pad = "\u202f" * 2
    inline = [
        (["**line**  ", "\r", "\n   next"], "line\nnext"),
        (["**line**\\", "\nnext"], "line\nnext"),
        (["**line**\\\\", "\nnext"], "line\\ next"),
        (["**line** ", "\n\tnext"], "line next"),
        (["**line**\t", "\t\nnext"], "line\nnext"),
        (["**line**\r", "next"], "line next"),
        (["雪`ab", "c`", "字"], f"雪\u200b{pad}abc{pad}\u200b字"),
        (["x` 雪 ", "`a"], f"x\u200b{pad}雪{pad}\u200ba"),
        (["(`雪`)", "`a`っ"], f"({pad}雪{pad}){pad}a{pad}っ"),
        (["a`code`", "「雪」"], f"a{pad}code{pad}\u200b「雪」"),
        (["use `a  \n", "b`"], f"use {pad}a   b{pad}"),
        (["use \\", "`escaped\\` `real`"], f"use `escaped` {pad}real{pad}"),
        ([r"use \``a", "`"], f"use `{pad}a{pad}"),
        ([r"use \\`a`"], f"use \\{pad}a{pad}"),
        ([r"use `a\`"], f"use {pad}a\\{pad}"),
        ([r"use \*\*x\*\* \! \a 雪\\"], "use **x** ! \\a 雪\\"),
        (["use `` a ` b ", "`` now"], f"use {pad}a ` b{pad} now"),
        (["use ``unclosed `ok`"], f"use ``unclosed {pad}ok{pad}"),
        (["use `a\r\nb` now"], f"use {pad}a  b{pad} now"),
        (["use `   `"], f"use {pad}   {pad}"),
    ]
    fenced = [
        (["before\n````py\n", "```\n````text\n", "````  \nafter"], "before```\n````textafter"),
        (["  ~~~lang\r\n  雪\r\n", " x\r\n  ~~~~\r\nend"], "雪\nxend"),
        (["~~~\nx\n~~~\t\ny"], "x\n~~~\t\ny"),
        (["~~~\n**literal**\n```\n", "~~~"], "**literal**\n```"),
        (["```\n  open"], "  open"),
        (["```"], ""),
    ]
    for chunks, expected in inline + fenced:
        with closing(Display(scene, page=snapshot())) as page:
            w = page.window
            p = bind(w)
            offset = 0
            for chunk in chunks:
                assert p.append(w, offset, chunk.encode())
                offset += len(chunk.encode())
            assert body(w) == expected, (chunks, body(w))
            assert any(node.role == 7 for node in w.tree) == ((chunks, expected) in fenced), chunks
    print("preview: streamed fences, indentation, CRLF and incomplete code")


def privacy(scene):
    with closing(Display(scene, page=snapshot())) as page:
        w = page.window
        w.send(44, 2, 3)
        p = bind(w)
        assert click(w, "pane-2/delivery-1") == ("delivery", (1, 2))
        actions = [n.key for n in w.tree if n.role == 1]
        data = "**Only live**\n\n```\ncode\n```"
        assert p.append(w, 0, data.encode())
        assert click(w, "pane-2/delivery-2") == ("delivery", (2, 2))
        assert body(w) == "Only livecode", body(w)
        assert [n.key for n in w.tree if n.role == 1] == actions
        x, y = point(w, "live-reply-61")
        assert w.action(40, x, y) == ("pass", ()) and w.action(0, x, y) == ("pass", ())
        assert w.record(19)[1] == b"Prompt 1" and w.record(20)[1] == b"Question"
        assert w.record()[1] == b"left"
        assert b"Only live" not in w.handover() and b"Only live" not in w.editors()
        draw(scene, w)
        assert p.clear(w)
        assert not any("Only live" in n.text for n in w.tree)
    print("preview: Markdown, offscreen paint, no quote, clipboard, transcript or draft actions")


def limits(scene):
    with closing(Display(scene, page=snapshot(first=2**40))) as page:
        w = page.window
        p = bind(w, thread=2**40)
        _, _, delta, kept = FROZEN[-1]
        prefix = b"a " * 32767
        for offset in range(0, len(prefix), 16384):
            assert p.append(w, offset, prefix[offset:offset+16384])
        assert p.append(w, len(prefix), delta.encode()) and p.full
        assert body(w, 2**40).encode() == prefix + kept.encode()
        assert not p.append(w, 65536, b"excess")
        assert p.clear(w)
    print("preview: full signed thread identity, bounded prefix and Rust scalar clipping")


if __name__ == "__main__":
    with TemporaryDirectory() as temp:
        root = Path(temp)
        if sys.argv[1:] == ["--batch"]:
            renderer_poll(workspace(root, "poll"))
            renderer_batch(workspace(root, "batch"))
            live_dialect(workspace(root, "dialect"))
            html_text(workspace(root, "html"))
            sys.exit(0)
        replay(workspace(root, "replay"))
        accepted(root)
        watched(root)
        desktop_long(root)
        activity(root)
        awaiting_review(root)
        four_panes(root)
        completed(root)
        scene = workspace(root, "tests")
        html_text(scene)
        live_dialect(scene)
        quotes(scene)
        tables(scene)
        lists(scene)
        headings(scene)
        markdown(scene)
        privacy(scene)
        refusals(scene, root)
        scrolling(scene, 1)
        scrolling(scene, 2048)
        limits(scene)
        activity_packets(scene)
        renderer_poll(scene)
        renderer_batch(scene)
        large_panes(scene)
        activity_capacity(scene)
