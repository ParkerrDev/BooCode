"""Check the desktop's durable pane commands through real native tasks."""
from concurrent.futures import ThreadPoolExecutor
from contextlib import closing
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile

from host import Display, HERE, Workspace, connect, staged_change

sys.path.insert(0, os.environ["KERN_TREE"])
from forms.log import read

STORE = HERE / "build/store"
ORIGINAL = HERE.parent / "store/reference/store"


def fixture(root, name):
    return Workspace(shutil.copytree(ORIGINAL, root / name), editable=True)


def store(scene, *args, data=b""):
    result = subprocess.run([STORE, scene.directory, *map(str, args)], input=data,
                            capture_output=True, timeout=10)
    assert not result.returncode and not result.stderr, (args, result.stderr)
    return result.stdout


def image(scene):
    return {p.name: p.read_bytes() for p in scene.directory.iterdir() if p.name != "lock"}


def check_order(scene, *ids):
    assert store(scene, "layout").decode().split() == ["id", *map(str, ids)]


def point(window, key):
    node = next(n for n in window.tree if n.key == key)
    x, y, w, h = node.rect
    return int(x + w / 2), int(y + h / 2)


def click(window, key):
    return window.action(0, *point(window, key))


def change(scene, window, request):
    action, args = request
    assert action in ("change", "reload"), request
    return closing(Display(scene, window.handover(), args if action == "change" else None))


def editors(window):
    return [n.text for n in window.tree if n.role == 5]


def refuse(scene, state, args, reason):
    before = image(scene)
    try:
        with closing(Display(scene, state, args)):
            raise AssertionError("unexpected desktop commit")
    except ValueError as error:
        assert reason in str(error), str(error)
    assert image(scene) == before


def split_and_close(root):
    scene = fixture(root, "split and close")
    draft = "Cafe\u0301, 漢字\nnext"
    with connect(scene) as window:
        assert window.action(12) == ("clean", ())
        window.send(16, 0, 1600, 1000)
        x, y = point(window, "columns-top")
        window.send(21, 1, x, y)
        window.send(23, 0, x + 90, y)
        split = point(window, "columns-top")[0]
        assert split == x + 90
        assert click(window, "thread-11") == ("focus", (2,))
        window.send(29, 2)
        window.send(14, 0, 0, 0, draft)
        window.send(0, 1)
        window.send(17, 1, *point(window, "timeline-11"))
        offset = window.scroll[1]
        selection = window.anchor, window.focus
        assert selection[0] > selection[1] and offset > 0
        assert click(window, "pane-2/close") == ("draft", ())
        assert click(window, "new") == ("draft", ())
        assert click(window, "split") == window.action(1)
        with change(scene, window, click(window, "split")) as second:
            w = second.window
            check_order(scene, 2, 11, 61)
            assert w.active == 3 and editors(w) == ["", draft, ""]
            assert point(w, "columns-top")[0] == split
            assert w.tree[0].rect[2:] == (1600, 1000)
            assert click(w, "delegate") == w.action(2)
            with change(scene, w, w.action(2)) as fourth:
                check_order(scene, 2, 11, 61, 62)
                assert b'4 1 62 "OpenCode" "" ~ 61' in store(scene, "workspace")
                w = fourth.window
                assert w.active == 4 and w.action(1) == ("full", ())
                w.send(16, 0, 610, 700)
                assert editors(w) == [""] and w.action(12) == ("draft", ())
                w.send(29, *w.action(9)[1])
                assert editors(w) == [draft] and (w.anchor, w.focus) == selection
                w.send(16, 0, 1600, 1000)
                with change(scene, w, click(w, "pane-1/close")) as after:
                    w = after.window
                    assert w.active == 1 and editors(w) == [draft, "", ""]
                    assert (w.anchor, w.focus) == selection
                    assert w.scroll[0] == offset, (w.scroll, offset)
                    assert point(w, "columns-top")[0] == split
    check_order(scene, 11, 61, 62)
    log = read((scene.directory / "log.ktl").read_bytes())
    assert len(log.transactions) == 3 and not log.torn
    assert [{"threads", "panes"}, {"threads", "panes", "handoffs"}, {"panes"}] == [
        {op.table for op in changes} for changes in log.transactions]
    assert draft.encode() not in (scene.directory / "log.ktl").read_bytes()
    store(scene, "compact")
    check_order(scene, 11, 61, 62)
    with connect(scene) as window:
        assert editors(window) == ["", "", ""]


def forks(root):
    scene = fixture(root, "fork")
    with connect(scene) as w:
        action, args = click(w, "fork-1139")
        assert (action, args[:4]) == ("change", (5, 1, 1139, 2))
        refuse(scene, w.handover(), (5, 2, *args[2:]), "different pane")
        store(scene, "edit", 1139, 2, data=b"edited branch message")
        refuse(scene, w.handover(), args, "another client")
        with change(scene, w, click(w, "reload")) as fresh:
            w = fresh.window
            request = click(w, "fork-1139")
            assert request[1][3] == 3
            with change(scene, w, request) as branch:
                check_order(scene, 2, 11, 61)
                assert branch.window.active == 3
    assert b"edited branch message" in store(scene, "messages", 61)
    assert b"edited branch message" in store(scene, "messages", 2)
    log = read((scene.directory / "log.ktl").read_bytes())
    assert len(log.transactions) == 2
    assert {"panes", "threads", "conversation_branches", "messages"} <= {
        op.table for op in log.transactions[-1]}
    before = store(scene, "desktop-view")
    store(scene, "compact")
    assert store(scene, "desktop-view") == before


def conflicts(root):
    scene = fixture(root, "stale")
    with connect(scene) as w:
        w.send(14, 0, 0, 0, "local only")
        args = w.action(1)[1]
        state = w.handover()
        before = image(scene)
        with ThreadPoolExecutor(max_workers=1) as pool:
            with staged_change(scene, args) as preview:
                assert b'3 1 61 ' in preview and image(scene) == before
                future = pool.submit(subprocess.run, [STORE, scene.directory, "pane-change",
                                     *map(str, args)], input=b"\1", capture_output=True, timeout=10)
            result = future.result()
        assert result.returncode and b"Workspace changed" in result.stderr and not result.stdout
        check_order(scene, 2, 11, 61)
        refuse(scene, state, args, "Workspace changed")
        with change(scene, w, w.action(7)) as current:
            assert editors(current.window) == ["local only", "", ""]
        store(scene, "save-layout", 11)
        refuse(scene, state, None, "unsent draft")
        assert editors(w) == ["local only", ""]


def abort(root):
    scene = fixture(root, "abort")
    with connect(scene) as w:
        args = w.action(1)[1]
        before = image(scene)
        p = subprocess.run([STORE, scene.directory, "pane-change", *map(str, args)],
                           input=b"", capture_output=True, timeout=10)
        assert p.returncode and b"cancelled" in p.stderr and image(scene) == before
        state = bytearray(w.handover())
        state[20:24] = bytes(4)
        refuse(scene, bytes(state), args, "invalid saved split")
        with change(scene, w, click(w, "new")) as created:
            assert created.window.active == 1
            check_order(scene, 61, 11)
            with change(scene, created.window, click(created.window, "thread-59")) as opened:
                check_order(scene, 59, 11)
                assert opened.window.active == 1
    with connect(Workspace(scene.directory)) as snapshot:
        assert snapshot.action(1) == ("pass", ())
        assert click(snapshot, "split") == ("pass", ())


def interrupted(root):
    scene = fixture(root, "interrupted")
    path = scene.directory / "log.ktl"
    before = store(scene, "desktop-view")
    original = store(scene, "threads")
    with connect(scene) as w:
        action = w.action(2)
        with change(scene, w, action):
            committed = path.read_bytes()
            after = store(scene, "desktop-view")
        for cut in (5, 15, 16, len(committed) - 1):
            path.write_bytes(committed[:cut])
            assert store(scene, "desktop-view") == before
            assert store(scene, "threads") == original
            with change(scene, w, action):
                assert path.read_bytes() == committed
                assert store(scene, "desktop-view") == after
        path.write_bytes(committed[:-1] + bytes([committed[-1] ^ 1]))
        refuse(scene, w.handover(), action[1], "suspect final record")


if __name__ == "__main__":
    with tempfile.TemporaryDirectory(dir=os.environ.get("TMPDIR", "/var/tmp")) as folder:
        root = Path(folder)
        split_and_close(root)
        forks(root)
        conflicts(root)
        abort(root)
        interrupted(root)
    print("desktop writes: pane order, drafts, forks, stale windows and interrupted previews passed")
