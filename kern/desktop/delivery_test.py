"""No GTK. Drive the compiled desktop, recovery, queue, watcher and store on pipes."""
from contextlib import closing, contextmanager
from dataclasses import replace
from pathlib import Path
import os
import tempfile
import time
import unittest
from unittest.mock import patch

from delivery import Decision, DecisionResult, Delivery, Outcome, Phase, Review
from delivery_editor import current_editor
from delivery_review import ACTION, HEADER, Reviews
from delivery_preview import FRAME, Preview
from host import Display, HERE
from panes_test import fixture, store
from recovery import Recovery
from forms.log import MAGIC, Put, apply
from forms.storage import decode, encode
from forms.table import parse

FIRST = "summer 夏🦀\r\ncafe\u0301"
NEXT = "next אב\n"
TYPING = "newer 🦀"
CLIENT = HERE.parent / "provider/fixture.py"


def workspace(root, name, *, provider="Claude", folder="project", save=store, ids=(61, 62), profiles=None):
    scene = fixture(root, name)
    project = root / folder
    project.mkdir(exist_ok=True)
    stat = project.stat()
    rows = [Put("projects", 1, (3, "Fixture", f'["{project}"]', None)),
            Put("folder_identities", 1, (2, 3, str(project), f"{stat.st_dev}:{stat.st_ino}"))]
    rows.extend(Put("threads", 1, (n, 3, None, "New thread", profiles[n] if profiles else provider, "idle", None))
                for n in ids)
    # Match the imported base. Project setup is outside the compactable log.
    tables = {op.table: scene.directory / f"{op.table}.ktb" for op in rows}
    base = {name: decode(path.read_bytes()) for name, path in tables.items()}
    for name, table in apply(base, [rows], dict.fromkeys(base, 1)).items():
        tables[name].write_bytes(encode(table))
    (scene.directory / "log.ktl").write_bytes(MAGIC)
    save(scene, "save-layout", *ids)
    return scene


def rows(scene, name):
    return parse(store(scene, "table", name, 1).decode()).rows


def private(scene):
    return scene.directory.with_name(scene.directory.name + "-private")


class Session:
    def __init__(self, window, delivery, recovery):
        self.w, self.d, self.r = window, delivery, recovery
        self.now = 100
        self.states = {}

    def editor(self, slot=1):
        return current_editor(self.w, slot)

    def type(self, text, slot=1):
        self.w.send(29, slot)
        self.w.send(14, value=text)

    def step(self, action, expected, slot=1, apply=True, **kwargs):
        editor = self.editor(slot)
        if action == "attach":
            result = self.d.attach(editor)
        else:
            result = self.d.act(editor, self.states[slot], action, **kwargs)
        assert result.outcome == expected, (action, expected, result)
        self.states[slot] = result.pane
        if apply and result.change:
            assert result.change.apply(self.w), result
        return result

    def poll(self, goal, slot=1):
        for _ in range(600):
            result = self.d.act(self.editor(slot), self.states[slot], "poll")
            self.states[slot] = result.pane
            if result.change:
                assert result.change.apply(self.w)
            if result.outcome == goal:
                return result
            assert result.outcome in (Outcome.STARTING, Outcome.ACCEPTED), result
            time.sleep(.01)
        raise AssertionError(f"timed out waiting for {goal}")


@contextmanager
def session(scene, executable=CLIENT, *, preview=False, activity=False, provider="Claude", review_ms=None):
    with closing(Recovery(scene, private(scene), 1)) as rec, closing(Display(scene, recovery=rec)) as display:
        with closing(Delivery(scene, rec, executables={provider: executable}, timeout_ms=6000,
                              clock=lambda: s.now, preview=preview, activity=activity, review_ms=review_ms)) as delivery:
            s = Session(display.window, delivery, rec)
            yield s


def bound_targets(root):
    from delivery_editor import Editor
    from delivery_wire import target
    from panes_test import image

    for provider in ("Claude", "Codex", "Grok", "OpenCode"):
        scene = workspace(root, provider, provider=provider)
        identity = store(scene, "workspace-id").decode().strip()
        other = ("1" if identity[0] == "0" else "0") + identity[1:]
        editor = Editor(3, 61, 0, 1, 0, 0, "", 0)
        before = image(scene)
        assert "send-count" not in before and "send_tickets.ktb" not in before
        for key, changes in ((other, {}), (identity[:-1], {}), (identity+"0", {}),
                             (identity, dict(project=4)), (identity, dict(pane=2)),
                             (identity, dict(parent=1)), (identity, dict(thread=62))):
            try:
                target(scene.directory, key, replace(editor, **changes))
            except ValueError as error:
                assert "workspace or pane changed" in str(error), error
            else:
                raise AssertionError("accepted stale delivery target")
            assert image(scene) == before

        for i, slot in enumerate((1, 2)):
            if i:
                turn = parse(store(scene, "begin", 61, provider, data=b"prior").decode()).rows[0][1]
                store(scene, "finish", 61, turn, "assistant", 8, data=b"done")
                store(scene, "save-layout", 62, 61)
            current = target(scene.directory, identity, replace(editor, pane=slot))
            row, = parse(store(scene, "send-target", 61, "desktop").decode()).rows
            assert row == (identity, 3, 61, slot, provider, current.route, current.predecessor)
            assert current.provider == provider and bool(current.predecessor) == bool(i)
    print("delivery: four profiles, 28 unchanged stale snapshots, 8 targets and predecessor checks")


def countdown(root):
    scene = workspace(root, "countdown")
    with session(scene) as s:
        s.step("attach", "ready")
        s.step("attach", "ready", 2)
        s.type(FIRST)
        one = s.step("submit", "held").pane
        assert one.job.text == FIRST and one.left_ms == 3000 and not s.editor().text
        s.now += 800
        s.type(NEXT, 2)
        two = s.step("submit", "held", 2).pane
        assert two.token != one.token and two.left_ms == 3000
        assert s.step("tick", "held").pane.left_ms == 2200
        s.type(TYPING, 2)
        s.w.send(0, 1)
        other = s.editor(2)
        s.step("undo", "recovered")
        assert s.editor().text == FIRST and s.editor(2) == other and s.w.active == 2
        assert s.d.act(s.editor(), one, "now").reason == "stale"
        restored = s.step("undo", "recovered", 2)
        assert restored.pane.queue[0].text == NEXT and s.editor(2) == other
        assert s.step("withdraw", "blocked", 2).reason == "occupied"
        assert not rows(scene, "reply_turns")
    with session(scene) as s:
        assert s.editor().text == FIRST and s.editor(2) == other
        assert s.step("attach", "ready", 2).pane.queue[0].text == NEXT
    print("delivery: separate countdowns, undo, stale callbacks, overlapping drafts and selections passed")


def send(root):
    scene = workspace(root, "send")
    with session(scene) as s:
        s.step("attach", "ready")
        s.type('paired "π"\n')
        s.step("submit", "held")
        s.now += 2999
        assert s.step("tick", "held").pane.left_ms == 1
        s.now += 1
        s.step("tick", "starting")
        s.type(NEXT)
        s.step("submit", "queued")
        receipt = s.poll("accepted")
        assert receipt.turn and receipt.pane.queue[0].predecessor
        result = s.poll("completed")
        assert result.turn == receipt.turn and result.pane.phase == Phase.HELD
        assert result.pane.job.text == NEXT
        s.step("undo", "recovered")
        assert s.editor().text == NEXT
        turn, = rows(scene, "reply_turns")
        assert turn[1] == result.turn and turn[2] == 61 and turn[4]
        assert rows(scene, "send_tickets")[0][11] == 'paired "π"\n'
        target = s.d.target(s.editor())
        assert (target.workspace, target.project, target.thread, target.pane, target.provider) == (
            s.r.args[1], 3, 61, 1, "Claude")
        assert target.predecessor and target.route == rows(scene, "send_tickets")[0][7]
    print("delivery: full watched turn, accepted sibling, completion and undo passed")


def restart(root):
    scene = workspace(root, "restart")
    with session(scene) as s:
        s.step("attach", "ready")
        s.type(FIRST)
        stale = s.editor()
        s.type(TYPING, 2)
        s.w.send(0, 1)
        newer = s.editor(2)
        s.r.save(s.w.editors())
        result = s.d.act(stale, s.states[1], "submit")
        assert result.outcome == "held" and result.change.apply(s.w)
        assert s.w.active == 2 and s.editor(2) == newer
    store(scene, "save-layout", 62, 61)
    with session(scene) as s:
        assert s.editor().text == newer.text and s.editor().caret == newer.caret
        assert s.step("attach", "recovered", 2).pane.phase == Phase.IDLE
        assert s.editor(2).text == FIRST
        assert s.d.act(s.editor(2), result.pane, "now").reason == "stale"
        update = s.step("submit", "held", 2, apply=False)
        s.type(TYPING, 2)
        assert not update.change.apply(s.w)
        edited = s.editor(2)
        assert edited.text == FIRST + TYPING
        s.r.save(s.w.editors())
    with session(scene) as s:
        conflict = s.step("attach", "blocked", 2)
        assert conflict.reason == "draft-conflict" and s.editor(2) == edited
        s.step("submit", "blocked", 2)
        saved = s.step("preserve", "ready", 2).pane
        assert saved.queue[0].text == FIRST and not saved.queue[0].route
        assert s.step("resume", "blocked", 2).reason == "review"
    with session(scene) as s:
        assert s.editor(2) == edited
        assert s.step("attach", "ready", 2).pane.queue[0].text == FIRST
        assert not s.step("discard", "ready", 2).pane.queue
        assert not rows(scene, "reply_turns")
    print("delivery: isolated saves, rejected late clears, moved holds and conflict preservation passed")


def launch(s, prompt='paired "π"\n'):
    s.step("attach", "ready")
    s.type(prompt)
    s.step("submit", "held")
    s.step("now", "starting")


def queued(root):
    scene = workspace(root, "queued")
    child = root / "echo"
    child.write_text("""#!/usr/bin/python3 -I
import sys
body = sys.stdin.buffer.read()
assert body.endswith((b'initial', %r))
print('{"type":"result","subtype":"success","result":"final"}')
""" % FIRST.encode())
    child.chmod(0o700)
    with session(scene, child) as s:
        launch(s, "initial")
        s.type(NEXT)
        old = s.step("submit", "queued").pane
        s.step("begin", "ready")
        assert s.step("amend", "blocked", text="/brain").reason == "command"
        assert s.step("discard", "blocked", index=-1).reason == "index"
        for bad in ("\ud800", "a\0b", "雪" * 100000, "a" * 131073):
            blocked = s.step("amend", "blocked", text=bad)
            assert blocked.pane.queue[0].text == NEXT and not blocked.reopen
        assert s.d.act(s.editor(), old, "amend", text="obsolete").reason == "stale"
        assert s.step("amend", "ready", text=FIRST).pane.queue[0].text == FIRST
        first = s.poll("accepted")
        result = s.poll("completed")
        assert not result.pane.running and result.pane.phase == Phase.IDLE
        assert s.step("resume", "held").pane.job.text == FIRST
        s.step("now", "starting")
        second = s.poll("accepted")
        assert second.turn != first.turn
        assert s.poll("completed").turn == second.turn
        tickets = rows(scene, "send_tickets")
        assert [t[11] for t in tickets] == ["initial", FIRST]
        assert tickets[1][8] and len(rows(scene, "reply_turns")) == 2
    print("delivery: amended and resumed a paused sibling under a new predecessor")


def interrupted(root):
    scene = workspace(root, "absent")
    with session(scene) as s:
        s.step("attach", "ready")
        s.type(FIRST)
        s.step("submit", "held")
        with patch("delivery.Watch", side_effect=OSError("launch failed")):
            assert s.step("now", "recovered").reason == "launch failed"
        assert s.editor().text == FIRST and not rows(scene, "reply_turns")
        assert not rows(scene, "send_tickets")[0][10]
        s.step("tick", "blocked")
    scene = workspace(root, "lost")
    with session(scene) as s:
        launch(s)
        assert s.d._watch[61].task.wait(timeout=10) == 0
        s.type(NEXT)
        s.step("submit", "queued")
    store(scene, "compact")
    with session(scene) as s:
        s.step("attach", "uncertain")
        count = scene.directory / "send-count"
        data = count.read_bytes()
        count.unlink()
        assert s.step("reconcile", "uncertain").pane.phase == Phase.RELEASED
        count.write_bytes(data)
        result = s.step("reconcile", "interrupted")
        assert result.turn == rows(scene, "reply_turns")[0][1]
        assert result.pane.queue[0].text == NEXT and not result.pane.running
        assert not s.editor().text
        s.step("reconcile", "blocked")
        assert len(rows(scene, "send_tickets")) == 1
    scene = workspace(root, "lost-start")
    with session(scene) as s:
        launch(s)
        watcher = s.d._watch[61]
        assert watcher.task.wait(timeout=10) == 0
        s.type(NEXT)
        s.step("submit", "queued")
        with patch.object(watcher, "poll", side_effect=ValueError("lost start")), \
                patch.object(s.d._pipe, "event", wraps=s.d._pipe.event) as events:
            result = s.step("poll", "interrupted")
        assert [call.args[1] for call in events.call_args_list] == ["settle-lost"]
        assert result.turn == rows(scene, "reply_turns")[0][1]
        assert result.pane.phase == Phase.IDLE and not result.pane.running
        assert result.pane.queue[0].text == NEXT and not result.pane.retry
    scene = workspace(root, "terminal")
    with session(scene) as s:
        launch(s)
        first = s.poll("accepted")
        watcher = s.d._watch[61]
        assert watcher.task.wait(timeout=10) == 0
        with patch.object(watcher, "poll", side_effect=ValueError("truncated")):
            result = s.step("poll", "interrupted")
        assert result.turn == first.turn and not result.pane.retry and not s.editor().text
        assert not s.d._watch and s.d.detach(result.pane)
    scene = workspace(root, "disconnect")
    with session(scene) as s:
        s.step("attach", "ready")
        s.type(FIRST)
        s.step("submit", "held")
        s.d._pipe.task.kill()
        s.d._pipe.task.wait(timeout=5)
        assert s.step("now", "uncertain").reopen
        assert s.step("now", "blocked").reason == "stale"
    with session(scene) as s:
        s.step("attach", "recovered")
        assert s.editor().text == FIRST and not rows(scene, "reply_turns")
    print("delivery: launch failure, missing proof, compacted restart and lost completion passed")


def cancel(root):
    scene = workspace(root, "cancel")
    with session(scene) as s:
        launch(s, 'stopmeta "π"\n')
        accepted = s.poll("accepted")
        s.step("attach", "ready", 2)
        s.type('paired "π"\n', 2)
        s.step("submit", "held", 2)
        s.step("now", "starting", 2)
        assert set(s.d._watch) == {61, 62}
        s.type(TYPING)
        assert s.step("stop", "stopping").turn == accepted.turn
        result = s.poll("stopped")
        assert result.turn == accepted.turn and s.editor().text == TYPING
        assert not result.pane.retry and set(s.d._watch) == {62}
        other = s.poll("accepted", 2)
        assert s.poll("completed", 2).turn == other.turn != accepted.turn
        assert not s.d._watch
    scene = workspace(root, "error")
    with session(scene) as s:
        prompt = 'exit "π"\n'
        launch(s, prompt)
        s.poll("accepted")
        result = s.poll("failed")
        assert result.pane.retry and s.editor().text == prompt
        s.step("tick", "blocked")
        s.step("retry", "held")
        s.step("undo", "recovered")
        assert len(rows(scene, "reply_turns")) == 1
    print("delivery: stop kept newer typing, failed watch required explicit retry")


def stale(root):
    for reason in ("route", "intervening", "layout"):
        scene = workspace(root, reason)
        with session(scene) as s:
            s.step("attach", "ready")
            s.type(FIRST)
            s.step("submit", "held")
            if reason == "route":
                store(scene, "harness", "claude", "lean", "default")
            elif reason == "intervening":
                key = parse(store(scene, "begin", 61, "Claude", data=b"other").decode()).rows[0][1]
                store(scene, "finish", 61, key, "assistant", 8, data=b"reply")
            else:
                store(scene, "save-layout", 62, 61)
            result = s.step("now", "recovered")
            assert "pane changed" in result.reason if reason == "layout" else result.reason == reason
            assert not s.d._watch and s.editor().text == FIRST
            assert len(rows(scene, "reply_turns")) == int(reason == "intervening")
    print("delivery: changed mode, intervening turn and changed pane all prevented launch")


def refusals(root):
    scene = workspace(root, "refuse")
    other = workspace(root, "other")
    store(other, "workspace-id")
    with session(scene) as s:
        for work, config in ((scene, {}), (scene, {"Claude": "implicit"}),
                             (scene, {"Claude": root}), (scene, {"Custom": CLIENT}), (other, {"Claude": CLIENT})):
            try:
                with closing(Delivery(work, s.r, executables=config)):
                    raise AssertionError("accepted implicit or foreign configuration")
            except ValueError:
                pass
        s.step("attach", "ready")
        s.type("/brain")
        assert s.step("submit", "blocked").reason == "local" and s.editor().text == "/brain"
        s.step("attach", "ready", 2)
        s.type(FIRST, 2)
        with patch.object(s.r, "request", side_effect=OSError("no checkpoint")):
            assert s.step("submit", "blocked", 2).pane.phase == Phase.IDLE
        assert s.editor(2).text == FIRST and not rows(scene, "reply_turns")
        s.step("submit", "held", 2)
        s.type(TYPING, 2)
        with patch.object(s.r, "request", side_effect=OSError("no checkpoint")):
            cancelled = s.step("undo", "recovered", 2)
        assert cancelled.pane.phase == Phase.IDLE and cancelled.pane.queue[0].text == FIRST
        assert cancelled.reason == "no checkpoint" and s.editor(2).text == TYPING
    print("delivery: explicit opt-in, workspace identity, local commands and checkpoint refusal passed")


def preview_child(root):
    child = root / "delta"
    child.write_text(r'''#!/usr/bin/python3 -I
import json
import os
from pathlib import Path
import sys
import time


def delta(text, kind="text_delta"):
    event = dict(type="stream_event", event=dict(delta=dict(type=kind, text=text)))
    return json.dumps(event, ensure_ascii=False).encode() + b"\n"


def wait(name):
    for _ in range(400):
        if Path(name).exists():
            return
        time.sleep(.01)
    sys.exit(9)


case = sys.stdin.read()
if case == "desktop-long":
    for step in range(18):
        wait(case + str(step))
        os.write(1, delta("π" * 2000))
    wait(case + "-end")
elif case == "pressure":
    wait("go")
    sys.stdout.buffer.write(delta("x" * 200000))
else:
    raw = delta("hidden", "thinking_delta") + delta("π🦀") + delta("\n" + case)
    cut = raw.index("🦀".encode()) + 2
    os.write(1, raw[:cut])
    time.sleep(.02)
    os.write(1, raw[cut:])
    if case.startswith("activity-"):
        for key, name in (("x", "Read"), ("y", "Edit")):
            tool = dict(type="tool_use", id=key, name=name, input=dict(file_path="/private/" + key + ".rs"))
            print(json.dumps(dict(type="assistant", message=dict(content=[tool]))), flush=True)
    wait(case)
    if case.startswith("activity-"):
        for key in ("y", "y", "x"):
            result = dict(type="tool_result", tool_use_id=key, content="private output")
            print(json.dumps(dict(type="user", message=dict(content=[result]),
                                  tool_use_result=dict(exitCode=3 if key=="y" else 0))), flush=True)
    if case in ("activity-completed", "activity-failed"):
        wait(case + "-text")
    os.write(1, delta("!"))
    wait(case + "-end")
print('{"type":"result","subtype":"success","result":"saved answer"}', flush=True)
if case in ("failure", "activity-failed"):
    sys.exit(7)
''')
    child.chmod(0o700)
    return child


def live(s, accepted, expected, slot=1):
    for _ in range(300):
        update = s.step("poll", "accepted", slot)
        assert update.turn == accepted.turn and update.pane.phase == Phase.ACTIVE
        if update.preview is not None:
            assert expected.startswith(update.preview) and "π🦀" not in repr(update)
            if update.preview == expected:
                return
        time.sleep(.01)
    raise AssertionError("missing live text")


def previews(root):
    child = preview_child(root)
    project = root / "project"
    scene = workspace(root, "live")
    with session(scene, child, preview=True) as s:
        launch(s, "one")
        one = s.poll("accepted")
        s.step("attach", "ready", 2)
        s.type("two", 2)
        s.step("submit", "held", 2)
        s.step("now", "starting", 2)
        two = s.poll("accepted", 2)
        assert one.turn != two.turn and one.preview is two.preview is None
        live(s, two, "π🦀\ntwo", 2)
        live(s, one, "π🦀\none")
        assert s.step("poll", "accepted").preview is None
        s.type(TYPING)
        draft = s.editor()
        (project / "one").touch()
        live(s, one, "π🦀\none!")
        (project / "one-end").touch()
        done = s.poll("completed")
        assert done.turn == one.turn and done.preview is None and s.editor() == draft
        assert s.step("stop", "stopping", 2).preview is None
        stopped = s.poll("stopped", 2)
        assert stopped.turn == two.turn and stopped.preview is None
        assert [row[2:4] for row in rows(scene, "messages") if row[1] in (61, 62)] == [
            ("user", "one"), ("user", "two"), ("assistant", "saved answer"), ("error", "Stopped")]
    scene = workspace(root, "failed-preview")
    with session(scene, child, preview=True) as s:
        launch(s, "failure")
        accepted = s.poll("accepted")
        live(s, accepted, "π🦀\nfailure")
        (project / "failure").touch()
        (project / "failure-end").touch()
        failed = s.poll("failed")
        assert failed.turn == accepted.turn and failed.preview is None
        assert failed.pane.retry and s.editor().text == "failure"
        assert rows(scene, "messages")[-1][2:4] == ("error", "Provider exited before confirming the response")
    print("delivery: grouped and split UTF-8, active turn isolation, final replacement, stop and failure passed")


def preview_pressure(root):
    import fcntl

    child = preview_child(root)
    go = root / "project/go"
    for mode in ("absent", "slow", "off"):
        scene = workspace(root, mode)
        with session(scene, child, preview=mode != "off") as s:
            launch(s, "pressure")
            watcher = s.d._watch[61]
            accepted = s.poll("accepted")
            if mode == "off":
                assert watcher.preview.reader is None and watcher.task.args[-1] == "host"
            elif mode == "absent":
                watcher.preview.close()
            else:
                assert fcntl.fcntl(watcher.preview.reader, fcntl.F_SETPIPE_SZ, 8192) == 8192
            go.touch()
            assert watcher.task.wait(timeout=8) == 0
            if mode == "slow":
                assert watcher.preview.read(accepted.turn) == "x" * 4088
            done = s.poll("completed")
            assert done.turn == accepted.turn and done.preview is None
            assert rows(scene, "messages")[-1][2:4] == ("assistant", "saved answer")
            go.unlink()
    print("delivery: closed, saturated and disabled preview pipes preserved the receipt")


def preview_binding(root):
    child = preview_child(root)
    scene = workspace(root, "unconfirmed")
    with session(scene, child, preview=True) as s:
        launch(s, "unconfirmed")
        watcher = s.d._watch[61]
        with patch("delivery.store", return_value=b"x" * 160), patch.object(
                watcher.preview, "read", side_effect=AssertionError("preview before proof")):
            result = s.poll("uncertain")
        assert result.preview is None and not s.d._watch and watcher.preview.reader is None
        assert "disagree" in result.reason
    scene = workspace(root, "foreign")
    with session(scene, child, preview=True) as s:
        launch(s, "foreign")
        accepted = s.poll("accepted")
        channel = s.d._watch[61].preview
        channel.close()
        writer = channel.open()
        try:
            os.write(writer, b"P3P1" + b"0"*32 + FRAME.pack(0, 5) + b"other")
            assert s.step("poll", "accepted").preview is None and channel.reader is None
        finally:
            os.close(writer)
        (root / "project/foreign").touch()
        (root / "project/foreign-end").touch()
        assert s.poll("completed").turn == accepted.turn
        assert rows(scene, "messages")[-1][2:4] == ("assistant", "saved answer")
    print("delivery: disputed proof withheld preview, wrong channel turn left completion intact")


def preview_wire(root):
    key = "a" * 32
    header = b"P3P1" + key.encode()
    body = "🦀".encode()
    first = FRAME.pack(0, len(body)) + body
    second = FRAME.pack(4, 2) + b"ok"
    wire = header + first + second
    for i in range(1, len(wire)):
        with closing(Preview()) as preview:
            writer = preview.open()
            try:
                os.write(writer, wire[:i])
                assert preview.read(key) == ("🦀" if i >= len(wire)-len(second) else None)
                os.write(writer, wire[i:])
                assert preview.read(key) == "🦀ok"
            finally:
                os.close(writer)
    for bad in (b"x" + wire[1:], b"P3P1" + b"b"*32 + first, header + second, header + first*2,
                header + FRAME.pack(0, 0), header + FRAME.pack(0, 4089),
                header + FRAME.pack(0, 1) + b"\xff", header + FRAME.pack(0, 1) + b"\0", wire[:-3]):
        with closing(Preview()) as preview:
            writer = preview.open()
            os.write(writer, bad)
            os.close(writer)
            assert preview.read(key) == ("🦀" if bad == wire[:-3] else None)
            assert preview.read(key) is None and preview.reader is None
    for count, size in ((512, 1), (32, 2048)):
        with closing(Preview()) as preview:
            writer = preview.open()
            try:
                os.write(writer, header)
                for i in range(count):
                    os.write(writer, FRAME.pack(i*size, size) + b"x"*size)
                    assert len(preview.read(key)) == (i+1)*size
                os.write(writer, FRAME.pack(count*size, 1) + b"x")
                assert preview.read(key) is None and preview.reader is None
            finally:
                os.close(writer)
    print("delivery: all pipe splits, stale turn, duplicates, gaps, malformed input and limits passed")


@contextmanager
def grok(root, case, *, wait=3000, preview=True, activity=False):
    scene = workspace(root, "store-" + case, provider="Grok", folder=case)
    child = HERE.parent / "provider/review_fixture.py"
    with session(scene, child, provider="Grok", preview=preview, activity=activity, review_ms=wait) as s:
        launch(s, "review")
        initial = s.poll("accepted")
        assert initial.turn and initial.review is None
        yield s, scene


def request(s):
    for _ in range(300):
        update = s.step("poll", "accepted")
        if update.review:
            review = update.review
            assert type(review) is Review and review.thread == 61 and review.turn == update.turn
            assert review.expires_ns > time.monotonic_ns()
            assert review.ticket not in repr(update) + repr(review)
            return review
        time.sleep(.005)
    raise AssertionError("missing review")


def completed(s, scene, body):
    done = s.poll("completed")
    assert done.review is None and done.preview is None
    assert rows(scene, "messages")[-1][2:4] == ("assistant", body)
    assert rows(scene, "reply_turns")[-1][1] == done.turn


def activity_channels(root):
    key = "a" * 32
    head = b"P3P2" + key.encode()
    tool = FRAME.pack(65536, 24) + bytes(24)
    text = FRAME.pack(0, 2) + b"ok"
    wire = head + tool + text
    for i in range(1, len(wire)):
        with closing(Preview(True)) as p:
            writer = p.open()
            os.write(writer, wire[:i])
            assert p.read(key) is None
            frames = p.activity
            os.write(writer, wire[i:])
            os.close(writer)
            assert p.read(key) == "ok" and frames + p.activity == tool
            assert p.read(key) is None and not p.activity
    for bad in (b"P3P1" + wire[4:], b"P3P2" + b"b"*32 + tool,
                head + FRAME.pack(65536, 2073), head + FRAME.pack(65536, 23), head + tool + tool[:8]):
        with closing(Preview(True)) as p:
            writer = p.open()
            os.write(writer, bad)
            os.close(writer)
            assert p.read(key) is None
            assert p.read(key) is None and p.reader is None and not p.activity
    with closing(Preview(True)) as p:
        writer = p.open()
        os.write(writer, head)
        wide = FRAME.pack(65536, 2040) + bytes(2040)
        for _ in range(256):
            os.write(writer, wide)
            assert p.read(key) is None and p.activity == wide
        os.write(writer, wide + text)
        os.close(writer)
        assert p.read(key) == "ok" and not p.activity
    with grok(root, "activity", activity=True) as (s, scene):
        offer = frames = None
        for _ in range(300):
            update = s.step("poll", "accepted")
            offer = update.review
            frames = update.activity or frames
            if offer and frames:
                break
            time.sleep(.005)
        assert offer and b"Lookup" in frames and offer.ticket.encode() not in frames
        assert s.d.decide(s.states[1], offer, Decision.DENY) == DecisionResult.SENT
        completed(s, scene, "denied")
        assert rows(scene, "tool_details")[-1][2] >= 0
    scene = workspace(root, "closed-activity")
    with session(scene, preview_child(root), preview=True, activity=True) as s:
        launch(s, "activity-closed")
        accepted = s.poll("accepted")
        turn = accepted.turn
        live(s, accepted, "π🦀\nactivity-closed")
        s.d._watch[61].preview.close()
        (root / "project/activity-closed").touch()
        (root / "project/activity-closed-end").touch()
        assert s.poll("completed").turn == turn
        assert [r[2] is not None for r in rows(scene, "tool_details")] == [True, True]
    print("delivery: activity pipe splits, limits, review separation and closed-reader timings passed")


def review_actions(root):
    with grok(root, "repeat") as (s, scene):
        first = request(s)
        assert first.description == "Grok · Read 1 "
        pane = s.states[1]
        assert s.d.decide(pane, first, "Y") == DecisionResult.INVALID
        assert s.d.decide(pane, first, True) == DecisionResult.INVALID
        assert s.d.decide(replace(pane), first, Decision.ALLOW_ONCE) == DecisionResult.STALE
        for forged in (replace(first), replace(first, thread=62), replace(first, turn="f"*32),
                       replace(first, ticket="a"*32), replace(first, description="different")):
            assert s.d.decide(pane, forged, Decision.ALLOW_ONCE) == DecisionResult.STALE
        assert s.d.decide(pane, first, Decision.ALLOW_ONCE) == DecisionResult.SENT
        assert s.d.decide(pane, first, Decision.ALLOW_ONCE) == DecisionResult.STALE
        second = request(s)
        assert second.description == "Grok · Read 2 " and first.ticket != second.ticket
        assert s.d.decide(s.states[1], first, Decision.ALLOW_ONCE) == DecisionResult.STALE
        assert s.d.decide(s.states[1], second, Decision.DENY) == DecisionResult.SENT
        completed(s, scene, "denied")
        assert s.d.decide(s.states[1], second, Decision.ALLOW_ONCE) == DecisionResult.STALE
        data = (scene.directory / "log.ktl").read_bytes()
        assert all(r.ticket.encode() not in data and r.description.encode() not in data for r in (first, second))
    with grok(root, "limit", preview=False, wait=120000) as (s, scene):
        review = request(s)
        assert len(review.description.encode()) == 8192
        assert review.expires_ns <= time.monotonic_ns() + 6_000_000_000
        assert s.d.decide(s.states[1], review, Decision.ALLOW_ONCE) == DecisionResult.SENT
        completed(s, scene, "allowed")
    print("delivery: explicit Grok allow once, deny, repeated, forged, stale and maximum review passed")


def review_refusals(root):
    with grok(root, "deny", wait=None) as (s, scene):
        assert s.d._watch[61].reviews is None
        completed(s, scene, "denied")
    with grok(root, "ambiguous") as (s, scene):
        completed(s, scene, "cancelled")
    with grok(root, "expire", wait=200) as (s, scene):
        review = request(s)
        time.sleep(.25)
        assert s.d.decide(s.states[1], review, Decision.ALLOW_ONCE) == DecisionResult.EXPIRED
        completed(s, scene, "denied")
    with grok(root, "blocked", wait=300) as (s, scene):
        review = request(s)
        with patch("delivery_review.os.write", side_effect=BlockingIOError):
            assert s.d.decide(s.states[1], review, Decision.ALLOW_ONCE) == DecisionResult.BLOCKED
        assert s.d.decide(s.states[1], review, Decision.ALLOW_ONCE) == DecisionResult.STALE
        completed(s, scene, "denied")
    with grok(root, "eof") as (s, scene):
        review = request(s)
        s.d._watch[61].task.stdin.close()
        assert s.d.decide(s.states[1], review, Decision.ALLOW_ONCE) == DecisionResult.CLOSED
        completed(s, scene, "denied")
    with grok(root, "stop") as (s, scene):
        review = request(s)
        s.type(TYPING)
        assert s.step("stop", "stopping").review is None
        assert s.d.decide(s.states[1], review, Decision.ALLOW_ONCE) == DecisionResult.STALE
        assert s.poll("stopped").review is None and s.editor().text == TYPING
        assert not (root / "stop/unexpected-reply").exists()
    print("delivery: default refusal, ambiguity, expiry, blocked writer, EOF and stop during review passed")


def review_native(root):
    with grok(root, "wrong") as (s, scene):
        review = request(s)
        fd = s.d._watch[61].task.stdin.fileno()
        ticket, turn = review.ticket.encode(), review.turn.encode()
        for fields in ((62, turn, ticket), (61, b"a"*32, ticket), (61, turn, b"b"*32)):
            os.write(fd, ACTION.pack(b"Y", *fields))
        frame = ACTION.pack(b"N", 61, turn, ticket)
        for part in (frame[:2], frame[2:49], frame[49:]):
            os.write(fd, part)
        completed(s, scene, "denied")
    for case in ("malformed", "truncated"):
        with grok(root, case) as (s, scene):
            review = request(s)
            stream = s.d._watch[61].task.stdin
            frame = ACTION.pack(b"Y", 61, review.turn.encode(), review.ticket.encode())
            os.write(stream.fileno(), b"?" if case == "malformed" else frame[:-1])
            stream.close()
            assert s.poll("failed").review is None
            assert rows(scene, "messages")[-1][3] == "Invalid permission decision"
            assert not (root / case / "unexpected-reply").exists()
    print("delivery: native stale binding, fragmented denial, malformed and truncated decision passed")


def review_channels(root):
    import fcntl

    scene = workspace(root, "disputed", provider="Grok", folder="stop")
    with session(scene, HERE.parent / "provider/review_fixture.py", provider="Grok", review_ms=3000) as s:
        launch(s, "review")
        with patch("delivery.store", return_value=b"x"*160), patch.object(
                Reviews, "consume", side_effect=AssertionError("unaccepted review")):
            disputed = s.poll("uncertain")
        assert disputed.review is None and not s.d._watch and "disagree" in disputed.reason
        assert not (root / "stop/unexpected-reply").exists()
    with grok(root, "spoof") as (s, scene):
        for _ in range(300):
            update = s.step("poll", "accepted")
            assert update.review is None
            if update.preview:
                assert update.preview == "P3R1\npermission " + "a"*32 + " 6:forged\nY\n"
                break
            time.sleep(.005)
        else:
            raise AssertionError("missing synthetic preview")
        assert s.d.decide(update.pane, update.preview, Decision.ALLOW_ONCE) == DecisionResult.INVALID
        s.d._watch[61].preview.close()
        (root / "spoof/ready").touch()
        review = request(s)
        assert review.description.startswith('Grok · Edit "π"\nfile ') and "🦀" in review.description
        assert s.d.decide(s.states[1], review, Decision.DENY) == DecisionResult.SENT
        completed(s, scene, "denied")
    for case in ("no-reader", "backlog"):
        with grok(root, case) as (s, scene):
            task = s.d._watch[61].task
            if case == "no-reader":
                request(s)
                task.stdout.close()
            else:
                fcntl.fcntl(task.stdout, fcntl.F_SETPIPE_SZ, 4096)
                (root / case / "ready").touch()
            assert task.wait(timeout=5) != 0
            assert rows(scene, "messages")[-1][2:4] == ("assistant", "denied")
    print("delivery: spoofed text, lost preview, disconnected and blocked review readers failed closed")


def start_splits(turn, tail):
    from types import SimpleNamespace
    from delivery_wire import Watch

    line = b"started 61 " + turn.encode() + b" 0\n"
    for split in range(len(line)):
        watch = Watch.__new__(Watch)
        watch.thread, watch.turn = 61, None
        watch.output, watch.announcement, watch.reviews = b"", b"", Reviews()
        watch.expires = time.monotonic() + 10
        watch.task = SimpleNamespace(stdout=SimpleNamespace(fileno=lambda: 3), poll=lambda: None)
        with patch("delivery_wire.os.read", side_effect=[line[:split], line[split:] + tail, b""]):
            assert watch.poll() == "waiting"
            assert watch.poll() == "started" and watch.announcement == line
            assert watch.turn is None and watch.output == tail and watch.reviews.current is None
            with unittest.TestCase().assertRaisesRegex(ValueError, "not been verified"):
                watch.poll()


def completion_splits(ask, clear, turn):
    # A single read can end a review and complete a turn, or split either frame.
    from types import SimpleNamespace
    from delivery_wire import Watch

    result = b"P3D1" + (61).to_bytes(8, "little") + turn.encode() + b"\x01"
    payload = ask + clear + result
    for split in range(len(payload) + 1):
        reader, writer = os.pipe()
        with os.fdopen(reader, "rb") as source, os.fdopen(writer, "wb", buffering=0) as sink:
            os.set_blocking(reader, False)
            watch = Watch.__new__(Watch)
            watch.thread, watch.turn = 61, turn
            watch.output, watch.reviews = b"", Reviews()
            watch.expires = time.monotonic() + 10
            watch.task = SimpleNamespace(stdout=source, poll=lambda: None)
            sink.write(payload[:split])
            assert watch.poll() == "waiting"
            assert bool(watch.reviews.current) == (len(ask) <= split < len(ask) + len(clear))
            sink.write(payload[split:])
            watch.task.poll = lambda: 0
            assert watch.poll() == result and watch.reviews.closed and watch.reviews.current is None


def review_frames(root):
    expires = time.monotonic_ns() + 10**10
    ticket = b"a"*32
    turn = "b"*32
    text = "Grok · 🦀\nP3R1".encode()
    def frame(body, tid=61, key=ticket):
        return HEADER.pack(b"P3R1", len(body), tid, expires, turn.encode(), key) + body
    ask, clear = frame(text), frame(b"")
    start_splits(turn, ask)
    completion_splits(ask, clear, turn)
    for i in range(1, len(ask)):
        reviews = Reviews()
        pending = reviews.consume(ask[:i], 61, turn)
        assert reviews.current is None
        assert not reviews.consume(pending + ask[i:], 61, turn)
        assert reviews.current.description == text.decode()
        following = frame(text, key=b"c"*32) + frame(b"", key=b"c"*32)
        assert reviews.consume(clear + following + b"P3D1", 61, turn) == b"P3D1"
        assert reviews.current is None
    for invalid in (frame(text, 62), frame(text, key=b"g"*32), frame(b"\xff"),
                    frame(b"a"*8193), clear, ask + ask, ask + clear + ask, ask + frame(b"", key=b"d"*32)):
        with unittest.TestCase().assertRaises(ValueError):
            Reviews().consume(invalid, 61, turn)
    scene = workspace(root, "config")
    with session(scene) as s:
        for value in (True, 0, 120001, -1, 1.5, "100"):
            with unittest.TestCase().assertRaises(ValueError):
                Delivery(scene, s.r, executables={"Claude": CLIENT}, review_ms=value)
    print("delivery: review frame splits, grouping, wrong binding, invalid text, size and opt-in passed")


class OfflineDelivery(unittest.TestCase):
    def test_compiled_transport(self):
        for case in (bound_targets, countdown, send, restart, queued, interrupted, cancel, stale, refusals,
                     previews, preview_pressure, preview_binding, preview_wire, activity_channels,
                     review_actions, review_refusals, review_native, review_channels, review_frames):
            with self.subTest(case=case.__name__), tempfile.TemporaryDirectory(
                    dir=os.environ.get("TMPDIR", "/var/tmp")) as folder:
                case(Path(folder))


if __name__ == "__main__":
    unittest.main()
