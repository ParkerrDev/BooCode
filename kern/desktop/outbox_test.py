"""Exercise the GTK host's send schedule with a compiled desktop and offline provider."""
from contextlib import closing, contextmanager
from dataclasses import replace
from pathlib import Path
import tempfile
import time
import unittest

from delivery_test import CLIENT, FIRST, NEXT, TYPING, private, rows, workspace
from delivery_editor import Change, current_editor
from grok_review import Decision, DecisionResult, Requests, decide
from host import Display
from outbox import BUTTONS, Outbox, Schedule, controls, editors, message, refreshed, status
from panes_test import click, store
from recovery import Recovery


class Screen:
    def __init__(self, scene, window, outbox, clock):
        self.scene, self.window, self.outbox, self.clock = scene, window, outbox, clock
        self.schedule = Schedule(lambda: clock[0])
        for update in outbox.attach(window.editors()):
            self.schedule.accept(update, window)
        self.schedule.bind_renderer(window)

    def editor(self, slot):
        return current_editor(self.window, slot)

    def type(self, text, slot=1):
        self.window.send(29, slot)
        self.window.send(14, value=text)
        self.save()

    def save(self):
        self.outbox.save(self.window.editors())

    def act(self, command, slot=1):
        editor = self.editor(slot)
        grant = None
        if command == "poll":
            update, grant = self.outbox.poll(editor, self.schedule.needs_binding(editor.thread))
        else:
            update = self.outbox.act(editor, command)
        self.schedule.accept(update, self.window, grant)
        if update.change:
            self.save()
        return update

    def press(self, command, slot=1):
        code = BUTTONS.index(command)
        key = f"delivery-{code}" if code else "send"
        assert click(self.window, f"pane-{slot}/{key}") == ("delivery", (code, slot))
        return self.act(command, slot)

    def advance(self, milliseconds, command, slot=1):
        self.clock[0] += milliseconds
        assert self.schedule.next(self.window) == (command, slot)
        return self.act(command, slot)


@contextmanager
def screen(scene, *, client=CLIENT, preview=False, activity=False, provider="Claude", review_ms=None):
    clock = [100]
    with closing(Recovery(scene, private(scene), 1)) as recovery, \
            closing(Display(scene, recovery=recovery)) as display, \
            closing(Outbox(scene, recovery, {provider: client}, clock=lambda: clock[0],
                           timeout_ms=6000, preview=preview, activity=activity, review_ms=review_ms)) as box:
        yield Screen(scene, display.window, box, clock)


class OutboxTest(unittest.TestCase):
    def setUp(self):
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        self.scene = workspace(Path(directory.name), "desktop")

    def test_explicit_executables(self):
        from window import launch

        def programs(options):
            args = ["--workspace", "work", "--recovery", "private"]
            for value in options:
                args.extend(("--delivery", value))
            return launch(args).enabled

        self.assertEqual(programs([]), {})
        self.assertEqual(programs([f"Claude={CLIENT}"]), {"Claude": CLIENT})
        self.assertEqual(programs([f"OpenCode={CLIENT}"]), {"OpenCode": CLIENT})
        for args in (["Claude"], ["Codex=cli"], ["Other=/a"], ["Grok=/a", "Grok=/b"],
                     ["opencode=/a"], ["OpenCode=relative"], ["OpenCode=/a", "OpenCode=/b"]):
            self.assertRaises(ValueError, programs, args)

    def test_opencode_saved_results_and_restart(self):
        options = dict(client=CLIENT.with_name("opencode_fixture.py"), provider="OpenCode",
                       preview=True, review_ms=4000)
        for case, outcome, saved in (("usage", "completed", "final"),
                                     ("split", "completed", "π🦀\n\nnext\nline"),
                                     ("malformed", "failed", "Invalid structured provider response"),
                                     ("stopmeta", "stopped", "Stopped")):
            scene = workspace(self.scene.directory.parent, case, provider="OpenCode", folder=case+"-root")
            prompt = case + ' "π"\n'
            with self.subTest(case=case), screen(scene, **options) as view:
                view.type(prompt)
                self.assertEqual(view.press("submit").outcome, "held")
                self.assertEqual(view.press("now").outcome, "starting")
                view.type(TYPING)
                accepted = stopped = False
                for _ in range(600):
                    update = view.advance(125, "poll")
                    self.assertIsNone(update.review)
                    if update.outcome == outcome:
                        break
                    self.assertIn(update.outcome, ("starting", "accepted", "stopping"))
                    accepted |= update.outcome == "accepted"
                    if case == "stopmeta" and update.batch == b"waiting"+bytes(12) and not stopped:
                        self.assertTrue(accepted)
                        self.assertEqual(view.press("stop").outcome, "stopping")
                        stopped = True
                    time.sleep(.005)
                self.assertTrue(accepted)
                self.assertEqual(stopped, case == "stopmeta")
                self.assertEqual(update.outcome, outcome)
                self.assertEqual(view.editor(1).text, TYPING)
                self.assertFalse(view.schedule.due)
            store(scene, "compact")
            with screen(scene, **options) as reopened:
                self.assertFalse(reopened.schedule.due)
                self.assertEqual(reopened.editor(1).text, TYPING)
                self.assertEqual(len(rows(scene, "reply_turns")), 1)
                self.assertEqual(rows(scene, "messages")[-1][3], saved)
                ticket, = rows(scene, "send_tickets")
                self.assertEqual(ticket[-2], prompt)
                usage = rows(scene, "reply_usage")
                if outcome == "completed":
                    self.assertEqual(usage[0][3], "opencode")
                    expected = (9, 12, 4, 16, 9, 187500) if case == "usage" else (None,)*6
                    self.assertEqual(usage[0][5:], expected)
                else:
                    self.assertFalse(usage)

    def test_opencode_requires_mapped_provider_and_unchanged_pane(self):
        scene = workspace(self.scene.directory.parent, "unmapped", provider="OpenCode")
        with screen(scene) as view:
            view.type(FIRST)
            self.assertEqual(view.press("submit").outcome, "blocked")
            self.assertEqual(view.editor(1).text, FIRST)
        with screen(scene, client=CLIENT.with_name("opencode_fixture.py"), provider="OpenCode") as view:
            self.assertEqual(view.press("submit").outcome, "held")
            store(scene, "save-layout", 62, 61)
            self.assertEqual(view.press("now").outcome, "recovered")
            self.assertEqual(view.editor(1).text, FIRST)
            self.assertFalse(rows(scene, "send_tickets"))
            self.assertFalse(rows(scene, "reply_turns"))

    def test_review_requires_original_displayed_choice(self):
        scene = workspace(self.scene.directory.parent, "reviews", provider="Grok", folder="repeat")
        with screen(scene, client=CLIENT.with_name("review_fixture.py"), provider="Grok",
                    review_ms=4000, preview=True) as view:
            results = []
            def submit(item, choice):
                results.append(decide(view.outbox, item, choice))
            requests = Requests(view.schedule, submit)

            def offered():
                for _ in range(300):
                    update = view.advance(125, "poll")
                    item = requests.current()
                    if item:
                        self.assertIs(item, update.review)
                        return item
                    time.sleep(.005)
                self.fail("missing Grok request")

            view.type("review")
            view.press("submit")
            view.press("now")
            view.type(TYPING, 2)
            first = offered()
            self.assertEqual(first.description, "Grok · Read 1 ")
            self.assertIsNone(requests.current(False))
            self.assertFalse(requests.answer(first, 1, Decision.ALLOW_ONCE))
            self.assertIs(requests.current(), first)
            self.assertFalse(requests.answer(first, 2, Decision.ALLOW_ONCE))
            self.assertFalse(requests.answer(replace(first), 1, Decision.ALLOW_ONCE))
            self.assertFalse(requests.answer(first, 1, "ALLOW_ONCE"))
            late = Requests(view.schedule, submit, lambda: first.expires_ns)
            self.assertIsNone(late.current())
            self.assertFalse(results)
            view.advance(125, "poll")
            self.assertTrue(requests.answer(first, 1, Decision.ALLOW_ONCE))
            self.assertIsNone(requests.current())
            second = offered()
            self.assertFalse(requests.answer(first, 1, Decision.ALLOW_ONCE))
            self.assertEqual(decide(view.outbox, first, Decision.ALLOW_ONCE), DecisionResult.STALE)
            self.assertEqual(second.description, "Grok · Read 2 ")
            self.assertTrue(requests.answer(second, 1, Decision.DENY))
            self.assertFalse(requests.answer(second, 1, Decision.ALLOW_ONCE))
            self.assertEqual(results, [DecisionResult.SENT, DecisionResult.SENT])
            for _ in range(300):
                result = view.advance(125, "poll")
                self.assertIsNone(result.review)
                if result.outcome == "completed":
                    break
                self.assertEqual(result.outcome, "accepted")
                time.sleep(.005)
            else:
                self.fail("Grok review failed to finish")
            self.assertIsNone(requests.current())
            self.assertEqual(view.editor(2).text, TYPING)
            self.assertEqual(rows(scene, "messages")[-1][3], "denied")

    def test_clear_matches_keyboard_and_refuses_stale_text(self):
        for draft in (FIRST, "z" * 131072):
            with closing(Display(self.scene)) as original, closing(Display(self.scene)) as replacement:
                a, b = original.window, replacement.window
                for window in (a, b):
                    window.send(14, value=draft)
                    window.send(0, 1)
                    window.send(29, 2)
                before = b.handover()
                source = editors(b.editors())[0]
                b.send(45, 1, source.anchor, source.caret, "X" + draft[1:])
                b.send(45, 1, source.caret, source.anchor, draft)
                b.send(45, 2, source.anchor, source.caret, draft)
                self.assertEqual(b.handover(), before)
                a.send(29, 1)
                a.send(11, 2, value="a")
                a.send(6)
                a.send(29, 2)
                self.assertTrue(Change(source, "").apply(b))
                self.assertEqual(a.tree, b.tree)
                self.assertEqual(a.handover(), b.handover())
                self.assertEqual(b.active, 2)
                for window in (a, b):
                    window.send(29, 1)
                    window.send(11, 2, value="z")
                    self.assertEqual(window.record()[1], draft.encode())
                self.assertEqual(a.handover(), b.handover())

    def test_refusal_keeps_earlier_idle_binding(self):
        from preview_test import snapshot

        with screen(self.scene) as view:
            view.type(FIRST, 2)
            view.press("submit", 2)
            before = dict(view.outbox.bound)
            replacement = snapshot(first=70).replace(b" 62 ", b" 71 ")
            with closing(Display(self.scene, page=replacement)) as page:
                with self.assertRaisesRegex(ValueError, "Undo or stop"):
                    view.schedule.check_layout(page.window)
                with self.assertRaisesRegex(ValueError, "Stop the send"):
                    view.outbox.attach(page.window.editors())
            self.assertEqual(view.outbox.bound, before)
            self.assertFalse(view.outbox.attach(view.window.editors()))
            self.assertEqual(view.press("undo", 2).outcome, "recovered")

    def test_cancel_due_tick_preserves_other_pane(self):
        from preview_test import snapshot

        with screen(self.scene) as view:
            for slot in (2, 1):
                view.type(FIRST, slot)
                view.press("submit", slot)
            view.clock[0] += 1000
            schedule = view.schedule
            self.assertEqual(schedule.next(view.window), ("tick", 2))
            with closing(Display(self.scene, page=snapshot(first=70))) as page:
                self.assertRaises(ValueError, schedule.check_layout, page.window)
                schedule.cancel_tick(page.window)
                self.assertEqual(schedule.next(view.window), ("tick", 2))
            schedule.cancel_tick(view.window)
            self.assertEqual(schedule.next(view.window), ("tick", 1))
            view.advance(0, "tick")
            view.press("undo", 1)
            self.assertIsNone(schedule.due)
            self.assertEqual(view.press("undo", 2).outcome, "recovered")
            self.assertFalse(rows(self.scene, "reply_turns"))

    def test_inactive_countdown_and_withdraw(self):
        with screen(self.scene) as view:
            self.assertTrue(view.schedule.can_copy_draft())
            view.type(FIRST)
            view.type(NEXT, 2)
            self.assertEqual(status(view.press("submit")), 3)
            self.assertEqual(view.window.active, 2)
            self.assertEqual(view.schedule.escape(61), "undo")
            self.assertFalse(view.schedule.can_copy_draft())
            self.assertIsNone(view.schedule.next(view.window))
            self.assertEqual(status(view.advance(1000, "tick")), 2)
            self.assertEqual(status(view.advance(1000, "tick")), 1)
            self.assertEqual(view.press("undo").outcome, "recovered")
            self.assertEqual(view.editor(1).text, FIRST)
            self.assertEqual(view.editor(2).text, NEXT)
            view.press("submit", 2)
            view.type(TYPING, 2)
            self.assertEqual(status(view.press("undo", 2)), 9)
            self.assertIn("Clear", message(view.press("withdraw", 2)))
            self.assertEqual(view.editor(2).text, TYPING)
            view.window.send(11, 2, value="a")
            view.window.send(6)
            view.save()
            self.assertEqual(status(view.press("withdraw", 2)), 0)
            self.assertEqual(view.editor(2).text, NEXT)
            self.assertFalse(view.schedule.due)
            self.assertFalse(rows(self.scene, "reply_turns"))

    def test_transcript_refresh_and_changed_layout(self):
        with screen(self.scene) as view:
            view.type('paired "π"\n')
            view.press("submit")
            self.assertEqual(view.advance(3000, "tick").outcome, "starting")
            self.assertEqual(view.schedule.escape(61), "stop")
            view.type(TYPING)
            view.type(NEXT, 2)
            saved = view.window.editors()
            for expected in ("accepted", "completed"):
                for _ in range(600):
                    event = view.advance(125, "poll")
                    if event.outcome == expected:
                        break
                    self.assertIn(event.outcome, ("starting", "accepted"))
                    time.sleep(.01)
                self.assertEqual(event.outcome, expected)
                self.assertTrue(view.schedule.refresh)
                view.schedule.refresh = False
                with closing(refreshed(self.scene, view.window.handover(), saved)) as replacement:
                    self.assertEqual(replacement.window.editors(), saved)
                    self.assertFalse(view.outbox.attach(saved))
            self.assertFalse(view.schedule.due)
            self.assertEqual(len(rows(self.scene, "reply_turns")), 1)
            self.assertEqual(view.window.editors(), saved)
            view.press("submit")
            store(self.scene, "save-layout", 62, 61)
            self.assertRaises(ValueError, refreshed, self.scene, view.window.handover(), view.window.editors())
            store(self.scene, "save-layout", 62)
            with closing(Display(self.scene)) as replacement:
                self.assertRaises(ValueError, view.schedule.check_layout, replacement.window)
                self.assertRaises(ValueError, view.outbox.attach, replacement.window.editors())
            self.assertEqual(view.press("undo").outcome, "recovered")
            self.assertEqual(view.editor(1).text, TYPING)

    def test_reopen_and_delete(self):
        with screen(self.scene) as view:
            view.type(FIRST)
            view.press("submit")
        with screen(self.scene) as view:
            self.assertFalse(view.schedule.due)
            self.assertEqual(view.editor(1).text, FIRST)
            view.window.send(11, 2, value="a")
            view.window.send(6)
            view.save()
        with screen(self.scene) as view:
            self.assertEqual(view.editor(1).text, "")
            self.assertFalse(view.schedule.due)
            self.assertFalse(rows(self.scene, "reply_turns"))

    def test_paused_follow_up_and_stop(self):
        with screen(self.scene) as view:
            view.type('stopmeta "π"\n')
            view.press("submit")
            self.assertEqual(view.press("now").outcome, "starting")
            for _ in range(600):
                if view.advance(125, "poll").outcome == "accepted":
                    break
                time.sleep(.01)
            self.assertEqual(status(view.schedule.current[61]), 5)
            view.type(NEXT)
            self.assertEqual(view.press("submit").outcome, "queued")
            self.assertEqual(controls(view.press("pause")), (10, 1))
            self.assertEqual(view.schedule.escape(61), "stop")
            self.assertEqual(controls(view.press("resume")), (5, 1))
            view.press("pause")
            view.type(TYPING)
            self.assertEqual(status(view.press("stop")), 6)
            self.assertTrue(view.schedule.in_flight(61))
            self.assertIsNone(view.schedule.escape(61))
            for _ in range(600):
                if view.advance(125, "poll").outcome == "stopped":
                    break
                time.sleep(.01)
            self.assertEqual(controls(view.schedule.current[61]), (9, 1))
            self.assertFalse(view.schedule.can_copy_draft())
            self.assertFalse(view.schedule.in_flight(61))
            self.assertFalse(view.schedule.due)
            self.assertEqual(view.editor(1).text, TYPING)
            self.assertEqual(len(rows(self.scene, "reply_turns")), 1)

    def test_conflicting_recovery(self):
        with screen(self.scene) as view:
            view.type(FIRST)
            view.press("submit")
            view.type(TYPING)
        with screen(self.scene) as view:
            self.assertEqual(status(view.schedule.current[61]), 8)
            self.assertFalse(view.schedule.can_copy_draft())
            self.assertFalse(view.schedule.due)
            self.assertEqual(view.press("submit").reason, "draft-conflict")
            self.assertEqual(controls(view.press("preserve")), (11, 1))
            self.assertNotIn("pane-1/delivery-5", {node.key for node in view.window.tree})
            self.assertEqual(view.act("resume").reason, "review")
            self.assertEqual(view.editor(1).text, TYPING)
            self.assertFalse(view.schedule.due)
            self.assertFalse(rows(self.scene, "reply_turns"))


if __name__ == "__main__":
    unittest.main()
