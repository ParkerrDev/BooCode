"""Headless launch choice and caption checks against Rust's saved reply fixture."""
from contextlib import closing
from pathlib import Path
import shutil
import sys
import tempfile
from unittest.mock import patch

import cairo

from harness import Harness
from host import Workspace, connect
from paint import Painter, PangoCairo
from panes_test import ORIGINAL, click, fixture, image, point, store
from forms.log import read
from forms.storage import encode
from forms.table import Table

sys.path.append(str(Path(__file__).resolve().parents[1] / "store"))
from workspace_fixture import empty_conversations


def sample(root, name, *threads):
    scene = fixture(root, name)
    empty_conversations(scene.directory)
    for path in (ORIGINAL.parent / "harness").glob("*.ktb"):
        shutil.copyfile(path, scene.directory / path.name)
    store(scene, "save-layout", *threads)
    return scene


def draw(scene, w):
    width, height = w.tree[0].rect[2:]
    surface = cairo.ImageSurface(cairo.FORMAT_ARGB32, int(width), int(height))
    painter = Painter(scene)
    render = PangoCairo.show_layout

    def show(ctx, layout):
        text = layout.get_text()
        if w.tree[0].key == "harness-settings" or text.startswith(("Use P3 Code", "Use Harness")):
            assert not layout.is_ellipsized(), (text, width, height)
        render(ctx, layout)

    with patch.object(PangoCairo, "show_layout", show):
        painter.draw(cairo.Context(surface), w)
    assert len(set(surface.get_data().cast("I")[::37])) > 4
    return painter


def text(w, key):
    return next(n.text for n in w.tree if n.parent >= 0 and w.tree[n.parent].key == key and n.text)


def selected(w):
    return [n.key for n in w.tree if n.key.startswith("harness-") and n.kind == 2 and n.key != "harness-back"]


def refuse(target, w, args, reason):
    before, editors = image(target.scene), w.editors()
    try:
        with closing(target.apply(w.handover(), args)):
            raise AssertionError("unexpected launch change")
    except ValueError as error:
        assert reason in str(error), error
    assert image(target.scene) == before and w.editors() == editors


def settings(root):
    scene = sample(root, "choose", 1, 2)
    target = Harness(scene)
    with connect(scene) as w, closing(target.page()) as page:
        assert w.action(72) == click(w, "settings") == click(w, "providers") == ("harness", ())
        assert click(w, "pane-2/providers") == ("harness", ())
        w.send(14, 0, 0, 0, "unsent 漢字")
        w.send(0, 1)
        before = w.editors()
        p = page.window
        assert p.action(15) == p.action(72) == click(p, "harness-back") == ("back", ())
        assert p.action(7) == ("harness", ())
        assert selected(p) == ["harness-codex-lean", "harness-claude-default"]
        for width, height in ((1420, 900), (480, 360), (320, 240)):
            p.send(16, 0, width, height)
            painter = draw(scene, p)
            for name in ("codex", "claude"):
                for flag, mode in enumerate(("default", "lean")):
                    key = f"harness-{name}-{mode}"
                    assert text(p, key) == ("Harness default", "P3 Code lean")[flag]
                    assert painter.pointer_event(p, *point(p, key))[0] == 13
                    assert click(p, key) == ("set-harness", (2 if name == "codex" else 1,
                                                             int(name == "codex"), flag))
            assert click(p, "harness-codex-default") == p.action(8)
            assert click(p, "harness-claude-lean") == p.action(9)
        change = p.action(9)[1]
        with closing(target.apply(w.handover(), change)) as replaced:
            new = replaced.window
            assert new.editors() == before
            assert text(new, "harness-switch-1") == "Use Harness default"
            new.send(11, 2, 0, 0, "z")
            assert new.record()[1] == b""
        refuse(target, w, change, "changed elsewhere")
        for invalid in [(1,), (0, 0, 1), (1, -1, 0), (2, 1, 0, 0, 3, 0)]:
            refuse(target, w, invalid, "Invalid")
    store(scene, "compact")
    with closing(target.page()) as page:
        assert selected(page.window) == ["harness-codex-lean", "harness-claude-lean"]
    with connect(scene) as w:
        assert text(w, "first-request-4") == "First request · 100000000 tokens · Harness default"
        assert text(w, "harness-switch-4") == "Use Harness default"
        w.send(16, 0, 650, 700)
        assert click(w, "settings-bar") == ("harness", ())


def replies(root):
    scene = sample(root, "replies", 1, 2)
    target = Harness(scene)
    with connect(scene) as w:
        painter = draw(scene, w)
        assert text(w, "first-request-1") == "First request · 0 tokens · P3 Code lean"
        assert text(w, "first-request-3") == "First request · 42 tokens · Harness default"
        assert text(w, "first-request-7") == "First request · 99 tokens · Harness default"
        assert not any(n.key in ("first-request-2", "harness-switch-2") for n in w.tree)
        assert text(w, "harness-switch-1") == "Use P3 Code lean"
        assert text(w, "harness-switch-3") == "Use Harness default"
        assert click(w, "harness-switch-1") == ("set-harness", (1, 0, 1, 1, 1, 1))
        assert click(w, "harness-switch-7") == ("set-harness", (1, 0, 1, 1, 7, 0))
        assert painter.pointer_event(w, *point(w, "harness-switch-3"))[0] == 13
        name, args = click(w, "harness-switch-3")
        assert (name, args) == ("set-harness", (2, 1, 0, 2, 3, 0))
        with closing(target.apply(w.handover(), args)) as changed:
            assert text(changed.window, "harness-switch-3") == "Use P3 Code lean"
            assert text(changed.window, "first-request-3") == text(w, "first-request-3")
        refuse(target, w, args, "changed elsewhere")
        stale = click(w, "harness-switch-1")[1]
        store(scene, "edit", 1, 1, data=b"new revision")
        refuse(target, w, stale, "changed on another client")
        refuse(target, w, (1, 0, 1, 1, 3, 0), "different pane")
        refuse(target, w, (1, 0, 1, 1, 2, 0), "no measurement")
    with connect(scene) as w:
        assert click(w, "harness-switch-1") == ("set-harness", (1, 0, 1, 1, 1, 2))
    assert {op.table for op in read((scene.directory / "log.ktl").read_bytes()).transactions[1]} == {"harness_modes"}


def limits(root):
    scene = sample(root, "disabled", 3, 4)
    with connect(scene) as w:
        assert text(w, "first-request-5") == "First request · 0 tokens · Harness default"
        assert text(w, "first-request-6") == "First request · 17 tokens · P3 Code lean"
        assert not any(n.key.startswith("harness-switch-") for n in w.tree)
    plain = Workspace(scene.directory)
    with connect(plain) as w:
        assert not any(n.key.startswith(("first-request-", "harness-switch-")) for n in w.tree)
        assert w.action(72) == ("pass", ())
    try:
        Harness(plain)
        raise AssertionError("read-only snapshot accepted settings")
    except ValueError as error:
        assert "writable" in str(error)
    store(scene, "save-layout", 1)
    disabled = Table(("rowid", "name"), ((1, "Claude"),))
    (scene.directory / "disabled.ktb").write_bytes(encode(disabled))
    with connect(scene) as w:
        assert text(w, "first-request-1") == "First request · 0 tokens · P3 Code lean"
        assert not any(n.key.startswith("harness-switch-") for n in w.tree)


def long_history(root):
    scene = sample(root, "history", 1)
    messages = tuple((i, 1, "assistant", f"reply {i}", None) for i in range(1, 65))
    views = {"messages": Table(("id", "thread", "role", "body", "source"), messages),
             "reply_context": Table(("message", "tokens", "lean"), ((1, 0, 0), (64, 1, 1)))}
    for name, table in views.items():
        (scene.directory / f"{name}.ktb").write_bytes(encode(table))
    with connect(scene) as w:
        assert text(w, "first-request-64") == "First request · 1 token · P3 Code lean"
        assert click(w, "harness-switch-64") == ("set-harness", (1, 0, 1, 1, 64, 0))
        assert not any(n.key == "first-request-1" for n in w.tree)
        w.send(16, 0, 480, 360)
        assert click(w, "harness-switch-64") == ("set-harness", (1, 0, 1, 1, 64, 0))


if __name__ == "__main__":
    with tempfile.TemporaryDirectory() as work:
        root = Path(work)
        settings(root)
        replies(root)
        limits(root)
        long_history(root)
    print("desktop harness: saved captions, settings, stale actions, drafts, restart and snapshots passed")
