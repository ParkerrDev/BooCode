"""Exercise project drafts through both renderers without a live provider."""
from contextlib import closing
import os
from pathlib import Path
import shutil
import subprocess
import tempfile
from unittest.mock import patch

import cairo

from catalog import Catalog
from host import HERE, Workspace, connect
from paint import Painter


def click(w, key):
    node = next(v for v in w.tree if v.key == key)
    x, y, width, height = node.rect
    assert width > 0 and height > 0
    assert x >= 0 and y >= 0 and x + width <= w.tree[0].rect[2] and y + height <= w.tree[0].rect[3]
    return w.action(0, int(x + width / 2), int(y + height / 2))


def paint(scene, w):
    width, height = w.tree[0].rect[2:]
    surface = cairo.ImageSurface(cairo.FORMAT_ARGB32, int(width), int(height))
    Painter(scene).draw(cairo.Context(surface), w)
    assert len(set(surface.get_data().cast("I")[::31])) > 4


def reopen(scene, catalog, body):
    with connect(scene) as source, closing(catalog.page()) as page:
        w = page.window
        assert click(w, "draft-0") == ("insert", (1,))
        assert click(w, "close") == w.action(15) == ("back", ())
        assert w.record(1)[1] == body
        source.send(14, 0, 0, 0, "abc")
        source.send(0, 1)
        assert source.action(16, len(body)) == ("fits", ())
        source.send(14, 0, 0, 0, body.decode())
        assert source.record()[1] == b"ab" + body
        source.send(11, 2, 0, 0, "z")
        assert source.record()[1] == b"abc" and (source.anchor, source.focus) == (3, 2)
        source.send(11, 3, 0, 0, "z")
        assert source.record()[1] == b"ab" + body
        assert source.action(16, 131072) == ("limit", ())


def revision(scene):
    text = 'Project "alpha"\\\n}\ntable undo {\n漢字 and e\u0301'
    with connect(scene) as source:
        assert click(source, "pane-1/save-draft") == ("empty", ())
        assert click(source, "pane-2/prompts") == ("catalog", (2, 1, 0))
        assert source.record(18) == ("", b"alpha")
        catalog = Catalog(scene, 1, 'alpha "quoted" \\ workspace')
        source.send(14, 0, 0, 0, text)
        assert source.action(13) == click(source, "pane-1/save-draft") == ("catalog", (1, 1, 1))
        before = source.editors()
        catalog.request("save", None, source.record()[1])
        with closing(catalog.page()) as page:
            w = page.window
            assert any(n.text == catalog.name for n in w.tree)
            paint(scene, w)
            original, body = w.record(1)
            assert body.decode() == text
            assert click(w, "edit-draft-0") == ("revise", (1,))
            w.send(32, 1)
            assert w.record()[1] == body and w.action(12) == ("clean", ())
            w.send(14, 0, 0, 0, " local")
            assert w.action(12) == ("draft", ())
            assert click(w, "draft-cancel") == w.action(15) == ("cancel", ())
            assert click(w, "draft-commit") == w.action(13) == ("commit", (1,))
            assert source.editors() == before
            paint(scene, w)
            catalog.request("edit", original, b"other window")
            try:
                with closing(catalog.page(*catalog.change(w, "commit", 1))):
                    raise AssertionError("stale edit succeeded")
            except ValueError as error:
                assert "changed elsewhere" in str(error)
            assert w.record()[1] == body + b" local"
            assert click(w, "draft-copy") == ("copy", ())
            with closing(catalog.page(*catalog.change(w, "copy"))) as copied:
                assert copied.window.record(1)[1] == body + b" local"
                assert copied.window.record(2)[1] == b"other window"
                # Identical text in the next editor cannot use the
                # previous draft's stack, even when its bytes match.
                q = copied.window
                q.send(32, 1)
                q.send(11, 2, 0, 0, "a")
                q.send(14, 0, 0, 0, "other window")
                q.send(32, 0)
                q.send(32, 2)
                q.send(11, 2, 0, 0, "z")
                assert q.record()[1] == b"other window"
            assert source.editors() == before
    reopen(scene, catalog, body + b" local")
    with closing(catalog.page()) as page:
        w = page.window
        action, args = click(w, "remove-draft-0")
        assert action == "remove"
        with closing(catalog.page(*catalog.change(w, action, *args))) as removed:
            assert removed.window.record(1)[1] == b"other window"
            assert click(removed.window, "draft-undo") == ("undo", ())
            assert click(removed.window, "draft-forget") == ("forget", ())
            with closing(catalog.page(*catalog.change(removed.window, "undo"))) as undone:
                w = undone.window
                assert w.record(1)[1] == body + b" local"
                w.send(32, 1)
                w.send(14, 0, 0, 0, " final")
                with closing(catalog.page(*catalog.change(w, "commit", 1))) as saved:
                    assert saved.window.record(1)[1] == body + b" local final"
                    with closing(catalog.page(*catalog.change(saved.window, "forget"))) as cleared:
                        assert not any(n.key == "draft-undo" for n in cleared.window.tree)
    with closing(Catalog(scene, 2).page()) as other:
        assert not any(n.key == "draft-0" for n in other.window.tree)


def refused(cat, window, action, *args, reason="draft page changed"):
    before = window.record()
    try:
        cat.change(window, action, *args)
    except ValueError as error:
        assert reason in str(error)
    else:
        raise AssertionError((action, args))
    assert window.record() == before


def actions(scene):
    cat = Catalog(scene, 1)
    other = Catalog(scene, 1 + (1 << 32))
    with connect(scene) as w:
        refused(cat, w, "copy")
    for i in range(8):
        cat.request("save", None, f"example {i}".encode())
    with closing(cat.page()) as page:
        w = page.window
        w.send(16, 0, 480, 360)
        version = w.record(1)[0]
        assert cat.change(w, "remove", 1) == ("remove", version, b"")
        action, (cursor,) = click(w, "draft-older")
        assert cat.change(w, action, cursor) == ("list", str(cursor), b"")
        for request in (("remove", 0), ("remove", 8), ("undo",), ("forget",),
                        ("copy",), ("commit", 1), ("search", 0), ("list", cursor+1), ("unknown",)):
            refused(cat, w, *request)
        refused(other, w, "remove", 1)
        w.send(16, 0, 1600, 1200)
        refused(cat, w, "list", cursor)
        assert cat.change(w, "remove", 8) == ("remove", w.record(8)[0], b"")
        w.send(32, 1)
        w.send(14, value='\n雪 "quoted"')
        body = w.record()[1]
        for request in (("commit", 2), ("remove", 1), ("list", 0), ("sent",)):
            refused(cat, w, *request)
        refused(other, w, "commit", 1)
        with patch.object(w, "request", wraps=w.request) as request:
            frozen = cat.change(w, "commit", 1)
            request.assert_called_once()
        assert frozen == ("edit", version, body)
        w.send(14, value=" later")
        assert cat.change(w, "copy") == ("save", None, body+b" later")
        assert frozen == ("edit", version, body)
        w.send(32, 0)
        refused(cat, w, "commit", 1)


def titles(scene):
    raw = 'A\nB\0C\u200bD\u00a0"' + "雪"*93
    cat = Catalog(scene, 1, raw)
    page = cat.request("list")
    expected = r'A B C D \"' + "雪"*87
    assert page.startswith(b'table shelf {\nproject older more title\n1 0 0 "' +
                           expected.encode() + b'"\n}\ntable drafts {\n')


def pagination(scene):
    cat = Catalog(scene, 1, "Wide project name " * 5)
    for n in range(17):
        cat.request("save", None, f"draft {n}".encode())
    for geometry in ((480, 360), (1600, 1200)):
        cursor, bodies = 0, []
        for _ in range(20):
            with closing(cat.page("list", cursor)) as page:
                w = page.window
                w.send(16, 0, *geometry)
                if cursor:
                    assert click(w, "draft-newest") == ("list", (0,))
                rows = [v for v in w.tree if v.key.startswith("draft-row-")]
                for i in range(len(rows)):
                    assert click(w, f"draft-{i}") == ("insert", (i + 1,))
                    bodies.append(w.record(i + 1)[1])
                if not any(n.key == "draft-older" for n in w.tree):
                    break
                action, (next_cursor,) = click(w, "draft-older")
                assert action == "list" and (cursor == 0 or cursor > next_cursor)
                cursor = next_cursor
        assert bodies == [f"draft {n}".encode() for n in reversed(range(17))]
    for n in range(4):
        cat.request("save", None, str(n).encode() + b"a" * 131071)
    with closing(cat.page()) as page:
        w = page.window
        assert len(w.record(1)[1]) == 131072
        assert click(w, "draft-older")[0] == "list"
        w.send(32, 1)
        assert w.record()[1] == w.record(1)[1]
        assert cat.change(w, "commit", 1) == ("edit", *w.record(1))
        w.send(14, value="x")
        assert len(w.record()[1]) == 131073
        refused(cat, w, "commit", 1, reason="128 KiB")
        refused(cat, w, "copy", reason="128 KiB")
        w.send(11, 2, value="z")
        assert cat.change(w, "commit", 1) == ("edit", *w.record(1))


if __name__ == "__main__":
    with tempfile.TemporaryDirectory(dir=os.environ.get("TMPDIR", "/var/tmp")) as folder:
        for test in (revision, actions, titles, pagination):
            scene = Workspace(shutil.copytree(HERE.parent / "store/reference/store",
                                              Path(folder) / test.__name__), editable=True)
            test(scene)
            assert subprocess.run([HERE / "build/store", scene.directory, "layout"],
                                  capture_output=True, timeout=10, check=True).stdout == b"id\n2\n11\n"
    print("desktop catalog: single-request edits, stale routes, project isolation, stale edits, save copy, revisions, undo, paging and insertion passed")
