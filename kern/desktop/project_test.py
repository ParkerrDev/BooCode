"""Exercise the native project page and two-phase store change offscreen."""
from contextlib import closing
from pathlib import Path
from tempfile import TemporaryDirectory
from unittest.mock import patch

from harness_test import draw
from host import Workspace, connect
from panes_test import check_order, click, editors, fixture, image, point, store
from project_form import ProjectForm, fields
from reply_test import pick, setup
from forms.log import read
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


if __name__ == "__main__":
    with TemporaryDirectory() as directory:
        root = Path(directory)
        create(root)
        refusals(root)
    print("projects: native form, keyboard and pointer actions, stale previews, private Reply and undo handover")
