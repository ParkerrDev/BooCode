"""Rewind saved terminal results from the bound sender, with no GTK or live provider."""
from contextlib import closing, ExitStack
from dataclasses import replace
from pathlib import Path
import subprocess
from tempfile import TemporaryDirectory
import time
import unittest

from host import HERE, connect
from outbox import controls
from outbox_test import screen, workspace
from panes_test import check_order, click, image, store
from preview import Preview
from preview_test import body, refresh, wait_for_prefix
from rewind import Rewind, review
import rewind_material_test as material
from rewind_test import ARGS, MESSAGES, THREADS, TURNS, refused, rows, sample, snapshot
from rewind_test import replace as replace_table
from search import Search
from transfer_test import split_state
from forms.table import parse

STOP, FAIL = parse((HERE/"reference/rewind_final.kn").read_text()).rows


def poll(view, goal, slot=1):
    for _ in range(600):
        update = view.act("poll", slot)
        if update.outcome == goal:
            return update
        assert update.outcome in ("starting", "accepted", "stopping"), update
        time.sleep(.005)
    raise AssertionError(f"timed out waiting for {goal}")


def launch(view, prompt, slot=1):
    view.type(prompt, slot)
    assert view.press("submit", slot).outcome == "held"
    assert view.press("now", slot).outcome == "starting"
    update = poll(view, "accepted", slot)
    assert update.turn and view.schedule.in_flight(view.editor(slot).thread)
    assert view.window.action(71, slot) == ("unavailable", ())
    return update


def late(scene, turn, thread=61):
    before = image(scene)
    for kind, data in (("assistant", b"late answer"), ("failed", b"late error"), ("stopped", b"")):
        result = subprocess.run([HERE/"build/store", scene.directory, "finish", str(thread), turn, kind, "10"],
                                input=data, capture_output=True, timeout=10)
        assert result.returncode and b"running turn changed" in result.stderr, result.stderr
    assert image(scene) == before


def install(view, display, stack):
    view.window = stack.enter_context(closing(display)).window
    view.schedule.check_layout(view.window.editors())
    for update in view.outbox.attach(view.window.editors()):
        view.schedule.accept(update, view.window)
    view.schedule.paint(view.window, reset=True)
    view.save()


def reopen(view, search, stack):
    w = view.window
    with closing(search.open(w)) as page:
        name, args = click(page.window, "thread-61")
        assert name == "open-thread"
        install(view, search.apply(page, w, args, view.outbox.recovery), stack)


def bound(view, stack, case):
    scene = view.scene
    status, role, error, prompt, title, original, copied = case
    accepted = launch(view, prompt)
    if status == "stopped":
        refresh(view, stack)
        wait_for_prefix(view, "waiting")
        handle = view.schedule.replies[61].handle
        assert handle and handle.turn == accepted.turn
        assert view.window.action(71) == ("unavailable", ())
        view.type("newer 雪")
        assert view.press("stop").outcome == "stopping"
        assert not handle.append(view.window, 7, b"late") and not body(view.window)
    result = poll(view, status)
    assert result.turn == accepted.turn and controls(result) == (0, 0)
    assert Preview.accept(view.outbox, view.editor(1), accepted) is None
    assert view.editor(1).text == (prompt if status == "failed" else "newer 雪")
    if status == "failed":
        assert result.pane.retry
        # Private recovery installs the failed text. Add undoable typing
        # and keep it in the redo tail while this thread is parked.
        view.window.send(14, value="!")
        view.window.send(11, 2, value="z")
    view.window.send(0, 1)
    view.save()
    selected = view.window.selection()
    assert selected == ("\n" if status == "failed" else "雪")
    # Let another accepted turn coexist with the source and the branch.
    other = launch(view, STOP[3], 2)
    view.type("sibling draft", 2)
    refresh(view, stack)
    w = view.window
    assert other.turn != accepted.turn and w.active == 2
    assert w.action(71) == ("unavailable", ())
    assert not any(n.key == "rewind-62" for n in w.tree)
    live = rows(scene, "table", "live_turns", 1)
    assert live == ((62, other.turn, 0, 0),)
    messages = rows(scene, "messages", 61)
    assert len(messages) == original and messages[0][2] == prompt
    assert messages[-1][1:3] == (role, error), messages[-1]
    assert next(t[5] for t in rows(scene, "threads") if t[0] == 61) == status
    saved = rows(scene, "table", "reply_turns", 1)
    assert any(row[1:5] == (accepted.turn, 61, messages[0][0], messages[1][0]) for row in saved)
    tickets = rows(scene, "table", "send_tickets", 1)
    assert len(tickets) == 2 and tickets[0][-1] == accepted.turn
    search = Search(scene)
    owner = Rewind(search)
    saved_state = split_state(w.handover(), (61, 62))
    name, args = click(w, "rewind-61")
    assert (name, args) == w.action(71, 1) and name == "rewind"
    with closing(owner.open(w, args)) as page:
        assert snapshot(page)[-2:] == (accepted.turn, prompt)
        assert any(n.text == f"Original thread 61 · {status.title()}" for n in page.window.tree)
        assert error.encode() not in page.proof
        late(scene, accepted.turn)
        if status == "stopped":
            assert not replace(handle).bind(w)
        assert page.window.action(18) == ("ignore", ())
        action, target = click(page.window, "rewind-confirm")
        assert action == "confirm-rewind"
        install(view, owner.confirm(page, w, target, view.outbox.recovery), stack)
    check_order(scene, 63, 62)
    assert view.window.active == 1 and view.editor(1).text == ""
    assert rows(scene, "threads")[0][:6] == (63, 3, None, title, "Claude", "idle")
    assert len(rows(scene, "messages", 63)) == copied
    assert rows(scene, "messages", 61) == messages
    assert rows(scene, "table", "reply_turns", 1) == saved
    assert rows(scene, "table", "live_turns", 1) == live
    assert view.schedule.in_flight(62) and not view.schedule.in_flight(61)
    assert split_state(view.window.handover(), (63, 62))[62] == saved_state[62]
    late(scene, accepted.turn)
    view.type("branch draft")
    reopen(view, search, stack)
    check_order(scene, 61, 62)
    assert view.window.selection() == selected and split_state(view.window.handover(), (61, 62)) == saved_state
    if status == "failed":
        view.window.send(11, 3, value="z")
        assert view.editor(1).text == prompt+"!"
        view.window.send(11, 2, value="z")
        assert view.editor(1).text == prompt
    else:
        view.window.send(11, 2, value="z")
        assert view.editor(1).text == ""
        view.window.send(11, 3, value="z")
        assert view.editor(1).text == "newer 雪"
    assert view.editor(2).text == "sibling draft"
    assert view.press("stop", 2).turn == other.turn
    assert poll(view, "stopped", 2).turn == other.turn
    assert rows(scene, "table", "send_tickets", 1) == tickets
    assert not rows(scene, "table", "live_turns", 1)


def error_scene(root, name, status="failed", text="synthetic failure"):
    scene = sample(root, name)
    replace_table(scene, "threads", (THREADS[0][:5]+(status, None), THREADS[1]))
    replace_table(scene, "messages", MESSAGES[:3]+((50004, 101, "error", text, None),)+MESSAGES[4:])
    return scene


class Final(unittest.TestCase):
    def setUp(self):
        folder = TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.root = Path(folder.name)

    def test_bound(self):
        for case in (STOP, FAIL):
            with self.subTest(status=case[0]), screen(workspace(self.root, case[0]), preview=True) as view, ExitStack() as stack:
                bound(view, stack, case)

    def test_stopped_with_files(self):
        scene = error_scene(self.root, "stopped files", "stopped", STOP[2])
        material.install(scene.directory)
        turn = "9a"*16
        replace_table(scene, "reply_turns", (TURNS[0], (2, turn, *TURNS[1][2:]), TURNS[2]))
        messages = list(rows(scene, "table", "messages", 1))
        messages[3] = (50004, 101, "error", STOP[2], None)
        replace_table(scene, "messages", tuple(messages))
        owner = Rewind(Search(scene))
        with connect(scene) as w, closing(owner.open(w, ARGS)) as page:
            assert page.proof.endswith(b" 3 1 2 1\n}\n")
            late(scene, turn, 101)
            target = click(page.window, "rewind-confirm")[1]
            with closing(owner.confirm(page, w, target)):
                check_order(scene, 103, 102)
        late(scene, turn, 101)
        assert rows(scene, "messages", 101)[-1][1:3] == ("error", STOP[2])
        copied = rows(scene, "messages", 103)
        assert [row[:3] for row in copied] == [
            (key+6, role, text) for key, _, role, text, _ in messages[:2]]
        assert rows(scene, "table", "message_citations", 1)[-1] == material.citations(103)[0]

    def test_paused(self):
        with screen(workspace(self.root, "queue")) as view, ExitStack() as stack:
            launch(view, STOP[3])
            view.type("queued text")
            assert view.press("submit").outcome == "queued"
            view.press("pause")
            view.press("stop")
            assert controls(poll(view, "stopped")) == (9, 1)
            refresh(view, stack)
            assert not any(n.key == "rewind-61" for n in view.window.tree)
            assert view.window.action(71) == ("unavailable", ())
            refused(Rewind(Search(view.scene)).open, view.window)

    def test_abandoned(self):
        scene = workspace(self.root, "abandoned")
        start, = parse(store(scene, "begin", 61, data=b"unfinished").decode()).rows
        finish, = rows(scene, "recover", 61, start[1])
        assert finish == (61, start[1], None, "stopped")
        assert rows(scene, "table", "reply_turns", 1)[0][4] is None
        before = image(scene)
        with connect(scene) as w:
            assert w.action(71) == ("unavailable", ())
            refused(Rewind(Search(scene)).open, w)
            refused(review, scene, (1, start[2], 0, start[2]+1, 0, 61, 62))
        assert image(scene) == before

    def test_incomplete(self):
        for name, table, data in (
            ("no reply", "reply_turns", (TURNS[0], (2, "latest", 101, 50003, None, 0, 0), TURNS[2])),
            ("duplicate", "reply_turns", TURNS+((4, "ambiguous", 101, 50003, 50004, 0, 0),)),
            ("same turn", "live_turns", ((102, "latest", 0, 0),)),
            ("stopping", "live_turns", ((101, "latest", 0, 1),)),
            ("wrong role", "messages", MESSAGES),
            ("idle error", "threads", THREADS),
            ("blank", "messages", MESSAGES[:3]+((50004, 101, "error", " \t\n", None),)+MESSAGES[4:]),
            ("file size", "attachments", ((1, 50004, "local", "bad", "text/plain", 2, b"x"),)),
            ("duplicate file", "attachments", ((1, 50004, "local", "a", "text/plain", 1, b"x"),
                                                (2, 50004, "local", "b", "text/plain", 1, b"y"))),
            ("citation", "message_citations", ((50004, "quoted"),)),
            ("blank citation", "message_citations", ((50001, "  "),)),
        ):
            with self.subTest(name=name):
                scene = error_scene(self.root, name, "stopped", "Stopped")
                replace_table(scene, table, data)
                before = image(scene)
                refused(review, scene, ARGS)
                assert image(scene) == before

    def test_changes(self):
        for name in ("status", "body", "earlier", "work", "model", "editor stream", "queue"):
            with self.subTest(name=name):
                scene = error_scene(self.root, name)
                owner = Rewind(Search(scene))
                with connect(scene) as w, closing(owner.open(w)) as page:
                    w.send(14, value="draft")
                    if name == "status":
                        replace_table(scene, "threads", (THREADS[0][:5]+("stopped", None), THREADS[1]))
                    elif name in ("body", "earlier"):
                        # Simulate an unversioned error or prefix change.
                        data = list(rows(scene, "table", "messages", 1))
                        index = 3 if name == "body" else 1
                        data[index] = data[index][:3]+("different", None)
                        replace_table(scene, "messages", tuple(data))
                    elif name == "work":
                        replace_table(scene, "reply_turns", (TURNS[0], TURNS[1][:5]+(91, 1), TURNS[2]))
                    elif name == "model":
                        replace_table(scene, "thread_models", ((101, "changed"),))
                    elif name == "queue":
                        w.send(44, 1, 9, 1)
                    else:
                        w.send(26, 1, 50004, 0, "late")
                    before = image(scene)
                    target = click(page.window, "rewind-confirm")[1]
                    refused(owner.confirm, page, w, target)
                    assert not owner.search.parked and image(scene) == before and w.record()[1] == b"draft"


if __name__ == "__main__":
    unittest.main()
