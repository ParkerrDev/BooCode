"""No GTK. Drive the compiled desktop, recovery, queue, watcher and store on pipes."""
from contextlib import closing, contextmanager
from pathlib import Path
import os
import tempfile
import time
import unittest
from unittest.mock import patch

from delivery import Delivery, Outcome, Phase, editors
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


def workspace(root, name):
    scene = fixture(root, name)
    project = root / "project"
    project.mkdir(exist_ok=True)
    stat = project.stat()
    rows = [Put("projects", 1, (3, "Fixture", f'["{project}"]', None)),
            Put("folder_identities", 1, (2, 3, str(project), f"{stat.st_dev}:{stat.st_ino}"))]
    rows.extend(Put("threads", 1, (n, 3, None, "New thread", "Claude", "idle", None))
                for n in (61, 62))
    # Match the imported base. Project setup is outside the compactable log.
    tables = {op.table: scene.directory / f"{op.table}.ktb" for op in rows}
    base = {name: decode(path.read_bytes()) for name, path in tables.items()}
    for name, table in apply(base, [rows], dict.fromkeys(base, 1)).items():
        tables[name].write_bytes(encode(table))
    (scene.directory / "log.ktl").write_bytes(MAGIC)
    store(scene, "save-layout", 61, 62)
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
        return editors(self.w.editors())[slot-1]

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
def session(scene, executable=CLIENT, *, preview=False):
    with closing(Recovery(scene, private(scene), 1)) as rec, closing(Display(scene, recovery=rec)) as display:
        with closing(Delivery(scene, rec, executables={"Claude": executable}, timeout_ms=6000,
                              clock=lambda: s.now, preview=preview)) as delivery:
            s = Session(display.window, delivery, rec)
            yield s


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
if case == "pressure":
    wait("go")
    sys.stdout.buffer.write(delta("x" * 200000))
else:
    raw = delta("hidden", "thinking_delta") + delta("π🦀") + delta("\n" + case)
    cut = raw.index("🦀".encode()) + 2
    os.write(1, raw[:cut])
    time.sleep(.02)
    os.write(1, raw[cut:])
    wait(case)
    os.write(1, delta("!"))
    wait(case + "-end")
print('{"type":"result","subtype":"success","result":"saved answer"}', flush=True)
if case == "failure":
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
                assert watcher.preview.reader is None and watcher.task.args[-1] == "bound"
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


class OfflineDelivery(unittest.TestCase):
    def test_compiled_transport(self):
        for case in (countdown, send, restart, queued, interrupted, cancel, stale, refusals,
                     previews, preview_pressure, preview_binding, preview_wire):
            with self.subTest(case=case.__name__), tempfile.TemporaryDirectory(
                    dir=os.environ.get("TMPDIR", "/var/tmp")) as folder:
                case(Path(folder))


if __name__ == "__main__":
    unittest.main()
