"""Compare the sent prompt catalog to the SQL used by the Rust store."""
from contextlib import closing
import json
import os
from pathlib import Path
import re
import sqlite3
import tempfile

from catalog import Catalog
from catalog_test import click, paint, refused
from host import connect
from panes_test import fixture, image, store


def results(catalog, query):
    cursor = 0
    for _ in range(100):
        data = catalog.request("search", cursor, query.encode())
        rows, meta = data.split(b"\n}\ntable sent {\nolder more query\n")
        older, more, value = meta.split(b"\n")[0].split(b" ", 2)
        assert bool(int(older)) == bool(cursor) and json.loads(value) == query
        records = rows.split(b"\n")[2:]
        assert len(records) <= 16
        for record in records:
            key, body = record.split(b" ", 1)
            assert int(key) > 0 and (cursor == 0 or cursor > int(key))
            cursor = int(key)
            yield json.loads(body)
        if more == b"0":
            return
        assert more == b"1" and records
    raise AssertionError("catalog cursor did not end")


def reference(scene, cat):
    source = (Path(__file__).resolve().parents[2] / "src/store.rs").read_text()
    query = re.search(r'"(SELECT body FROM prompts WHERE instr[^"]+)"', source)[1]
    before = image(scene)
    with closing(sqlite3.connect(":memory:")) as db:
        db.create_function("reusable", 1, lambda text: int(
            bool(text.strip()) and len(text.encode()) <= 131072 and "\0" not in text))
        db.execute("CREATE TABLE prompts(id INTEGER PRIMARY KEY, body TEXT)")
        for row in store(scene, "table", "prompts", 1).split(b"\n")[1:-1]:
            key, body = row.split(b" ", 1)
            db.execute("INSERT INTO prompts VALUES(?,?)", (int(key), json.loads(body)))
        for text in ("", "NeEdLe", "GAMMA", "ß", "Ünïc", "ünïc", "星", "😀", "%", "_",
                     "tab\tnewline\n", '"', "\\", "\x01", "  ", "x"*512):
            expected = [r[0] for r in db.execute(query, (text, 10000))]
            actual = list(results(cat, text))
            assert actual == expected, (text, len(actual), len(expected))
            assert actual[:500] == [r[0] for r in db.execute(query, (text, 500))]
    for bad in (b"x"*513, b"\0", b"\xff"):
        try:
            cat.request("search", 0, bad)
            raise AssertionError("invalid query succeeded")
        except ValueError as error:
            assert "512" in str(error)
    assert image(scene) == before


def navigation(scene, cat):
    with connect(scene) as source, closing(cat.page()) as drafts:
        w = drafts.window
        w.send(16, 0, 480, 360)
        assert click(w, "sent-prompts") == ("sent", ())
        assert w.action(18) == ("ignore", ())
        source.send(14, 0, 0, 0, "private 雪")
        source.send(0, 1)
        before = source.editors()
        with closing(cat.page(*cat.change(w, "sent"))) as sent:
            w = sent.window
            w.send(16, 0, 480, 360)
            assert click(w, "show-drafts") == ("list", (0,))
            assert click(w, "close") == w.action(15) == ("back", ())
            assert click(w, "draft-0") == ("insert", (1,))
            assert not any(n.key.startswith(("edit-draft", "remove-draft")) for n in w.tree)
            assert next(n.rect[3] for n in w.tree if n.role == 5) >= 18
            _, (cursor,) = click(w, "draft-older")
            refused(cat, w, "remove", 1)
            refused(cat, w, "copy")
            w.send(14, 0, 0, 0, "nEeDlE")
            refused(cat, w, "search", cursor)
            assert cat.change(w, "list", 0) == ("list", "0", b"")
            assert not any(n.key == "draft-0" for n in w.tree)
            assert w.action(18) == click(w, "sent-search") == ("search", (0,))
            paint(scene, w)
            command = cat.change(w, "search", 0)
            w.send(14, value="x"*507)
            refused(cat, w, "search", 0, reason="512 bytes")
            w.send(11, 2, value="z")
            assert cat.change(w, "search", 0) == command
        bodies = []
        for _ in range(50):
            with closing(cat.page(*command)) as page:
                w = page.window
                w.send(16, 0, 480, 360)
                assert w.record()[1] == b"nEeDlE"
                if bodies:
                    assert click(w, "draft-newest") == ("search", (0,))
                count = sum(n.key.startswith("draft-row-") for n in w.tree)
                for i in range(count):
                    assert click(w, f"draft-{i}") == ("insert", (i+1,))
                    bodies.append(w.record(i+1)[1].decode())
                if not any(n.key == "draft-older" for n in w.tree):
                    break
                op, args = click(w, "draft-older")
                assert op == "search"
                command = cat.change(w, op, *args)
        assert bodies == list(results(cat, "needle")) and len(bodies) > 16
        assert source.editors() == before
        source.send(14, 0, 0, 0, bodies[0])
        assert source.record()[1] == ("private " + bodies[0]).encode()
        source.send(11, 2, 0, 0, "z")
        assert source.editors() == before
    with closing(cat.page("search", 0, b"private")) as page:
        assert any(n.text.startswith("No matches") for n in page.window.tree)


def changes(scene, cat):
    cat.request("save", None, b"explicit project draft")
    assert not list(results(cat, "explicit project draft"))
    body = 'hit \\ " \n}\ntable sent {\n 🎩'
    store(scene, "edit", 1139, 2, data=body.encode())
    store(scene, "edit", 1126, 0, data=b"assistant hit")
    assert list(results(cat, "hit")) == [body]
    store(scene, "edit", 2, 0, data=body.encode())
    assert list(results(cat, "hit")) == [body]
    with closing(cat.page("search", 0, b"hit")) as page:
        assert page.window.record(1)[1] == body.encode()
    large = b"huge " + b"x"*131067
    store(scene, "edit", 1139, 3, data=large)
    store(scene, "compact")
    with closing(cat.page("search", 0)) as page:
        assert page.window.record(1)[1] == large
        assert click(page.window, "draft-older") == ("search", (int(
            store(scene, "table", "prompts", 1).split(b"\n")[-2].split(b" ")[0]),))
    assert list(results(cat, "hit")) == [body]


with tempfile.TemporaryDirectory(dir=os.environ.get("TMPDIR", "/var/tmp")) as folder:
    scene = fixture(Path(folder), "catalog")
    cat = Catalog(scene, 1, "Arbitrary project title " * 8)
    reference(scene, cat)
    navigation(scene, cat)
    changes(scene, cat)
print("sent prompts: 16 SQLite searches, narrow paging, selection, edits, deduplication and isolation passed")
