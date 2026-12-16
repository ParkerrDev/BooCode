"""Offscreen live replies. Exercise real acceptance and offline native renderer packets."""
from contextlib import closing, ExitStack
from dataclasses import replace
from pathlib import Path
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
            assert a.tree == b.tree and a.layout == b.layout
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
            large_panes(workspace(root, "panes"))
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
