"""Exercise a native store through the desktop renderer without a display."""
from pathlib import Path
import os
import shutil
import subprocess
import sys
import tempfile

import cairo
from host import HERE, Workspace, connect
from paint import Painter

sys.path.insert(0, os.environ["KERN_TREE"])
from forms.storage import decode, encode
from forms.table import Table

REF = HERE.parent / "store/reference"
STORE = HERE / "build/store"


def command(folder, *args, body=b"", refuse=None):
    p = subprocess.run([STORE, folder, *args], input=body, capture_output=True, timeout=10)
    if refuse:
        assert p.returncode and not p.stdout and refuse in p.stderr, (args, p.stderr)
    else:
        assert p.returncode == 0 and not p.stderr, (args, p.stderr)
    return p.stdout


def paint(scene, window):
    surface = cairo.ImageSurface(cairo.FORMAT_ARGB32, 1420, 900)
    Painter(scene).draw(cairo.Context(surface), window)
    assert len(set(surface.get_data().cast("I")[::127])) >= 8


def first_turn(window):
    # The saved conversations start at the tail with older rows unmounted.
    track = next(n for n in window.tree if n.key == "turns")
    neighbors = window.scroll[1:]
    window.send(13, 0, int(track.rect[0] + 3), int(track.rect[1] + 3))
    assert window.scroll == [0, *neighbors]


def check_snapshot(folder):
    original = command(folder, "workspace")
    assert original == (REF / "workspace.out").read_bytes()
    scene = Workspace(folder)
    before = "emoji 😀 and CJK 漢字 #2.0"
    after = 'New "title" 漢字'
    with connect(scene) as window:
        paint(scene, window)
        assert before not in {n.text for n in window.tree}
        first_turn(window)
        assert before in {n.text for n in window.tree}
        assert [n.text for n in window.tree if n.role == 5] == ["", ""]
        assert any(n.role == 3 and n.text == "grok" for n in window.tree)
        assert not any(n.key.startswith("quota-") for n in window.tree)
        # A window holds no lock. A writer can commit and compact under it.
        command(folder, "edit", "2", body=after.encode())
        changed = command(folder, "workspace")
        assert changed != original
        command(folder, "compact")
        assert command(folder, "workspace") == changed
        window.send(14, 0, 0, 0, "local draft")
        assert before in {n.text for n in window.tree}
        assert [n.text for n in window.tree if n.role == 5] == ["local draft", ""]
    with connect(scene) as window:
        first_turn(window)
        texts = {n.text for n in window.tree}
        assert after in texts and before not in texts and "local draft" not in texts
        paint(scene, window)
    command(folder, "undo", "2")
    # Undo derives a new title from the restored first user message.
    restored = original.replace("Ünïcode title Ä".encode(), before.encode())
    assert command(folder, "workspace") == restored
    command(folder, "compact")


def check_grid(folder):
    scene = Workspace(folder, (13, 21, 5, 2))
    with connect(scene) as window:
        paint(scene, window)
        assert [n.key for n in window.tree if n.role == 5] == [f"pane-{i}/prompt" for i in range(1, 5)]
        assert {"alpha", "Beta Ünïcode NeEdLe", "BÜ", "model-3"} <= {n.text for n in window.tree}
        assert any(n.text.startswith("long ") and len(n.text) == 20005 for n in window.tree)
        window.send(16, 0, 620, 700)
        assert sum(n.key.startswith("tab-") for n in window.tree) == 4
        window.send(16, 0, 1420, 900)
        paint(scene, window)


def check_created_panes(folder):
    scene = Workspace(folder)
    assert command(folder, "thread", "1", "Codex") == b"id\n61\n"
    command(folder, "save-layout", "61")
    with connect(scene) as window:
        assert "What are we building?" in {n.text for n in window.tree}
    command(folder, "message", "61", "first", "user", body=b"Parent question")
    assert command(folder, "thread", "1", "Claude", "61") == b"id\n62\n"
    command(folder, "save-layout", "62")
    with connect(scene) as window:
        texts = {n.text for n in window.tree}
        assert "What should this agent do?" in texts and "Parent question" not in texts
    command(folder, "message", "62", "second", "user", body=b"Child question")
    command(folder, "save-layout", "62", "61")
    command(folder, "compact")
    with connect(scene) as window:
        paint(scene, window)
        assert [n.key for n in window.tree if n.key.startswith("timeline-")] == [
            "timeline-62", "timeline-61"]
        child, parent = (next(n for n in window.tree if n.text == text)
                         for text in ("Child question", "Parent question"))
        divider = next(n for n in window.tree if n.key == "columns-top")
        assert child.rect[0] < divider.rect[0] < parent.rect[0]


def replace_rows(folder, name, change):
    path = folder / f"{name}.ktb"
    table = decode(path.read_bytes())
    path.write_bytes(encode(Table(table.columns, tuple(change(table.rows)))))


def custom(folder):
    def profiles(rows):
        for row in rows:
            if row[0] in (2, 11):
                row = (*row[:4], "ßeta 世界" if row[0] == 2 else "pBrainShell", *row[5:])
            yield row

    replace_rows(folder, "threads", profiles)
    scene = Workspace(folder)
    with connect(scene) as window:
        assert {"SS世", "terminal"} <= {n.text for n in window.tree}
        paint(scene, window)


def invalid(folder):
    for ids, error in [(("2", "2"), b"repeated"), (("2", "0"), b"unknown"),
                       (("9999",), b"unknown"), (("1", "2", "3", "4", "5"), b"four"),
                       (("2x",), b"invalid number")]:
        command(folder, "workspace", *ids, refuse=error)
    replace_rows(folder, "panes", lambda _: [])
    command(folder, "workspace", refuse=b"no saved panes")
    assert command(folder, "workspace", "5").endswith(b"thread id role body\n}\n")
    # This fits once in the arena. A second copy during decoding overflows.
    large = "é" * 300000
    command(folder, "edit", "60", body=large.encode())
    with connect(Workspace(folder, (2,))) as window:
        first_turn(window)
        assert any(n.text == large for n in window.tree)
    command(folder, "edit", "60", body=b"A" * 1048576)
    command(folder, "workspace", "2", refuse=b"capacity")
    command(folder, "undo", "60")
    path = folder / "messages.ktb"
    raw = path.read_bytes()
    path.write_bytes(raw[:-1] + bytes([raw[-1] ^ 1]))
    command(folder, "workspace", "2", refuse=b"checksum")


with tempfile.TemporaryDirectory(dir=os.environ.get("TMPDIR", "/var/tmp")) as tmp:
    check_created_panes(shutil.copytree(REF / "store", Path(tmp) / "created"))
    data = shutil.copytree(REF / "store", Path(tmp) / "test workspace")
    check_grid(data)
    check_snapshot(data)
    custom(data)
    invalid(data)
print("desktop store: new parent and child, saved panes, grid, edits, compaction, Unicode, custom providers and refusals passed")
