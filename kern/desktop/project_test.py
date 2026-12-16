"""Exercise the native project page and two-phase store change offscreen."""
from contextlib import closing
import json
import os
from pathlib import Path
import struct
import subprocess
import sys
from tempfile import TemporaryDirectory
from unittest.mock import patch

from harness_test import draw
from host import Workspace, connect
from panes_test import STORE, check_order, click, editors, fixture, image, point, store
from delivery_test import rows, session
from project_form import ProjectForm, check_format, fields, staged
from reply_test import pick, setup
from forms.log import read
from forms.storage import decode, encode
from forms.table import Table
from paint import PangoCairo


def refuse(reason, fn, *args):
    try:
        fn(*args)
    except ValueError as error:
        assert reason in str(error), error
        return
    raise AssertionError("project request unexpectedly accepted")


def target(scene, w):
    name, args = w.action(79)
    assert (name, args) == click(w, "project") == ("new-project", (2, 11))
    return ProjectForm(scene, args)


def form(scene, w):
    assert w.tree[0].key == "new-project"
    assert w.action(12) == ("clean", ())
    render = PangoCairo.show_layout

    def check(ctx, layout):
        assert not layout.is_ellipsized(), layout.get_text()
        render(ctx, layout)

    for width, height in ((1420, 900), (480, 360), (320, 240)):
        w.send(16, x=width, y=height)
        with patch.object(PangoCairo, "show_layout", check):
            painter = draw(scene, w)
        assert len(painter.prompts) == 2
        for node in w.tree:
            x, y, dx, dy = node.rect
            assert 0 <= x <= x + dx <= width and 0 <= y <= y + dy <= height, node
            if node.role == 5:
                assert dx >= 240 and dy >= 22, node
        assert click(w, "project-cancel") == w.action(15) == ("back", ())
        assert click(w, "project-open") == w.action(13) == ("open-project", ())
        assert w.action(79) == ("ignore", ())
        w.send(29, 2)
        w.send(14, value="/one")
        assert w.geometry(0, 4).origin == 0
        w.send(11, 2, value="z")
        w.send(29, 1)
    w.send(14, value="本")
    w.send(11, 2, value="z")
    assert editors(w) == ["", ""]
    w.send(11, 3, value="z")
    assert w.action(12) == ("draft", ())
    p = point(w, "pane-2/prompt")
    assert click(w, "pane-2/prompt") == ("pass", ())
    w.send(38, 0, p[0] * 64, p[1] * 64)
    assert w.active == 2
    w.send(14, value="\n".join(f"/synthetic/{i}" for i in range(32)))
    painter = draw(scene, w)
    assert painter.offsets["pane-2/prompt"] > 0
    assert painter.wheel(w, *p, -1)
    w.send(11, 2, value="z")
    assert editors(w) == ["本", ""]
    w.send(29, 1)
    w.send(11, 2, value="z")
    assert w.action(12) == ("clean", ())


def create(root):
    scene = setup(root, "workspace", "Synthetic answer")
    first, second = root / "one folder", root / "雪"
    first.mkdir()
    second.mkdir()
    with connect(scene) as main:
        pending = pick(scene, main)
        pending.check()
        pending.apply(main)
        quote = main.record()[1]
        assert quote.startswith(b"> Synthetic answer")
        main.send(29, 2)
        main.send(14, value="unsent 🐿")
        main.send(0, 1)
        selection = main.anchor, main.focus
        original = main.handover()
        before = image(scene)
        dialog = target(scene, main)
        with closing(dialog.page()) as page:
            form(scene, page.window)
        assert image(scene) == before and main.handover() == original
        with closing(dialog.page()) as page:
            w = page.window
            w.send(14, value="  Research 雪  ")
            w.send(29, 2)
            w.send(14, value=f"{first}\n{second}")
            request = fields(w)
            other = original[:40] + bytes(8) + original[48:]
            refuse("Workspace changed", dialog.submit, other, request)
            state = bytearray(original)
            state[20:24] = bytes(4)
            refuse("invalid saved split", dialog.submit, bytes(state), request)
            refuse("Invalid project fields", dialog.submit, original, request + b"\1")
            assert image(scene) == before and main.handover() == original and fields(w) == request
            with closing(dialog.submit(original, request)) as page2:
                new = page2.window
                assert new.active == 3 and new.record()[1] == b""
                assert any(n.text == "Research 雪" for n in new.tree)
                new.send(29, 2)
                assert new.record()[1] == "unsent 🐿".encode()
                assert (new.anchor, new.focus) == selection
                new.send(29, 1)
                assert new.record()[1] == quote
                new.send(11, 2, value="z")
                assert new.record()[1] == b""
                new.send(11, 3, value="z")
                assert new.record()[1] == quote
                draw(scene, new)
        check_order(scene, 2, 11, 61)
        log = read((scene.directory / "log.ktl").read_bytes())
        assert len(log.transactions) == 1 and {op.table for op in log.transactions[0]} == {
            "projects", "folder_identities", "panes", "threads"}
        assert quote not in (scene.directory / "log.ktl").read_bytes()
        assert not list(first.iterdir()) and not list(second.iterdir())
    with connect(scene) as reopened:
        assert any(n.text == "Research 雪" for n in reopened.tree)
        assert editors(reopened) == ["", "", ""]


def snapshots(root):
    scene = fixture(root, "snapshot")
    with connect(scene) as main:
        refuse("Expected the local project form", fields, main)
        dialog = target(scene, main)
        with closing(dialog.page()) as page:
            w = page.window
            assert fields(w) == bytes(8)
            name = "雪"*42 + "é"
            paths = "/雪\n" + "a"*131067
            w.send(14, value=name)
            w.send(29, 2)
            w.send(14, value=paths)
            w.send(0, 1)
            selection = w.active, w.anchor, w.focus
            expected = struct.pack("<II", 128, 131072) + name.encode() + paths.encode()
            assert fields(w) == fields(w) == expected
            assert (w.active, w.anchor, w.focus) == selection
            w.send(11, 2, value="z")
            assert fields(w) == struct.pack("<II", 128, 0) + name.encode()
            w.send(11, 3, value="z")
            assert fields(w) == expected
    print("projects: exact field packets, both byte limits, selection, undo and redo")


def refusals(root):
    scene = fixture(root, "refuse")
    refuse("read-only", ProjectForm, Workspace(scene.directory), (2, 11))
    with connect(scene) as main:
        dialog = target(scene, main)
        state = main.handover()
        with closing(dialog.page()) as page:
            w = page.window
            before = image(scene)
            w.send(14, value="é" * 65)
            refuse("128 bytes", fields, w)
            w.send(11, 2, value="z")
            w.send(29, 2)
            refuse("1 to 32", dialog.submit, state, fields(w))
            for value, error in (("relative", "absolute"), (str(root / "absent"), "No such"),
                                 ("\n".join([str(root / "雪")] * 2), "already part")):
                w.send(14, value=value)
                request = fields(w)
                refuse(error, dialog.submit, state, request)
                assert fields(w) == request and image(scene) == before
                w.send(11, 2, value="z")
            w.send(14, value=str(root / "雪"))
            store(scene, "save-layout", 11, 2)
            before = image(scene)
            refuse("Workspace changed", dialog.submit, state, fields(w))
            assert image(scene) == before
    store(scene, "save-layout", 1, 2, 11, 12)
    with connect(scene) as full:
        assert full.action(79) == ("full", ())


def child(root, paths):
    client = root / "verify-launch"
    names = [str(p) for p in paths]
    prefix = "Project folders: " + json.dumps(names, ensure_ascii=False, separators=(",", ":")) + "\n\n"
    prompt = (prefix if len(names) > 1 else "") + "inspect folders"
    client.write_text(f"""#!/usr/bin/python3 -I
import json, os, sys
assert os.getcwd() == {names[0]!r}
assert json.loads(os.environ["OMARCHYCODE_ROOTS"]) == {names!r}
assert os.environ["OMARCHYCODE_THREAD"] == "62"
assert sys.argv[6:] == {[v for name in names[1:] for v in ("--add-dir", name)]!r}
assert sys.stdin.read() == {prompt!r}
print(json.dumps(dict(type="result", subtype="success", result="folders verified")))
""")
    client.chmod(0o700)
    return client


def changed_roots(scene, paths, s):
    store(scene, "compact")
    second = paths[1]
    moved = second.with_name("displaced")
    second.rename(moved)
    for mode in ("missing", "replaced"):
        if mode == "replaced":
            second.mkdir()
        before = image(scene)
        result = subprocess.run([STORE, scene.directory, "send-target", "62", "desktop"],
                                capture_output=True, timeout=5)
        assert result.returncode and b"project folder" in result.stderr, result
        assert image(scene) == before
    second.rmdir()
    moved.rename(second)
    # Reorder two additional directories without changing the working directory.
    s.step("submit", "held")
    file = scene.directory / "folder_identities.ktb"
    original = file.read_bytes()
    table = decode(original)
    a, b = table.rows[-2:]
    swapped = ((a[0], *b[1:]), (b[0], *a[1:]))
    file.write_bytes(encode(Table(table.columns, table.rows[:-2] + swapped)))
    assert s.step("now", "recovered").reason == "route"
    assert not s.d._watch and s.editor().text == "inspect folders"
    assert not rows(scene, "reply_turns")
    file.write_bytes(original)


def delivery(root, count):
    scene = fixture(root, f"delivery-{count}")
    paths = [root / f'{count} folder "{i}" 雪' for i in range(count)]
    for path in paths:
        path.mkdir()
    with connect(scene) as main:
        dialog = target(scene, main)
        with closing(dialog.page()) as page:
            page.window.send(29, 2)
            page.window.send(14, value="\n".join(map(str, paths)))
            with closing(dialog.submit(main.handover(), fields(page.window))) as opened:
                assert opened.window.active == 3
    assert store(scene, "thread", 3, "Claude").split() == [b"id", b"62"]
    store(scene, "save-layout", 62)
    with session(scene, child(root, paths)) as s:
        s.step("attach", "ready")
        s.type("inspect folders")
        if count > 2:
            changed_roots(scene, paths, s)
        s.step("submit", "held")
        s.step("now", "starting")
        accepted = s.poll("accepted")
        assert s.poll("completed").turn == accepted.turn
    store(scene, "compact")
    assert rows(scene, "messages")[-1][3] == "folders verified"
    assert rows(scene, "send_tickets")[0][11] == "inspect folders"
    assert all(not list(p.iterdir()) for p in paths)


def incompatible_workspace(root):
    scene = fixture(root, "future workspace")
    folder = scene.directory
    private = root / "unused recovery"
    check_format(scene)
    assert not (folder / "lock").exists()
    env = dict(os.environ, GDK_BACKEND="unavailable")
    env.pop("DISPLAY", None)
    env.pop("WAYLAND_DISPLAY", None)
    host = Path(__file__).with_name("window.py")
    modes = (["--store", folder], ["--workspace", folder, "--recovery", private, "--slot", "1"],
             ["--workspace", folder, "--diagnose-report", "1"])
    newer = b"This workspace uses a newer format. Update P3 Code before opening it."
    incompatible = b"Incompatible workspace format. Check your P3 Code version before opening it."
    sys.path.append(str(Path(__file__).resolve().parents[1] / "store"))
    from schema_cases import future_files
    changes = list(future_files(folder))
    for path, data, reason in ((folder / "log.ktl", b"KTL2", newer),
                               (folder / "reply_usage.ktb", b"KTB2", newer),
                               (*changes[0], incompatible), (*changes[-1], incompatible)):
        previous = path.read_bytes() if path.exists() else None
        path.write_bytes(data)
        original = {p.name: p.read_bytes() for p in folder.iterdir()}
        for args in modes:
            result = subprocess.run([sys.executable, "-B", host, *args], input=b"", capture_output=True,
                                    timeout=6, env=env)
            assert result.returncode == 2 and not result.stdout, result
            assert len(result.stderr.splitlines()) == 1 and reason in result.stderr, result
            assert not private.exists() and original == {p.name: p.read_bytes() for p in folder.iterdir()}
        if previous is None:
            path.unlink()
        else:
            path.write_bytes(previous)
    print("projects: incompatible workspace stopped before recovery, diagnosis and window creation")


def first_workspace(root):
    scene = Workspace(root / "new local store", editable=True)
    first = ProjectForm(scene, None)
    with closing(first.page()) as page:
        w = page.window
        w.send(14, value="First project")
        w.send(29, 2)
        w.send(14, value=f"{root / '雪'}\n{root / 'one folder'}")
        request = fields(w)
        refuse("cannot inherit", first.submit, b"", request)
        with patch("project_form.Display", side_effect=ValueError("bad renderer")):
            refuse("bad renderer", first.submit, None, request)
        assert not scene.directory.exists() and fields(w) == request
        with closing(first.submit(None, request)) as opened:
            assert opened.window.active == 1 and editors(opened.window) == [""]
            assert any(node.text == "First project" for node in opened.window.tree)
        assert fields(w) == request
    check_order(scene, 1)
    check_format(scene)
    assert len(list(scene.directory.glob("*.ktb"))) == 87
    before = image(scene)
    refuse("already exists", ProjectForm, scene, None)
    try:
        with staged(scene.directory, None, request):
            raise AssertionError("Existing workspace allowed a second preview")
    except ValueError:
        pass
    assert before == image(scene)
    with connect(scene) as reopened:
        assert editors(reopened) == [""] and reopened.action(79) == ("new-project", (1,))
    assert all(not rows(scene, table) for table in ("messages", "prompts", "reply_turns"))
    print("projects: first native workspace, renderer refusal, restart and no overwrite")


if __name__ == "__main__":
    with TemporaryDirectory() as directory:
        root = Path(directory)
        snapshots(root)
        if sys.argv[1:] == ["--fields"]:
            sys.exit(0)
        create(root)
        refusals(root)
        incompatible_workspace(root)
        first_workspace(root)
        for size in (1, 2, 32):
            delivery(root, size)
    print("projects: 1, 2 and 32 verified folders, changed identities and reordered destinations")
    print("projects: native form, keyboard and pointer actions, stale previews, private Reply and undo handover")
