"""Offline text delivery through the Metal window and the real controller."""
from pathlib import Path
import select
import shutil
import socket
import subprocess
import sys
import tempfile
import time

from delivery_test import workspace
from pixel_test import image
from private_window_test import window, session
from wayland_test import expect, message
from workspace_window_test import projects


def fixture(program, root, label="db", ids=(61, 62), profiles=None):
    scene = workspace(root, label, ids=ids, profiles=profiles, save=lambda s, *a: projects(program, s.directory, *map(str, a)))
    return scene.directory, ["--workspace", scene.directory, "--recovery", root/"drafts",
                             "--delivery", f"Claude={program.with_name('local-echo')}"]


def messages(program, db):
    return projects(program, db, "messages", "61").splitlines()[1:]


def next_frame(w):
    return image(w.peer, 1120, 740, None, slots=w.slots)


def send_key(w, code, mods=0):
    # A delivery update can commit a second buffer before the previous
    # release reaches the client. Accept only a negotiated buffer ID.
    w.peer.sendall(message(11, 4, 2, mods, 0, 0, 0) + message(11, 3, 4, 5, code, 1)
                   + message(11, 3, 6, 7, code, 0))
    return next_frame(w)


def completed(w, *, refused=False):
    children = Path(f"/proc/{w.child.pid}/task/{w.child.pid}/children")
    # Reaping precedes the last redraw. Wait for the banner to settle too.
    expected = bytes.fromhex("011288ff") if refused else w.initial[:4]
    end = time.monotonic()+25
    while time.monotonic() < end:
        if next_frame(w)[:4] == expected and len(children.read_text().split()) == 1:
            # The compositor may already have received a last commit.
            # Its buffer release must come after the outstanding pong.
            w.peer.sendall(message(6, 0, 123))
            pong = message(6, 3, 123)
            if w.peer.recv(1, socket.MSG_PEEK) == b"\x05":
                frame = image(w.peer, 1120, 740, None, before_release=pong, slots=w.slots)
                assert frame[:4] == expected
            else:
                expect(w.peer, pong)
            return
    raise AssertionError("send child did not finish")


def submit(program, root):
    db, args = fixture(program, root)
    with window(program, root, None, args=args) as w:
        w.key(39, group=1)
        w.key(28, 1)
        w.key(30)
        start = time.monotonic()
        send_key(w, 28)
        next_frame(w)
        assert not messages(program, db)
        w.ping()
        next_frame(w)
        assert time.monotonic()-start >= 2.9
        next_frame(w)
        send_key(w, 48)
        completed(w)
        rows = messages(program, db)
        assert len(rows) == 2 and '"user" "ö\\na"'.encode() in rows[0], rows
        assert '"assistant" "Local echo: ö\\na"'.encode() in rows[1], rows
        w.close()
    identity = (db/"sync-id").read_bytes().hex()
    saved = session(program, args[3], b"list\n", identity)
    assert saved.endswith(b"3 61 0 1 1 1 1\nb"), saved
    with window(program, root, None, args=args) as w:
        w.close()
    assert messages(program, db) == rows
    print("PASS UTF-8 Enter, grace interval, receipt, local reply, newer typing and restart without replay")


def cancel(program, root):
    db, args = fixture(program, root)
    with window(program, root, None, args=args) as w:
        w.key(30)
        send_key(w, 28)
        next_frame(w)
        send_key(w, 1)
        completed(w)
        assert not messages(program, db)
        send_key(w, 28)
        next_frame(w)
        send_key(w, 48)
        completed(w)
        rows = messages(program, db)
        assert len(rows)==2 and b'"user" "a"' in rows[0], rows
        send_key(w, 28)
        next_frame(w)
        w.peer.sendall(message(10, 1))
        out, err = w.child.communicate(timeout=15)
        assert not out and not err and w.child.returncode == 0, (out, err)
    assert messages(program, db)==rows
    identity = (db/"sync-id").read_bytes().hex()
    assert session(program, args[3], b"list\n", identity).endswith(b"\nb")
    print("PASS Escape and close cancel, typing during a hold creates an independent draft")


def stale(program, root):
    db, args = fixture(program, root)
    with window(program, root, None, args=args) as w:
        w.key(30)
        send_key(w, 28)
        next_frame(w)
        projects(program, db, "save-layout", "62", "61")
        completed(w, refused=True)
        assert not messages(program, db)
        w.close()
    print("PASS pane order changed during hold blocks release")


def pointer(program, root):
    db, args = fixture(program, root)
    with window(program, root, None, args=args) as w:
        w.key(30)
        w.peer.sendall(message(3, 0, 3))
        expect(w.peer, message(3, 0, 7))
        w.peer.sendall(message(7, 0, 9, 8, 653*256, 695*256)
                       + message(7, 3, 10, 11, 272, 1) + message(7, 3, 12, 13, 272, 0))
        next_frame(w)
        completed(w)
        assert len(messages(program, db)) == 2
        w.close()
    print("PASS pointer send through the native prompt button")


def missing(program, root):
    db, args = fixture(program, root)
    with window(program, root, None, args=[*args[:-1], f"Claude={root}/missing"]) as w:
        w.key(30)
        send_key(w, 28)
        completed(w, refused=True)
        rows = messages(program, db)
        assert len(rows) == 2 and b'"user" "a"' in rows[0] and b'"error"' in rows[1], rows
        w.close()
    with window(program, root, None, args=args) as w:
        w.close()
    assert messages(program, db) == rows
    print("PASS missing executable records an error and reopening never resends the failed turn")


# The test peer waits for explicit permission at each step so the test can
# inspect the pane and the committed history before the final record exists.
PEER = '''#!/usr/bin/python3
import json, sys, time
from pathlib import Path

def gate(name):
    for _ in range(2000):
        if Path(__file__).with_name(name+suffix).exists():
            return
        time.sleep(.01)
    raise RuntimeError(name)

def emit(**row):
    print(json.dumps(row), flush=True)

letter = sys.stdin.read()
suffix = ""
reply = "committed answer"
if Path(__file__).name == "parallel":
    assert letter in ("a", "b", "c", "d")
    suffix = "-" + letter
    reply = "answer " + letter
    Path(__file__).with_name("running"+suffix).touch()
else:
    assert letter == "a"
gate("text")
emit(type="stream_event", event=dict(delta=dict(type="text_delta", text="provisional π" + " " * 4074)))
gate("activity")
emit(type="assistant", message=dict(content=[
    dict(type="tool_use", id="job", name="Read", input=dict(file_path="/hidden/sample.rs"))]))
gate("reply")
emit(type="result", subtype="success", result=reply)
'''


def conversation(frame, left, right):
    return b"".join(frame[(1120*y+left)*4:(1120*y+right)*4] for y in range(109, 550))


def staged(program, root, stop, click=False):
    db, args = fixture(program, root)
    peer = root/"peer"
    peer.write_text(PEER)
    peer.chmod(0o700)
    with window(program, root, None, args=[*args[:-1], f"Claude={peer}"]) as w:
        w.key(30)
        send_key(w, 28)
        next_frame(w)
        next_frame(w)
        accepted = next_frame(w)
        saved = messages(program, db)
        assert len(saved) == 1 and b'"user" "a"' in saved[0], saved
        (root/"text").touch()
        text = next_frame(w)
        assert conversation(text, 280, 680) != conversation(accepted, 280, 680)
        assert conversation(text, 710, 1095) == conversation(accepted, 710, 1095)
        (root/"activity").touch()
        activity = next_frame(w)
        assert conversation(activity, 280, 680) != conversation(text, 280, 680)
        assert messages(program, db) == saved
        send_key(w, 48)
        if click:
            w.peer.sendall(message(3, 0, 3))
            expect(w.peer, message(3, 0, 7))
            w.peer.sendall(message(7, 0, 9, 8, 642*256, 620*256)
                           + message(7, 3, 10, 11, 272, 1) + message(7, 3, 12, 13, 272, 0))
            next_frame(w)
        elif stop:
            send_key(w, 1)
        else:
            (root/"reply").touch()
        completed(w, refused=stop)
        rows = messages(program, db)
        assert b"provisional" not in b"".join(rows)
        assert (b"committed answer" in b"".join(rows)) == (not stop), rows
        w.close()
    identity = (db/"sync-id").read_bytes().hex()
    draft = session(program, args[3], b"list\n", identity)
    assert draft.endswith(b"\nb") and b"provisional" not in draft, draft
    with window(program, root, None, args=args) as w:
        w.close()
    assert messages(program, db) == rows


def streamed(program, root):
    staged(program, root, False)
    print("PASS provisional text and tool activity update only the accepted pane before final replacement")


def stopped(program, root):
    staged(program, root, True)
    print("PASS Escape during live activity retires the preview and preserves newer typing across restart")


def stop_button(program, root):
    staged(program, root, True, click=True)
    print("PASS pointer Stop cancels the correct pane during live tool activity")


def decoder_loss(program, root):
    # Leave the tested files intact. Run the same application with just
    # the optional decoder absent from its private executable directory.
    app = root/"without-decoder"
    app.mkdir()
    for binary in program.parent.iterdir():
        if binary.is_file() and binary.name not in ("preview-wire", "preview-wire.arm"):
            shutil.copy2(binary, app/binary.name)
    local = app/program.name
    db, args = fixture(local, root)
    with window(local, root, None, args=args) as w:
        w.key(30)
        send_key(w, 28)
        completed(w)
        rows = messages(local, db)
        assert len(rows) == 2 and b'"assistant" "Local echo: a"' in rows[1], rows
        w.close()
    print("PASS missing preview decoder still delivers the authoritative reply exactly once")


def repeat(program, root):
    db, args = fixture(program, root)
    with window(program, root, None, args=args) as w:
        for thread, key, char, expected in [("61", 30, "a", 2), ("61", 48, "b", 4), ("62", 46, "c", 2)]:
            if thread == "62":
                w.key(3, 4)
            w.key(key)
            send_key(w, 28)
            completed(w)
            rows = projects(program, db, "messages", thread).splitlines()[1:]
            assert len(rows) == expected and f'"user" "{char}"'.encode() in rows[-2], rows
            assert b'"assistant" "Local echo: ' in rows[-1], rows
        w.close()
    assert len(messages(program, db)) == 4
    print("PASS sequential sends rebind on the same pane and the other pane")


def overlapping_windows(program, root):
    db, args = fixture(program, root)
    peer = root/"peer"
    peer.write_text(PEER)
    peer.chmod(0o700)
    opts = [*args[:-1], f"Claude={peer}"]
    with window(program, root, None, args=opts) as left, window(program, root, None, args=opts, slot=2) as right:
        right.key(3, 4)
        for w in (left, right):
            w.key(30)
            send_key(w, 28)
            next_frame(w)
        for w in (left, right):
            next_frame(w)
            next_frame(w)
        for thread in ("61", "62"):
            assert len(projects(program, db, "messages", thread).splitlines()) == 2
        for step in ("text", "activity"):
            (root/step).touch()
            for w in (left, right):
                next_frame(w)
        send_key(left, 1)
        completed(left, refused=True)
        assert len(projects(program, db, "messages", "62").splitlines()) == 2
        (root/"reply").touch()
        completed(right)
        assert b"committed answer" not in projects(program, db, "messages", "61")
        assert b"committed answer" in projects(program, db, "messages", "62")
        left.close()
        right.close()
    print("PASS two overlapping windows in separate slots, independent streams and isolated cancellation")


def drain(w, ready):
    end = time.monotonic() + 35
    while time.monotonic() < end:
        if select.select([w.peer], [], [], .15)[0]:
            next_frame(w)
        elif ready():
            w.peer.sendall(message(6, 0, 123))
            pong = message(6, 3, 123)
            if w.peer.recv(1, socket.MSG_PEEK) == b"\x05":
                image(w.peer, 1120, 740, None, before_release=pong, slots=w.slots)
                continue
            expect(w.peer, pong)
            return
    raise AssertionError("missing pane transition")


def simultaneous(program, root):
    db, args = fixture(program, root, ids=(61, 62, 63, 64))
    peer = root/"parallel"
    peer.write_text(PEER)
    peer.chmod(0o700)
    with window(program, root, None, args=[*args[:-1], f"Claude={peer}"]) as w:
        for row in (2, 0, 3, 1):
            send_key(w, row+2, 4)
            send_key(w, (30, 48, 46, 32)[row])
            send_key(w, 28)
            next_frame(w)
        drain(w, lambda: len(list(root.glob("running-*"))) == 4)
        for row, letter in enumerate("abcd"):
            rows = projects(program, db, "messages", str(61+row)).splitlines()[1:]
            assert len(rows) == 1 and f'"user" "{letter}"'.encode() in rows[0], rows
        for stage in ("text", "activity"):
            for letter in "cadb":
                (root/f"{stage}-{letter}").touch()
                next_frame(w)
        send_key(w, 48)
        send_key(w, 1)
        next_frame(w)
        for letter in "dca":
            (root/f"reply-{letter}").touch()
            next_frame(w)
        children = Path(f"/proc/{w.child.pid}/task/{w.child.pid}/children")
        drain(w, lambda: len(children.read_text().split()) == 1)
        w.close()
    for row, letter in enumerate("abcd"):
        rows = projects(program, db, "messages", str(61+row)).splitlines()[1:]
        assert b"provisional" not in b"".join(rows)
        if letter == "b":
            assert b"answer" not in b"".join(rows), rows
        else:
            assert len(rows) == 2 and f'"assistant" "answer {letter}"'.encode() in rows[1], rows
    identity = (db/"sync-id").read_bytes().hex()
    saved = session(program, args[3], b"list\n", identity)
    assert b"3 62 " in saved and b"\nb" in saved, saved
    print("PASS four simultaneous panes, out-of-order sends, independent streams, cancellation and recovery")


def close_active(program, root):
    db, args = fixture(program, root)
    peer = root/"parallel"
    peer.write_text(PEER)
    peer.chmod(0o700)
    with window(program, root, None, args=[*args[:-1], f"Claude={peer}"]) as w:
        for row, key in enumerate((30, 48)):
            send_key(w, row+2, 4)
            send_key(w, key)
            send_key(w, 28)
            next_frame(w)
        drain(w, lambda: len(list(root.glob("running-*"))) == 2)
        w.close()
    before = [projects(program, db, "messages", t) for t in ("61", "62")]
    assert all(b'"user"' in rows and b'"assistant"' not in rows for rows in before)
    with window(program, root, None, args=args) as w:
        w.close()
    assert before == [projects(program, db, "messages", t) for t in ("61", "62")]
    print("PASS closing a window stops both active providers and reopening never replays either send")


# Each executable accepts exactly one local request. Hold all four open
# before allowing any final reply so serialized launches cannot pass.
MIXED = '''#!/usr/bin/python3 -I
from pathlib import Path
import json, sys, time

path = Path(__file__)
name = path.name
answer = "answer " + name

def emit(**row):
    if name == "Grok":
        row["jsonrpc"] = "2.0"
    print(json.dumps(row), flush=True)

def call(method):
    row = json.loads(input())
    assert row["method"] == method
    return row.get("params")

def gate():
    path.with_suffix(".started").touch()
    for _ in range(4500):
        if path.with_suffix(".finish").exists():
            return
        time.sleep(.01)
    raise RuntimeError(name)

if name == "Codex":
    assert sys.argv[1:] == ["app-server"]
    call("initialize")
    emit(id=1, result={})
    call("initialized")
    call("thread/start")
    emit(id=2, result=dict(thread=dict(id="test"), model="fake"))
    assert call("turn/start")["input"][0]["text"] == "b"
    emit(id=3, result=dict(turn=dict(id="turn")))
    emit(method="item/agentMessage/delta", params=dict(threadId="test", turnId="turn", delta="preview"))
    gate()
    emit(method="item/completed", params=dict(threadId="test", turnId="turn",
         item=dict(type="agentMessage", text=answer)))
    emit(method="turn/completed", params=dict(threadId="test", turn=dict(id="turn", status="completed")))
elif name == "Grok":
    assert sys.argv[1:] == ["agent", "--no-leader", "stdio"]
    call("initialize")
    emit(id=1, result=dict(protocolVersion=1))
    call("session/new")
    emit(id=2, result=dict(sessionId="test"))
    assert call("session/prompt")["prompt"][0]["text"] == "c"
    emit(method="session/update", params=dict(sessionId="test", update=dict(
         sessionUpdate="agent_message_chunk", content=dict(type="text", text=answer))))
    gate()
    emit(id=3, result=dict(stopReason="end_turn"))
elif name == "OpenCode":
    assert sys.argv[1:] == ["run", "--format", "json"] and sys.stdin.read() == "d"
    emit(type="text", part=dict(text=answer))
    gate()
    emit(type="step_finish", part=dict(reason="stop"))
else:
    assert name == "Claude" and sys.stdin.read() == "a"
    emit(type="stream_event", event=dict(delta=dict(type="text_delta", text="preview")))
    gate()
    emit(type="result", subtype="success", result=answer)
'''


def mixed_profiles(program, root):
    profiles = dict(enumerate(("Claude", "Codex", "Grok", "OpenCode"), 61))
    db, args = fixture(program, root, ids=tuple(profiles), profiles=profiles)
    opts = args[:-2]
    for name in profiles.values():
        peer = root/name
        peer.write_text(MIXED)
        peer.chmod(0o700)
        opts.extend(["--delivery", f"{name}={peer}"])
    with window(program, root, None, args=opts) as w:
        for row in (3, 1, 0, 2):
            send_key(w, row+2, 4)
            send_key(w, (30, 48, 46, 32)[row])
            send_key(w, 28)
            next_frame(w)
        drain(w, lambda: len(list(root.glob("*.started"))) == 4)
        for name in ("Grok", "Claude", "OpenCode", "Codex"):
            (root/(name+".finish")).touch()
            next_frame(w)
        children = Path(f"/proc/{w.child.pid}/task/{w.child.pid}/children")
        drain(w, lambda: len(children.read_text().split()) == 1)
        w.close()
    for thread, name in profiles.items():
        rows = projects(program, db, "messages", str(thread)).splitlines()[1:]
        assert len(rows) == 2 and f'"assistant" "answer {name}"'.encode() in rows[1], rows
    print("PASS four simultaneous local Claude, Codex, Grok and OpenCode protocols with isolated replies")


def reordered(program, root):
    db, args = fixture(program, root)
    peer = root/"parallel"
    peer.write_text(PEER)
    peer.chmod(0o700)
    with window(program, root, None, args=[*args[:-1], f"Claude={peer}"]) as w:
        for row, key in enumerate((30, 48)):
            send_key(w, row+2, 4)
            send_key(w, key)
            send_key(w, 28)
            next_frame(w)
        drain(w, lambda: len(list(root.glob("running-*"))) == 2)
        for letter in "ab":
            for stage in ("text", "activity"):
                (root/f"{stage}-{letter}").touch()
                next_frame(w)
        send_key(w, 46)
        projects(program, db, "save-layout", "62", "61")
        (root/"reply-a").touch()
        warning = next_frame(w)
        assert warning[:4] == bytes.fromhex("011288ff")
        assert b"answer a" in projects(program, db, "messages", "61")
        assert b"answer" not in projects(program, db, "messages", "62")
        send_key(w, 32)
        (root/"reply-b").touch()
        children = Path(f"/proc/{w.child.pid}/task/{w.child.pid}/children")
        drain(w, lambda: len(children.read_text().split()) == 1)
        assert b"answer b" in projects(program, db, "messages", "62")
        w.close()
    identity = (db/"sync-id").read_bytes().hex()
    saved = session(program, args[3], b"list\n", identity)
    assert b"3 62 " in saved and b"\ncd" in saved, saved
    print("PASS external pane reorder keeps both replies and newer draft with their original threads")


def expand_calls(program, root):
    db, args = fixture(program, root)
    peer = root/"peer"
    peer.write_text(PEER.replace(' + " " * 4074', ''))
    peer.chmod(0o700)

    def click(w, x, y):
        w.peer.sendall(message(7, 0, 9, 8, x*256, y*256)
                       + message(7, 3, 10, 11, 272, 1) + message(7, 3, 12, 13, 272, 0))
        return next_frame(w)

    with window(program, root, None, args=[*args[:-1], f"Claude={peer}"]) as w:
        w.key(30)
        send_key(w, 28)
        for _ in range(3):
            next_frame(w)
        for step in ("text", "activity"):
            (root/step).touch()
            live = next_frame(w)
        w.peer.sendall(message(3, 0, 3))
        expect(w.peer, message(3, 0, 7))
        opened = click(w, 474, 224)
        assert conversation(live, 280, 680) != conversation(opened, 280, 680)
        (root/"reply").touch()
        final = next_frame(w)
        assert b"committed answer" in messages(program, db)[1]
        collapsed = click(w, 340, 255)
        assert conversation(collapsed, 280, 680) != conversation(final, 280, 680)
        assert click(w, 340, 255) == final
        assert w.key(19, 4) == final
        projects(program, db, "save-layout", "62", "61")
        moved = w.key(19, 4)
        assert conversation(moved, 702, 1102) != conversation(final, 702, 1102)
        projects(program, db, "save-layout", "61", "62")
        assert w.key(19, 4) == final
        w.close()
    with window(program, root, None, args=args) as w:
        assert w.initial == collapsed
        w.peer.sendall(message(3, 0, 3))
        expect(w.peer, message(3, 0, 7))
        assert click(w, 340, 255) == final
        w.close()
    print("PASS expanded live tool details follow their saved turn through completion, reload and pane moves")


def invalid(program, root):
    db, args = fixture(program, root)
    for extra in (["--delivery", "Claude=relative"], ["--delivery", "unknown=/tmp/none"], args[-2:]*2):
        p = subprocess.run([program, *args[:-2], *extra], env={}, timeout=10, capture_output=True)
        assert p.returncode == 2 and not p.stdout and b"--delivery" in p.stderr, p
    assert not (db/"sync-id").exists()
    with window(program, root, None, args=[*args[:-1], f"Codex={program.with_name('local-echo')}"]) as w:
        w.key(30)
        send_key(w, 28)
        assert not messages(program, db)
        w.close()
    print("PASS duplicate, relative and unknown provider settings refused, unmatched provider stays offline")


if __name__ == "__main__":
    program = Path(sys.argv[1]).absolute()
    for check in (invalid, submit, cancel, stale, pointer, missing, streamed, stopped,
                  stop_button, decoder_loss, repeat, overlapping_windows, simultaneous, close_active, mixed_profiles,
                  reordered, expand_calls):
        with tempfile.TemporaryDirectory(dir="/tmp") as folder:
            check(program, Path(folder))
