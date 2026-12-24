"""Drive first workspace and project creation through the terminal on disposable paths."""
from pathlib import Path
import shutil
import signal
import subprocess
import sys

from unittest.mock import patch

from catalog_test import visible
from compare import B, DOWN, PAGE_DOWN, QUIT, TAB, frame
import delivery_test as d
from editor_test import CLEAR, HIGHLIGHT, SHIFT_LEFT, saved
from launch_test import ENTER, ESC
from providers_test import MENU, setup_cli
from pty_test import window

NEW = "--new-workspace"
OPEN = B+b"n"
ADD = b"\x0e"
EDIT = b"Enter review"
REVIEW = b"Enter create"


def root_id(path):
    meta = path.stat()
    return f"{meta.st_dev}:{meta.st_ino}"


def directory(path):
    path.mkdir()
    return path


def paths(items):
    return d.paste("\n".join(map(str, items)).encode())


def initial(root):
    destination, private = root / "workspace", root / "private"
    folders = [directory(root / name) for name in ("source code", "second")]
    (folders[0] / "note").write_bytes(b"unchanged")
    with window(d.CLI, "--edit", private, NEW, destination) as w:
        assert "New workspace" in visible(w.screen(marker=EDIT))
        # Only continuation rows belong to the preceding path. A new folder starts with "| ".
        entered = visible(w.screen(paths(folders), marker=EDIT)).replace("\n+ ", "")
        assert all(str(p) in entered for p in folders), entered
        w.screen(TAB + "  My work  ".encode(), marker=EDIT)
        reviewed = visible(w.screen(ENTER, marker=REVIEW))
        assert "Project    My work" in reviewed and "New idle Codex thread 1" in reviewed, reviewed
        resolved = reviewed.replace("\n+ ", "")
        assert all(str(p) in resolved for p in folders), resolved
        for extra in (ENTER*2, d.paste(ENTER), d.SEND, b"bad"+ENTER):
            assert visible(w.screen(extra, marker=REVIEW)) == reviewed
        assert not private.exists() and not destination.exists()
        w.screen(ESC, marker=EDIT)
        w.screen(ENTER, marker=REVIEW)
        first = visible(w.screen(ENTER))
        assert "Codex" in first and "Slot 1" in first, first
        w.screen(b"kept")
        w.finish(0, QUIT)
    assert saved(private, destination)[1][-1] == "kept"
    assert d.rows(destination, "projects") == ((1, "My work", "folder_identities", None),)
    assert d.rows(destination, "threads") == ((1, 1, None, "New thread", "Codex", "idle", None),)
    assert d.rows(destination, "panes") == ((0, 1),)
    assert d.rows(destination, "folder_identities") == tuple(
        (i, 1, str(p), root_id(p)) for i, p in enumerate(folders, 1))
    assert not d.rows(destination, "messages") and not d.rows(destination, "prompts")
    assert not (destination / "send_tickets.ktb").exists()
    assert list(folders[0].iterdir()) == [folders[0] / "note"]
    assert (folders[0] / "note").read_bytes() == b"unchanged" and not list(folders[1].iterdir())
    print("projects: two roots, optional trimmed name, separate confirmation, private editing and no delivery")
    return destination, private


def additional(root, db, private):
    folder = directory(root / "π")
    args = ["--edit", private, db]
    highlights = []

    def decoded(body):
        highlights.append(HIGHLIGHT.findall(body))
        return frame(HIGHLIGHT.sub(rb"\1", body))

    with patch("pty_test.frame", decoded), window(d.CLI, *args) as w:
        w.screen()
        w.screen(b" draft"+SHIFT_LEFT)
        assert highlights[-1] == [b"t"]
        menu = w.screen(MENU, marker=b"New project")
        assert "Usage" in visible(menu)
        w.screen(DOWN*11+ENTER, marker=EDIT)
        w.screen(paths([folder]), marker=EDIT)
        w.screen(ENTER, marker=REVIEW)
        # The review must not hold the store lock.
        assert len(d.rows(db, "projects")) == 1
        w.screen(ENTER, marker=b"New project opened")
        w.screen(b"second pane")
        w.screen(TAB)
        assert b"t" in highlights[-1]
        assert saved(private, db)[1][-3:] == (10, 9, "kept draft")
        before = visible(w.screen(B+b"u", marker=b"Undone"))
        assert "kept" in before and "kept draft" not in before, before
        assert "kept draft" in visible(w.screen(B+b"y", marker=b"Redone"))
        w.finish(0, QUIT)
    assert d.rows(db, "projects")[-1] == (2, "π", "folder_identities", None)
    assert d.rows(db, "panes") == ((0, 1), (1, 2))
    drafts = saved(private, db)
    assert drafts[1][-1] == "kept draft"
    assert drafts[2][-1] == "second pane"
    d.command(db, "compact")
    with patch("pty_test.frame", decoded), window(d.CLI, *args) as w:
        assert "second pane" in visible(w.screen())
        w.finish(0, QUIT)
    assert saved(private, db) == drafts
    print("projects: existing editor, default Unicode name, selection, undo, compaction and restart")


def cancellation(root):
    db = root / "cancelled"
    folder = directory(root / "untouched")
    private = root / "unopened"
    for stop in (False, True):
        with window(d.CLI, "--edit", private, NEW, db) as w:
            w.screen(marker=EDIT)
            w.screen(b"relative"+ENTER, marker=b"absolute paths")
            w.screen(CLEAR+paths([folder, folder])+ENTER, marker=b"Check folders")
            w.screen(CLEAR+d.paste(b"/bad\x00folder")+ENTER, marker=b"Invalid or long input")
            w.screen(CLEAR+paths([folder])+ENTER, marker=REVIEW)
            if stop:
                w.finish(128 + signal.SIGTERM, sig=signal.SIGTERM)
            else:
                w.screen(ESC, marker=EDIT)
                w.finish(0, ESC)
        assert not db.exists() and not private.exists() and not list(folder.iterdir())
    print("projects: invalid folders, malformed paste, Esc and signal during review left no state")


def changed(root, db, private):
    folder = directory(root / "moving")
    before = d.rows(db, "projects")
    with window(d.CLI, "--edit", private, db) as w:
        w.screen()
        w.screen(OPEN, marker=EDIT)
        w.screen(paths([folder])+ENTER, marker=REVIEW)
        folder.rename(root / "earlier")
        folder.mkdir()
        w.screen(ENTER, marker=b"changed")
        w.screen(ENTER, marker=REVIEW)
        d.command(db, "save-layout", 2, 1)
        w.screen(ENTER, marker=b"changed")
        w.screen(ESC)
        w.finish(0, QUIT)
    assert d.rows(db, "projects") == before
    assert d.rows(db, "panes") == ((0, 2), (1, 1))
    d.command(db, "save-layout", 1, 2)
    print("projects: folder replacement and changed saved panes rejected without stale writes")


def reviewed_pages(root):
    folder = directory(root / "set")
    roots = [directory(folder / str(i)) for i in range(32)]
    db = root / "paged"
    with window(d.CLI, NEW, db) as w:
        w.screen(marker=EDIT)
        w.screen(paths(roots), marker=EDIT)
        w.screen(ENTER, marker=b"PgDn to continue")
        w.screen(ENTER, marker=b"PgDn to continue")
        w.screen(resize=(8, 55), marker=b"Resize")
        w.screen(resize=(15, 75), marker=b"PgDn to continue")
        for _ in range(33):
            screen = visible(w.screen(PAGE_DOWN, marker=b"Esc edit"))
            if "Enter create" in screen:
                break
        assert "Enter create" in screen and not db.exists()
        assert "Codex" in visible(w.screen(ENTER))
        assert "Read only" in visible(w.screen(resize=(24, 155)))
        w.finish(0, QUIT)
    assert len(d.rows(db, "folder_identities")) == 32
    assert not (db / "sync-id").exists()
    print("projects: 32 folders, narrow resize, paged confirmation and read-only opening")


def lost_result(root):
    # The real task publishes once. This wrapper loses only its success status.
    tools = directory(root / "proxy")
    binary = directory(tools / ".build")
    for item in d.BIN.iterdir():
        if item.name != "projects":
            (binary / item.name).symlink_to(item)
    shutil.copyfile(d.CLI / "terminal.py", tools / "terminal.py")
    helper = binary / "projects"
    invoked = root / "attempts"
    helper.write_text(f"""#!/usr/bin/python3 -I
import subprocess, sys
from pathlib import Path
if sys.argv[2] == 'save-init':
    with Path({str(invoked)!r}).open("ab") as file:
        file.write(b'1')
result = subprocess.run([{str(d.BIN / "projects")!r}, *sys.argv[1:]])
sys.exit(2 if sys.argv[2]=='save-init' else result.returncode)
""")
    helper.chmod(0o700)
    db = root / "uncertain"
    folder = directory(root / "once")
    with window(tools, NEW, db) as w:
        w.screen(marker=EDIT)
        w.screen(paths([folder])+ENTER, marker=REVIEW)
        w.screen(ENTER, marker=b"Save uncertain")
        w.screen(ENTER, marker=b"Save uncertain")
        w.screen(ESC, marker=b"Save uncertain")
        w.finish(0, QUIT)
    assert invoked.read_bytes() == b"1"
    assert len(d.rows(db, "projects")) == len(d.rows(db, "threads")) == 1
    with window(d.CLI, db) as w:
        w.screen()
        w.finish(0, QUIT)
    print("projects: lost publication status blocked retry, one complete workspace after explicit reopen")


def revalidate(root):
    parent = directory(root / "destination")
    db = parent / "moved"
    left = directory(root / "left")
    right = directory(root / "right")
    with window(d.CLI, NEW, db) as w:
        w.screen(marker=EDIT)
        w.screen(str(left).encode()+ADD+str(right).encode()+ENTER, marker=REVIEW)
        parent.rename(root / "old-parent")
        parent.mkdir()
        w.screen(ENTER, marker=b"changed")
        assert not db.exists() and not list((root / "old-parent").iterdir())
        w.screen(ENTER, marker=REVIEW)
        db.mkdir()
        note = db / "existing"
        note.write_bytes(b"original")
        w.screen(ENTER, marker=b"changed")
        w.finish(0, QUIT)
    assert list(db.iterdir()) == [note] and note.read_bytes() == b"original"
    print("projects: replaced parent and competing initializer preserved both destinations")


def guardrails(root):
    db, private = d.fixture(root, "guardrails")
    before = d.rows(db, "projects")
    with window(d.CLI, "--edit", private, db, "1", "2", "61", "62") as w:
        w.screen()
        w.screen(OPEN, marker=b"Close a pane first")
        w.finish(0, QUIT)
    with window(d.CLI, *d.args(db, private, 61, child=d.HERE.parent / "provider/fixture.py")) as w:
        w.screen()
        result = visible(w.screen(b"keep"+d.SEND+OPEN, marker=b"Finish sends"))
        assert "New project" not in result
        w.screen(d.STOP, marker=b"Cancelled")
        w.finish(0, QUIT)
    assert d.rows(db, "projects") == before
    tickets = d.rows(db, "send_tickets")
    assert not tickets, tickets
    assert saved(private, db)[61][-1] == "keep"
    print("projects: four panes and pending countdown refused another project without losing a draft")


def invalid_args(root):
    cmd = [sys.executable, "-B", "-I", d.CLI / "terminal.py"]
    store = root / "never"
    link = root / "link"
    link.symlink_to(root / "private")
    for args in (["--edit", link, NEW, store], ["--edit", d.CLI / "terminal.py", NEW, store],
                 [NEW], [NEW, "relative"], [NEW, store, "1"], ["--edit", store / "inside", NEW, store],
                 ["--edit", root / "private", "--send", "Codex", sys.executable, NEW, store]):
        result = subprocess.run([*cmd, *args], input=b"", capture_output=True, timeout=5)
        assert result.returncode == 64 and result.stderr.startswith(b"usage:") and not result.stdout, result
        assert not store.exists()


def main(parent):
    d.BIN = parent / ".build"
    root = directory(parent / "new-projects")
    setup_cli(root)
    db, private = initial(root)
    additional(root, db, private)
    cancellation(root)
    changed(root, db, private)
    reviewed_pages(root)
    lost_result(root)
    revalidate(root)
    guardrails(root)
    invalid_args(root)


if __name__ == "__main__":
    main(Path(sys.argv[1]).resolve())
