"""Exercise queue buttons, editor isolation and race handling through the native controller."""
from contextlib import closing
from dataclasses import replace
from pathlib import Path
from struct import pack
import json
import tempfile
import time
import unittest
from unittest.mock import patch

from delivery_test import FIRST, NEXT, TYPING, preview_child, rows, workspace
from harness_test import draw, text
from outbox_test import screen
from panes_test import click, image
from queue_page import QueuePage, StaleQueue


def request(view, name, slot=1):
    view.schedule.drawn(view.window)
    event = click(view.window, f"pane-{slot}/queue-{name}") if isinstance(name, str) else view.window.action(name)
    assert event[0] == "queued", event
    return view.schedule.queued(view.window, *event[1])


def until(view, expected):
    for _ in range(300):
        result = view.advance(125, "poll")
        if result.outcome == expected:
            return result
        assert result.outcome in ("starting", "accepted"), result
        time.sleep(.005)
    raise AssertionError(expected)


def start(view, prompts):
    view.type("initial")
    view.press("submit")
    view.press("now")
    until(view, "accepted")
    for prompt in prompts:
        view.type(prompt)
        assert view.press("submit").outcome == "queued"


def contents(view):
    return [e.text for e in view.schedule.current[61].pane.queue]


def replace_text(window, value):
    window.send(11, 2, value="a")
    window.send(14, value=value)


class QueueTest(unittest.TestCase):
    def setUp(self):
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        self.root = Path(directory.name)
        self.scene = workspace(self.root, "queue")
        self.client = preview_child(self.root)

    def finish(self):
        for name in ("initial", "initial-end"):
            (self.root / "project" / name).touch()

    def test_projection(self):
        from host import Display
        from preview_test import snapshot

        def project(rows, prior=0, action=0, state=5, thread=61, version=99, suffix=b"", result=None):
            data = bytearray(pack("<IIqq", prior, action, thread, version))
            for value in rows:
                data += pack("<I", len(value)) + value
            w.request(108, 1, state, len(rows), data + suffix)
            response = w.task.stdout.read(1)
            if result is None:
                self.assertEqual(response, b"\xff")
                return
            self.assertEqual(response, bytes([result]))
            w.receive()
            if result:
                old.send(65, 1, state, result*16+len(rows), rows[result-1].decode())
            else:
                old.send(44, 1, state, len(rows))
            self.assertEqual(w.tree, old.tree)
            self.assertEqual(w.commands, old.commands)
            self.assertEqual(w.layout, old.layout)

        with closing(Display(self.scene, page=snapshot())) as page, closing(Display(self.scene, page=snapshot())) as reference:
            w, old = page.window, reference.window
            before = w.handover(), w.editors()
            rows = [chr(0x1F600+i).encode()*140 for i in range(9)]
            project(rows, result=1)
            for i in range(9):
                project(rows, i, 65, result=(i+1)%9+1)
            for i in range(8, -1, -1):
                project(rows, (i+1)%9, 66, result=i+1)
            project(rows, 1, 65)
            project(rows, 0, 65, version=98)
            project(rows, 0, 66, thread=62)
            project(rows, 9)
            project(rows, 0, 67)
            project(rows[:2], suffix=b"x")
            project(rows[:2], 0, 65)
            project(rows[:2], 0, 65, state=10)
            for bad in (b"\xff", b"\0", b"x"*561):
                project([b"new", bad])
            project(rows, 0, 66, result=9)
            project(rows[:2], 8, result=2)
            for state in (7, 8, 12):
                project(rows, 1, state=state, result=0)
                project(rows, 0, 65, state=state)
            project([], state=9)
            project([], state=0, result=0)
            self.assertEqual((w.handover(), w.editors()), before)

    def test_cursor(self):
        from host import Display
        from preview_test import snapshot

        def project(hint, action, expected, *, slot=1, version=70, count=3, restore=b""):
            panel = pack("<IIqq", hint, action, 60+slot, version) + (pack("<I", 1)+b"x")*count
            w.request(109, slot, 5, count, panel + restore)
            self.assertEqual(w.task.stdout.read(1), bytes([expected]))
            if expected <= 9:
                receipt = w.task.stdout.read(36)
                self.assertEqual(receipt[9*(slot-1):9*slot], pack("<qB", 60+slot, expected))
                w.receive()

        def visible(position, *, slot=1, wanted=0, version=70):
            w.request(110, slot, wanted, 0, "")
            data = pack("<qqB", 60+slot, version, position) if position else bytes(17)
            self.assertEqual(w.task.stdout.read(17), data)

        with closing(Display(self.scene, page=snapshot())) as page:
            w = page.window
            before = w.handover(), w.editors()
            project(0, 0, 1)
            project(3, 0, 3, slot=2)
            visible(0)
            project(1, 65, 255)
            w.request(110, 0, 0, 0, "")
            visible(1)
            visible(0, wanted=2)
            visible(3, slot=2)
            project(1, 65, 255, version=69)
            project(2, 65, 255)
            visible(1)
            project(1, 65, 2)
            visible(0)
            visible(3, slot=2)
            project(0, 0, 2, version=71)
            w.request(110, 0, 0, 0, "")
            visible(2, version=71)
            project(10, 0, 255)
            project(0, 0, 1, count=1, version=72)
            w.request(110, 0, 0, 0, "")
            project(1, 66, 254, count=1, version=72)
            visible(1, version=72)
            for bad in (bytes(35), bytes(37), pack("<qB", 61, 10)+bytes(27),
                        pack("<qB", 61, 1)*2+bytes(18), pack("<qB", -1, 1)+bytes(27),
                        pack("<qB", 0, 1)+bytes(27), pack("<qB", 61, 0)+bytes(27)):
                project(0, 1, 255, restore=bad)
                visible(1, version=72)
            receipt = pack("<qBqB", 62, 2, 61, 9)+bytes(18)
            project(1, 1, 255, restore=receipt)
            project(0, 1, 3, restore=receipt)
            project(0, 1, 2, slot=2, restore=receipt)
            visible(0)
            visible(0, slot=2)
            w.request(110, 0, 0, 0, "")
            visible(3)
            visible(2, slot=2)
            self.assertEqual((w.handover(), w.editors()), before)

    def test_timers(self):
        from delivery_wire import exact
        from host import Display
        from preview_test import snapshot
        from random import Random

        with closing(Display(self.scene, page=snapshot(panes=4))) as page:
            w = page.window
            before = w.editors(), w.handover()
            # The candidate renderer checks the complete previous layout
            # before the worker removes any bindings. Slot order may change.
            for old, states, expected in (
                    ((64, 63, 62, 61), (6, 5, 4, 1), 1),
                    ((61, 70, 63, 71), (2, 0, 5, 3), 2),
                    ((61, 70, 63, 71), (2, 7, 5, 9), 1),
                    ((61, 61, 0, 0), (0, 0, 0, 0), 0),
                    ((61, 0, 62, 0), (0, 0, 0, 0), 0),
                    ((61, 0, 0, 0), (10, 0, 0, 0), 0)):
                w.request(111, 0, 0, 0, pack("<I4B4q", 255, *states, *old))
                self.assertEqual(exact(w.task, 1, 1), bytes([expected]))
            timers = bytes(64)
            due = {}
            rng = Random(111)
            now = 100
            for step in range(1024):
                thread = 61 + (step % 4 if step < 8 else rng.randrange(4))
                delay = 125 if step < 8 else rng.choice((0, 1, 125, 250, 1000))
                now += 0 if step < 8 else rng.randrange(4)
                due.pop(thread, None)
                if delay:
                    due[thread] = now+delay
                w.request(111, delay, 0, 0, pack("<qq", thread, now)+timers)
                ordered = sorted(due.items(), key=lambda row: row[1])
                slot = ordered[0][0]-60 if ordered else 0
                self.assertEqual(exact(w.task, 1, 1), bytes([slot]))
                timers = exact(w.task, 64, 64)
                self.assertEqual(timers, b"".join(pack("<qq", *r) for r in ordered).ljust(64, b"\0"))
                self.assertEqual(exact(w.task, 32, 32), pack("<4q", 61, 62, 63, 64))

            def refuse(thread, now, delay, data):
                w.request(111, delay, 0, 0, pack("<qq", thread, now)+data)
                self.assertEqual(exact(w.task, 1, 1), b"\xff")

            for args in ((61, -1, 0), (61, 2**63-1, 1), (61, 0, 1001), (0, 1, 1), (65, 1, 0)):
                refuse(*args, timers)
            for fields in ((0, 1), (65, 1), (61, 0), (61, -1), (0, 0, 62, 1),
                           (61, 1, 61, 2), (62, 2, 61, 1)):
                refuse(0, 0, 0, pack("<"+"q"*len(fields), *fields).ljust(64, b"\0"))
            refuse(0, 0, 0, timers[:-1])
            refuse(0, 0, 0, timers+b"x")
            w.request(111, 1000, 0, 0, pack("<qq", 62, 2**63-1001)+bytes(64))
            self.assertEqual(exact(w.task, 97, 97), b"\x02"+pack("<qq", 62, 2**63-1)
                             + bytes(48)+pack("<4q", 61, 62, 63, 64))
            self.assertEqual((w.editors(), w.handover()), before)

    def test_unchanged_poll_skips_editor_snapshot(self):
        with screen(self.scene, client=self.client) as v:
            start(v, ["one", "two"])
            active = until(v, "accepted")
            request(v, 65)
            v.schedule.drawn(v.window)
            before = v.schedule.visible(1)
            with patch.object(v.window, "editors", side_effect=AssertionError):
                for _ in range(100):
                    v.schedule.accept(replace(active), v.window)
            self.assertEqual(v.schedule.visible(1), before)
            self.assertEqual(before.index, 1)

    def test_cursor_follows_thread(self):
        from host import Display
        from panes_test import store

        with screen(self.scene, client=self.client) as v:
            start(v, ["one", "two", "three"])
            request(v, 65)
            v.act(request(v, 68))
            self.assertEqual(text(v.window, "pane-1/queue"), "two")
            request(v, 66)
            self.assertEqual(text(v.window, "pane-1/queue"), "three")
            original = v.window
            store(self.scene, "save-layout", 62, 61)
            with closing(Display(self.scene)) as page:
                v.window = page.window
                self.assertFalse(v.outbox.attach(v.window.editors()))
                with patch.object(v.window, "editors", side_effect=AssertionError):
                    v.schedule.bind_renderer(v.window)
                    v.clock[0] += 125
                    self.assertIsNone(v.schedule.next(original))
                    self.assertEqual(v.schedule.next(v.window), ("poll", 2))
                self.assertEqual(text(v.window, "pane-2/queue"), "three")
                v.schedule.drawn(original)
                self.assertRaises(StaleQueue, v.schedule.visible, 2)
                v.schedule.drawn(v.window)
                self.assertRaises(StaleQueue, v.schedule.queued, original, 69, 1, 1)
                self.assertRaises(StaleQueue, v.schedule.visible, 1)
                self.assertEqual(v.schedule.visible(2).index, 1)
                self.assertEqual(request(v, "edit", 2).source.thread, 61)
                v.act("stop", 2)

    def test_move_edit_and_restart(self):
        with screen(self.scene, client=self.client, preview=True) as v:
            start(v, [FIRST, NEXT, "third"])
            v.type(TYPING)
            v.window.send(0, 1)
            v.type("sibling", 2)
            state = v.window.handover()
            original = image(self.scene)
            self.assertNotIn("summer 夏🦀  cafe\u0301".encode(), state)
            self.assertEqual(text(v.window, "pane-1/queue"), "summer 夏🦀  cafe\u0301")
            for width, height in ((480, 600), (1420, 900)):
                v.window.send(29, 1 if width == 480 else 2)
                v.window.send(16, 0, width, height)
                draw(self.scene, v.window)
                self.assertIsNone(request(v, "next"))
                self.assertEqual(text(v.window, "pane-1/queue"), "next אב")
                v.act(request(v, "up"))
                self.assertEqual(contents(v), [NEXT, FIRST, "third"])
                v.act(request(v, "down"))
                self.assertEqual(contents(v), [FIRST, NEXT, "third"])
                self.assertIsNone(request(v, "next"))
                self.assertIsNone(request(v, "next"))
            self.assertEqual(v.window.active, 2)
            v.window.send(29, 1)
            self.assertEqual(v.window.action(67), ("ignore", ()))
            request(v, 66)
            self.assertEqual(v.window.action(68), ("ignore", ()))
            request(v, 66)
            edit = request(v, "edit")
            source = edit.editing(v.act(edit))
            self.assertEqual(source.index, 1)
            state = v.window.handover()
            with closing(QueuePage(self.scene, source)) as page:
                w = page.window
                w.send(16, 0, 480, 360)
                draw(self.scene, w)
                replace_text(w, "short edit")
                self.assertEqual(w.geometry(0, 10).origin, 0)
                w.send(11, 2, value="z")
                self.assertEqual(w.action(15), click(w, "draft-cancel"))
                self.assertEqual(w.action(13), click(w, "draft-commit"))
                self.assertEqual(w.action(13), ("amend", ()))
                self.assertEqual(w.record()[1], NEXT.encode())
                replace_text(w, "/brain no")
                self.assertEqual(v.act(page.amendment()).reason, "command")
                w.send(11, 2, value="z")
                self.assertFalse(page.changed())
                replace_text(w, " \t ")
                self.assertEqual(v.act(page.amendment()).reason, "invalid")
                replace_text(w, "  changed\n夏🦀  ")
                old = page.amendment()
                self.assertTrue(page.changed())
                saved = v.act(old)
                self.assertEqual(saved.reason, "paused")
                self.assertRaises(StaleQueue, v.act, old)
                # New input buffered during a successful write can be saved
                # again, while replaying the old response must fail.
                page.saved(old, saved)
                self.assertFalse(page.changed())
                self.assertRaises(StaleQueue, page.saved, old, saved)
                w.send(14, value="new")
                again = page.amendment()
                page.saved(again, v.act(again))
                self.assertEqual(contents(v)[1], "  changed\n夏🦀  new")
                w.send(11, 2, value="z")
                self.assertEqual(v.act(page.amendment()).reason, "paused")
            self.assertEqual(contents(v), [FIRST, "  changed\n夏🦀  ", "third"])
            self.assertEqual(v.window.handover(), state)
            self.assertNotIn(b"changed", state)
            self.assertEqual(image(self.scene), original)
            self.assertEqual(v.act(request(v, 70)).reason, "occupied")
            self.assertEqual(v.editor(1).text, TYPING)
            self.finish()
            self.assertFalse(until(v, "completed").pane.running)
            self.assertFalse(v.schedule.due)
        with screen(self.scene, client=self.client) as v:
            self.assertFalse(v.schedule.due)
            self.assertEqual(contents(v), [FIRST, "  changed\n夏🦀  ", "third"])
            self.assertEqual(v.editor(2).text, "sibling")
            v.window.send(29, 1)
            v.window.send(11, 2, value="a")
            v.window.send(6)
            v.save()
            request(v, 65)
            self.assertEqual(v.act(request(v, "withdraw")).reason, "withdrawn")
            self.assertEqual(v.editor(1).text, "  changed\n夏🦀  ")
            self.assertEqual(contents(v), [FIRST, "third"])
            self.assertEqual(len(rows(self.scene, "reply_turns")), 1)

    def test_stale_and_reclaimed_countdown(self):
        with screen(self.scene, client=self.client) as v:
            start(v, ["first", NEXT, NEXT])
            request(v, 65)
            late = request(v, 69)
            self.assertRaises(StaleQueue, v.act, late, 2)
            v.act(request(v, 68))
            # Both previews have the same text. GTK still shows the prior
            # version until it paints, so even a valid new index must wait.
            self.assertRaises(StaleQueue, v.schedule.queued, v.window, 69, 1, 2)
            self.assertRaises(StaleQueue, v.schedule.visible, 1)
            self.assertRaises(StaleQueue, v.act, late)
            self.assertRaises(StaleQueue, v.act, replace(late, source=replace(late.source, index=-1)))
            self.finish()
            result = until(v, "completed")
            self.assertEqual(result.pane.job.text, "first")
            self.assertEqual(contents(v), [NEXT, NEXT])
            request(v, 66)
            edit = request(v, 69)
            self.assertEqual(edit.source.index, 0)
            source = edit.editing(v.act(edit))
            self.assertEqual(source.index, 1)
            self.assertEqual(contents(v), ["first", NEXT, NEXT])
            self.assertFalse(v.schedule.due)
            with closing(QueuePage(self.scene, source)) as page:
                replace_text(page.window, "held replacement")
                v.act(request(v, 67))
                self.assertRaises(StaleQueue, v.act, page.amendment())
                self.assertEqual(page.window.record()[1], b"held replacement")
                self.assertEqual(contents(v), [NEXT, "first", NEXT])
            self.assertEqual(v.press("resume").pane.job.text, NEXT)
            v.press("undo")
            self.assertEqual(len(rows(self.scene, "reply_turns")), 1)

    def test_native_excerpts(self):
        reference = Path(__file__).resolve().parents[1] / "send/reference/excerpts.json"
        cases = json.loads(reference.read_text())
        self.assertEqual(len(cases), 8)
        with screen(self.scene, client=self.client) as v:
            start(v, [raw for raw, _ in cases])
            queue = v.schedule.current[61].pane.queue
            self.assertEqual([entry.text for entry in queue], [raw for raw, _ in cases])
            for _, expected in cases:
                self.assertEqual(text(v.window, "pane-1/queue"), expected)
                request(v, 65)
            for _, expected in reversed(cases):
                request(v, 66)
                self.assertEqual(text(v.window, "pane-1/queue"), expected)
            self.finish()
            until(v, "completed")

    def test_exact_limit_and_private_excerpt(self):
        with screen(self.scene, client=self.client) as v:
            start(v, ["test"])
            edit = request(v, 69)
            source = edit.editing(v.act(edit))
            limit = "🦀" * 32768
            self.assertEqual(v.act(source.request("amend", limit)).reason, "paused")
            self.assertEqual(text(v.window, "pane-1/queue"), limit[:140])
            edit = request(v, 69)
            with closing(QueuePage(self.scene, edit.editing(v.act(edit)))) as page:
                self.assertFalse(page.changed())
                self.assertEqual(page.window.action(16, 1), ("limit", ()))
                self.assertEqual(page.amendment().text, limit)
            self.finish()
            until(v, "completed")


if __name__ == "__main__":
    unittest.main()
