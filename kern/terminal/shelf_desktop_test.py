"""Reconcile an interrupted terminal edit against the native desktop catalog."""
from contextlib import closing
from pathlib import Path
import sys

from shelf_test import (ALL, COPY, DRAFTS, EDIT, SAVE, TEXT, accepted, d, editor, has,
                        live, no_tickets, paired, saved, terminal)
from shelf_recovery_test import RECOVER, kill_editor, record

# The terminal also has a catalog_test module. Qualify the desktop one.
KERN = Path(__file__).resolve().parents[1]
sys.path[:0] = [str(KERN/"desktop"), str(KERN)]
from catalog import Catalog
from desktop.catalog_test import click, paint
from host import Workspace
del sys.path[:2]

NEW = "terminal edit e\u0301 甲"
SUFFIX = " desktop 🎨"


def revise(page, text):
    w = page.window
    assert w.record(1)[1] == text.encode()
    assert click(w, "edit-draft-0") == ("revise", (1,))
    w.send(32, 1)
    w.send(14, value=SUFFIX)
    assert w.record()[1] == (text + SUFFIX).encode()
    assert click(w, "draft-commit") == ("commit", (1,))


def page_rows(cat, count):
    with closing(cat.page()) as page:
        w = page.window
        paint(cat.scene, w)
        assert click(w, "draft-0") == ("insert", (1,))
        return {key: body.decode() for key, body in (w.record(i+1) for i in range(count))}


def main(work, sync):
    d.BIN = work/".build"
    terminal.TASK = d.BIN/"terminal"
    root = work/"desktop-exchange"
    root.mkdir()
    left, private, right, other, exchange = paired(root, sync)
    cat = Catalog(Workspace(right, editable=True), 3, "Alpha")
    transcripts = {p: d.rows(p, "messages") for p in (left, right)}
    cat.request("save", None, TEXT.encode())
    exchange()
    path = record(private, left)
    with closing(cat.page()) as page:
        revise(page, TEXT)
        kill_editor(left, private, [ALL + NEW.encode(), SAVE])
        raw = path.read_bytes()
        exchange()
        assert page_rows(cat, 1) == live(left) and list(live(left).values()) == [TEXT]
        assert all(NEW.encode() not in p.read_bytes() for directory in (left, right, root/"trusted")
                   for p in directory.rglob("*") if p.is_file())
        cat.request(*cat.change(page.window, "commit", 1))
    exchange()
    assert path.read_bytes() == raw
    assert list(live(left).values()) == [TEXT + SUFFIX]
    with editor(private, left) as send:
        has(send(DRAFTS), RECOVER)
        accepted(send, SAVE, "Replace this", "Save unconfirmed")
        assert path.read_bytes() == raw
        accepted(send, COPY, "Save a copy", "Saved to project")
    assert not path.exists()
    exchange()
    assert page_rows(cat, 2) == live(left)
    assert set(live(left).values()) == {NEW, TEXT + SUFFIX}

    # A desktop editor with an old row must also keep its uncommitted bytes.
    with closing(cat.page()) as stale:
        revise(stale, NEW)
        with editor(private, left) as send:
            send(DRAFTS)
            has(send(EDIT), NEW)
            send(b" final")
            accepted(send, SAVE, "Replace this", "Draft updated")
        exchange()
        try:
            cat.request(*cat.change(stale.window, "commit", 1))
        except ValueError as error:
            assert "changed elsewhere" in str(error)
        else:
            raise AssertionError("a stale desktop editor overwrote the terminal edit")
        assert stale.window.record()[1] == (NEW + SUFFIX).encode()
        assert click(stale.window, "draft-copy") == ("copy", ())
        cat.request(*cat.change(stale.window, "copy"))
    exchange()
    for directory in (left, right):
        d.command(directory, "compact")
        assert d.rows(directory, "messages") == transcripts[directory]
        no_tickets(directory)
    exchange()
    assert page_rows(cat, 3) == live(left)
    assert set(live(left).values()) == {TEXT + SUFFIX, NEW + " final", NEW + SUFFIX}
    assert saved(private, left)[62][-1] == "left private"
    assert saved(other, right)[62][-1] == "right private"
    print("desktop and terminal: interrupted review, private isolation, stale saves both ways, copies and compaction")


if __name__ == "__main__":
    main(Path(sys.argv[1]).absolute(), Path(sys.argv[2]).absolute())
