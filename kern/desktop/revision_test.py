"""Compare staged message edits to direct store transactions on disposable tables."""
from concurrent.futures import ThreadPoolExecutor
from contextlib import closing
import os
from pathlib import Path
import subprocess
from tempfile import TemporaryDirectory

from catalog_test import click, paint
from host import Display, connect, staged_change
from panes_test import STORE, check_order, fixture, image, store
from revision import Revision


def select(scene, source, message):
    name, target = click(source, f"edit-{message}")
    assert name == "message"
    return Revision(scene, target)


def replace(w, body):
    w.send(11, 2, 0, 0, "a")
    w.send(14, 0, 0, 0, body)


def refuse(scene, reason, operation):
    before = image(scene)
    try:
        with closing(operation()):
            raise AssertionError("unexpected message write")
    except ValueError as error:
        assert reason in str(error), str(error)
    assert image(scene) == before


def replay(root):
    scene, direct = fixture(root, "replay"), fixture(root, "direct")
    for message, version, role in ((1139, 2, "prompt"), (1126, 0, "reply"), (993, 0, "error")):
        text = 'a "quote" and \\\n}\ntable revision {\n' + role + " 起 e\u0301"
        for step, (kind, verb) in enumerate(((7, "edit"), (8, "undo"), (9, "redo"))):
            with connect(scene) as source:
                source.send(16, 0, 1600, 1500)
                source.send(14, 0, 0, 0, "private 雪")
                source.send(0, 1)
                state = source.handover()
                name, (record,) = click(source, f"copy-{message}")
                assert name == "copy-message"
                assert source.selection() == "雪"
                rev = select(scene, source, message)
                assert rev.target == (1, message, version + step, 1, 2, 11)
                with closing(rev.page()) as page:
                    w = page.window
                    assert source.record(record)[1] == w.record()[1]
                    w.send(16, 0, 480, 360)
                    assert any(n.text == "Edit " + role for n in w.tree)
                    assert w.action(12) == ("clean", ())
                    assert click(w, "revision-back") == w.action(15) == ("back", ())
                    if kind == 7:
                        original = w.record()[1]
                        replace(w, text)
                        assert click(w, "revision-save") == w.action(13) == ("apply", (7,))
                        assert w.action(12) == ("draft", ())
                        w.send(11, 2, 0, 0, "z")
                        assert w.record()[1] == original
                        w.send(11, 3, 0, 0, "z")
                        assert w.record()[1] == text.encode()
                    else:
                        assert click(w, "revision-" + verb) == ("apply", (kind,))
                        if kind == 8:
                            assert w.record()[1] == text.encode()
                            assert click(w, "revision-older") == ("inspect", (1,))
                            replace(w, "keep this text")
                            w.send(0, 1)
                            snapshot = w.record(), w.anchor, w.focus
                            with closing(rev.page(1)) as history:
                                h = history.window
                                assert h.record()[1] == original
                                replace(h, "not allowed")
                                h.send(6)
                                assert h.record()[1] == original and h.action(13) == ("ignore", ())
                                if message == 1139:
                                    assert click(h, "revision-older") == ("inspect", (2,))
                                    with closing(rev.page(2)) as older:
                                        assert older.window.record()[1] == b"before"
                                        assert click(older.window, "revision-newer") == ("inspect", (1,))
                                assert click(h, "revision-back") == ("back", ())
                            assert (w.record(), w.anchor, w.focus) == snapshot
                        else:
                            assert w.record()[1] == original
                    paint(scene, w)
                    request, body = rev.change(w, kind)
                    with closing(Display(scene, state, request, body=body)) as changed:
                        assert changed.window.editors() == source.editors()
                        changed.window.send(11, 2, 0, 0, "z")
                        assert changed.window.record()[1] == b""
                    assert source.handover() == state
                store(direct, verb, message, version + step, data=body or b"")
                assert image(scene) == image(direct)
                refuse(scene, "another client", rev.page)
                refuse(scene, "another client", lambda: Display(scene, state, request, body=body))
        store(scene, "compact")
        store(direct, "compact")
        assert image(scene) == image(direct)
        with closing(Revision(scene, (1, message, version + 3, 1, 2, 11)).page()) as reopened:
            assert reopened.window.record()[1] == text.encode()
    assert b"private" not in store(scene, "table", "prompts", 1)


def abort(root):
    scene = fixture(root, "abort")
    with connect(scene) as source:
        state = source.handover()
        rv = select(scene, source, 1126)
        with closing(rv.page()) as page:
            w = page.window
            a = (7, *rv.target)
            refuse(scene, "unchanged", lambda: Display(scene, state, a, body=w.record()[1]))
            for args, body, reason in ((a, b"", "Enter a reply"), (a, b"\0", "Enter a reply"),
                                       (a, b"\xff", "Enter a reply"), (a, None, "missing"),
                                       ((7, 2, 1126, 0, 1, 2, 11), b"rename", "different pane"),
                                       ((7, 2, 1181, 0, 1, 2, 11), b"rename", "Stop the agent"),
                                       ((7, 1, 1139, 2, 1, 2, 11), b"x"*131073, "131072")):
                refuse(scene, reason, lambda: Display(scene, state, args, body=body))
            refuse(scene, "unavailable", lambda: rv.page(1))
            replace(w, "interrupted")
            before = image(scene)
            try:
                with staged_change(scene, a, w.record()[1]) as preview:
                    assert b'"interrupted"' in preview
                    raise LookupError
            except LookupError:
                pass
            assert image(scene) == before
            for body in (b"", b"\2\0", b"\2\0\0\0a", b"\1\0\0\0a", b"\1\0\0\0a\0"):
                result = subprocess.run([STORE, scene.directory, "pane-change", *map(str, a)],
                                        input=body, capture_output=True, timeout=10)
                assert result.returncode and image(scene) == before
            store(scene, "save-layout", 11, 2)
            refuse(scene, "Workspace changed", lambda: Display(scene, state, a, body=w.record()[1]))
            assert w.record()[1] == b"interrupted"


def branch(root):
    scene = fixture(root, "branch")
    with connect(scene) as source:
        rv = select(scene, source, 1126)
        with closing(rv.page()) as page:
            w = page.window
            replace(w, "only in the branch")
            assert click(w, "revision-fork") == ("apply", (10,))
            args, body = rv.change(w, 10)
            with closing(Display(scene, source.handover(), args, body=body)) as after:
                assert after.window.active == 3
                check_order(scene, 2, 11, 61)
                assert body in store(scene, "messages", 61)
                assert body not in store(scene, "messages", 2)
                assert b"alpha beta gamma #2.31" in store(scene, "messages", 2)
                assert b"#2.32" not in store(scene, "messages", 61)


def race(root):
    scene = fixture(root, "race")
    with connect(scene) as source:
        state = source.handover()
        request = (7, *select(scene, source, 1126).target)

        def attempt(body):
            try:
                with closing(Display(scene, state, request, body=body)):
                    return body
            except ValueError as error:
                assert "another client" in str(error)
                return None

        with ThreadPoolExecutor(max_workers=2) as pool:
            winners = list(filter(None, pool.map(attempt, (b"first writer", b"second writer"))))
        assert len(winners) == 1
        with closing(Revision(scene, (1, 1126, 1, 1, 2, 11)).page()) as page:
            assert page.window.record()[1] == winners[0]
        with closing(Display(scene, state, (8, 1, 1126, 1, 1, 2, 11))):
            pass
        with closing(Display(scene, state, (7, 1, 1126, 2, 1, 2, 11), body=b"another path")):
            pass
        refuse(scene, "No further revisions", lambda: Display(scene, state, (9, 1, 1126, 3, 1, 2, 11)))


with TemporaryDirectory(dir=os.environ.get("TMPDIR", "/var/tmp")) as folder:
    for test in replay, abort, branch, race:
        test(Path(folder))
print("desktop revisions: prompt, reply, error, history, undo, redo, fork, race and abort passed")
