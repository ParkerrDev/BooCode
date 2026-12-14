"""Exercise queue buttons, editor isolation and race handling through the native controller."""
from contextlib import closing
from dataclasses import replace
from pathlib import Path
import tempfile
import time
import unittest

from delivery_test import FIRST, NEXT, TYPING, preview_child, rows, workspace
from harness_test import draw, text
from outbox_test import screen
from panes_test import click, image
from queue_page import QueuePage, StaleQueue, excerpt


def request(view, name, slot=1):
    view.schedule.drawn()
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

    def test_move_edit_and_restart(self):
        with screen(self.scene, client=self.client, preview=True) as v:
            start(v, [FIRST, NEXT, "third"])
            v.type(TYPING)
            v.window.send(0, 1)
            v.type("sibling", 2)
            state = v.window.handover()
            original = image(self.scene)
            self.assertNotIn(excerpt(FIRST).encode(), state)
            self.assertEqual(text(v.window, "pane-1/queue"), excerpt(FIRST))
            for width, height in ((480, 600), (1420, 900)):
                v.window.send(29, 1 if width == 480 else 2)
                v.window.send(16, 0, width, height)
                draw(self.scene, v.window)
                self.assertIsNone(request(v, "next"))
                self.assertEqual(text(v.window, "pane-1/queue"), excerpt(NEXT))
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

    def test_exact_limit_and_private_excerpt(self):
        self.assertEqual(excerpt("\u2000\x1cA\x7f\x9f\nZ\xa0"), " A   Z")
        self.assertEqual(excerpt("🦀"*141), "🦀"*140)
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
