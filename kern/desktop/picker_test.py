"""Headless provider choices through the native UI and staged account store."""
from concurrent.futures import ThreadPoolExecutor
from contextlib import ExitStack, closing, contextmanager
from pathlib import Path
import subprocess
import tempfile
from unittest.mock import patch

import cairo

from host import Workspace, connect
from limits_profiles_test import profile, query
from paint import Painter, PangoCairo
from panes_test import check_order, click, fixture, image, point, store
from picker import Picker
from recovery import Recovery
from forms.log import read
from forms.table import parse

CUSTOM = "Café 工作"
BACK = ("back", ())
IGNORE = ("ignore", ())


def workspace(root, name):
    scene = fixture(root, name)
    for _ in range(2):
        store(scene, "thread", 1, "Claude")
    store(scene, "message", 62, "picker-1", "user", data=b"Find the missing test")
    store(scene, "message", 62, "picker-2", "assistant", data="Found it. 漢字".encode())
    store(scene, "save-layout", 61, 62)
    query(scene, "add", data=b"=" + profile(CUSTOM))
    query(scene, "add", data=b"=" + profile("Other", "external"))
    query(scene, "add", data=b"=" + profile("Hidden"))
    query(scene, "hide", "Hidden", "1")
    store(scene, "compact")
    return scene


def labels(window):
    return [n.text for n in window.tree if n.role == 2]


def repaint(window, result):
    assert result == ("redraw", ()), result
    window.send(16, 0, *map(int, window.tree[0].rect[2:]))


def button(window, title):
    return next(window.tree[n.parent].key for n in window.tree
                if n.text == title and n.parent >= 0 and window.tree[n.parent].role == 1)


def draw(scene, w, width, height):
    w.send(16, 0, width, height)
    painter = Painter(scene)
    surface = cairo.ImageSurface(cairo.FORMAT_ARGB32, width, height)
    show = PangoCairo.show_layout

    def visible(ctx, layout):
        if layout.get_text() == CUSTOM:
            assert not layout.is_ellipsized()
        show(ctx, layout)

    with patch.object(PangoCairo, "show_layout", visible):
        painter.draw(cairo.Context(surface), w)
    for node in w.tree:
        if node.role == 1:
            x, y, a, b = node.rect
            assert 0 <= x < x + a <= width and 0 <= y < y + b <= height, node
            assert painter.pointer_event(w, *point(w, node.key))[0] == 13, node
    assert len(set(surface.get_data().cast("I")[::47])) > 3


def review(page, name, heading, confirm):
    p = page.window
    repaint(p, click(p, button(p, name)))
    assert heading in labels(p), labels(p)
    assert button(p, confirm) == "picker-confirm"
    assert p.action(18) == IGNORE
    if confirm == "Hand off":
        assert any("32 recent messages (96 KiB)" in t for t in labels(p))
    else:
        assert not any("32 recent messages" in t for t in labels(p))
    if name == CUSTOM:
        assert "Custom profile. Sending is unavailable." in labels(p)
    result, args = click(p, "picker-confirm")
    assert result == "assign-provider" and bytes(args[7:]).decode() == name
    return args


@contextmanager
def refused(scene, window, reason):
    state, before = window.handover(), image(scene)
    try:
        yield
    except ValueError as error:
        assert reason in str(error), error
    else:
        raise AssertionError("expected refusal")
    assert state == window.handover() and before == image(scene)


def edit(w):
    w.send(14, 0, 0, 0, "Keep the other pane")
    w.send(29, 2)
    w.send(14, 0, 0, 0, "Private π\n漢字")
    w.send(14, 0, 0, 0, " redo")
    w.send(11, 2, 0, 0, "z")
    w.send(0, 1)
    assert w.anchor > w.focus


def handoff(root):
    scene = workspace(root, "handoff")
    original = store(scene, "messages", 62)
    with ExitStack() as stack:
        w = stack.enter_context(connect(scene))
        edit(w)
        assert w.action(72) == click(w, "settings") == ("harness", ())
        assert w.action(76) == ("limits", ())
        assert w.action(79) == ("new-project", (61, 62))
        opening = w.action(50)
        assert opening == click(w, "pane-2/model") and opening[0] == "picker"
        state, before = w.handover(), image(scene)
        page = stack.enter_context(closing(Picker(scene, opening[1])))
        p = page.window
        assert p.action(15) == p.action(50) == click(p, "picker-back") == BACK
        assert p.action(7) == click(p, "picker-reload") == ("picker-reload", ())
        for size in ((1420, 900), (480, 360), (320, 240)):
            draw(scene, p, *size)
            assert "Codex" in labels(p) and CUSTOM in labels(p)
            assert not {"Hidden", "Other", "OpenCode", "ChatGPT", "Brainshell"} & set(labels(p))
            review(page, CUSTOM, f"Hand off to {CUSTOM} on a new branch", "Hand off")
            draw(scene, p, *size)
            repaint(p, click(p, "picker-cancel"))
            review(page, "Codex", "Hand off to Codex on a new branch", "Hand off")
            repaint(p, p.action(15))
        assert before == image(scene) and state == w.handover()
        choice = review(page, "Codex", "Hand off to Codex on a new branch", "Hand off")
        with refused(scene, w, "failed"), patch("picker.Display", side_effect=ValueError("failed")):
            page.apply(state, choice)
        with refused(scene, w, "history"):
            page.apply(state[:-1], choice)
        replacement = stack.enter_context(closing(page.apply(state, choice)))
        new = replacement.window
        check_order(scene, 61, 63)
        assert new.active == 2
        copied = parse(store(scene, "messages", 63).decode()).rows
        assert [row[1:3] for row in copied] == [row[1:3] for row in parse(original.decode()).rows]
        assert "Found it. 漢字" in labels(new)
        assert new.editors() == w.editors().replace(b"1 62 0 2 ", b"1 63 0 2 ")
        assert (new.anchor, new.focus) == (w.anchor, w.focus)
        assert new.record()[1] == "Private π\n漢字".encode()
        new.send(11, 3, 0, 0, "z")
        assert new.record()[1].endswith(b" redo")
        new.send(11, 2, 0, 0, "z")
        with refused(scene, w, "changed"):
            page.apply(state, choice)
        assert store(scene, "messages", 62) == original
        tx, = read((scene.directory / "log.ktl").read_bytes()).transactions
        assert {"provider_choices", "threads", "provider_transfers", "panes", "messages"} <= {o.table for o in tx}
        assert b"Private" not in (scene.directory / "log.ktl").read_bytes()
        for name, heading, verb in ((CUSTOM, f"Hand off to {CUSTOM}", "Hand off"),
                                    ("Claude", "Return to Claude", "Done")):
            page = stack.enter_context(closing(Picker(scene, new.action(50)[1])))
            choice = review(page, name, heading, verb)
            state = new.handover()
            new = stack.enter_context(closing(page.apply(state, choice))).window
            assert new.handover() == state
            check_order(scene, 61, 63)
            assert parse(query(scene, "selection", "63").decode()).rows[0][3] == name
            assert store(scene, "messages", 62) == original
            if name == CUSTOM:
                blocked = subprocess.run([Path(__file__).parent / "build/store", scene.directory,
                                          "begin", "63", CUSTOM], input=b"no send",
                                         capture_output=True, timeout=10)
                assert blocked.returncode == 2 and b"compatible launcher" in blocked.stderr
            store(scene, "compact")
        with closing(Recovery(scene, root / "private", 1)) as recovery:
            recovery.save(new.editors())
            with connect(scene) as reopened:
                recovery.restore(reopened)
                assert reopened.editors() == new.editors()
        new.send(29, 1)
        new.send(11, 2, 0, 0, "z")
        assert new.record()[1] == b""


def stale(root):
    scene = workspace(root, "conflicts")
    with connect(scene) as w:
        edit(w)
        before = w.handover()
        opening = click(w, "pane-1/model")
        assert opening[0] == "picker" and opening[1][0] == 1
        assert opening != w.action(50)
        with closing(Picker(scene, opening[1])) as page:
            choice = review(page, CUSTOM, f"Use {CUSTOM}", "Done")
            query(scene, "update", CUSTOM, "1", data=b"=" + profile(CUSTOM, "claude"))
            with refused(scene, w, "changed elsewhere"):
                page.apply(before, choice)
            assert page.window.action(7) == ("picker-reload", ())
        with closing(Picker(scene, opening[1])) as page:
            choice = review(page, CUSTOM, f"Use {CUSTOM}", "Done")
            query(scene, "hide", CUSTOM, "2")
            with refused(scene, w, "changed elsewhere"):
                page.apply(before, choice)
        with closing(Picker(scene, opening[1])) as page:
            assert CUSTOM not in labels(page.window)
            choice = review(page, "Codex", "Use Codex", "Done")
            store(scene, "save-layout", 62, 61)
            with refused(scene, w, "Workspace changed"):
                page.apply(before, choice)
            store(scene, "save-layout", 61, 62)
            query(scene, "hide", "Claude", "0")
            with refused(scene, w, "changed elsewhere"):
                page.apply(before, choice)
        with closing(Picker(scene, w.action(50)[1])) as page:
            choice = review(page, "Codex", "Hand off to Codex on a new branch", "Hand off")
            store(scene, "message", 62, "picker-3", "assistant", data=b"later")
            with refused(scene, w, "changed elsewhere"):
                page.apply(before, choice)
        assert before == w.handover()
        with closing(Picker(scene, opening[1])) as page:
            choice = review(page, "Codex", "Use Codex", "Done")
            with closing(page.apply(before, choice)) as switched:
                check_order(scene, 61, 62)
                assert switched.window.active == 1
                assert switched.window.editors() == w.editors()
                assert switched.window.handover()[40:] == before[40:]
                assert "Codex default" in labels(switched.window)
                with closing(Picker(scene, switched.window.action(50)[1])) as empty:
                    assert any("No other supported" in t for t in labels(empty.window))
                    assert click(empty.window, "picker-back") == BACK
            with refused(scene, w, "changed elsewhere"):
                page.apply(before, choice)
            with refused(scene, w, "Thread changed"):
                Picker(scene, opening[1])
        with refused(scene, w, "writable"):
            Picker(Workspace(scene.directory), opening[1])
    with connect(Workspace(scene.directory)) as snapshot:
        assert snapshot.action(50) == ("pass", ())


def paging(root):
    scene = fixture(root, "paging")
    store(scene, "thread", 1, "Claude")
    store(scene, "save-layout", 61)
    names = [f"Team {i}" for i in range(62)] + ["W" * 48]
    query(scene, "import", data=b"=" + profile("Claude", "claude") + b"".join(map(profile, names)))
    with connect(scene) as w, closing(Picker(scene, w.action(50)[1])) as page:
        p = page.window
        draw(scene, p, 480, 360)
        seen = []
        for _ in range(64):
            seen.extend(name for name in labels(p) if name in names)
            if not any(n.key == "picker-next" for n in p.tree):
                break
            repaint(p, click(p, "picker-next"))
        assert seen == names
        draw(scene, p, 320, 240)
        if names[-1] not in labels(p):
            repaint(p, click(p, "picker-next"))
        choice = review(page, names[-1], f"Use {names[-1]}", "Done")
        draw(scene, p, 320, 240)
        repaint(p, click(p, "picker-cancel"))
        repaint(p, click(p, "picker-prev"))
        assert names[-1] not in labels(p)
        with closing(page.apply(w.handover(), choice)) as changed:
            assert changed.window.active == 1
            assert parse(query(scene, "selection", "61").decode()).rows[0][3] == names[-1]


def competing(root):
    scene = workspace(root, "race")
    with ExitStack() as stack:
        w = stack.enter_context(connect(scene))
        edit(w)
        state = w.handover()
        selections = []
        for name in (CUSTOM, "Codex"):
            page = stack.enter_context(closing(Picker(scene, w.action(50)[1])))
            args = review(page, name, f"Hand off to {name} on a new branch", "Hand off")
            selections.append((page, args))
        with ThreadPoolExecutor(max_workers=2) as worker:
            calls = [worker.submit(p.apply, state, args) for p, args in selections]
            successes = 0
            for call in calls:
                try:
                    with closing(call.result(timeout=30)) as changed:
                        successes += 1
                        assert changed.window.record()[1] == w.record()[1]
                except ValueError as error:
                    assert "changed elsewhere" in str(error), error
            assert successes == 1
        assert w.handover() == state
        check_order(scene, 61, 63)
        assert len(read((scene.directory / "log.ktl").read_bytes()).transactions) == 1
        assert not parse(store(scene, "messages", 64).decode()).rows


def unavailable(root):
    scene = workspace(root, "unavailable")
    store(scene, "thread", 1, "Claude", 61)
    store(scene, "save-layout", 61, 63)
    with connect(scene) as w:
        for slot in (1, 2):
            with closing(Picker(scene, click(w, f"pane-{slot}/model")[1])) as page:
                p = page.window
                assert any("idle local thread" in t for t in labels(p))
                assert not any(n.key.startswith("picker-option-") for n in p.tree)
                assert p.action(15) == BACK


if __name__ == "__main__":
    with tempfile.TemporaryDirectory(dir="/var/tmp") as folder:
        handoff(Path(folder))
        stale(Path(folder))
        paging(Path(folder))
        competing(Path(folder))
        unavailable(Path(folder))
    print("picker: handoff, retarget, return, drafts, undo, 64 profiles, stale choices, races and cancellation passed")
