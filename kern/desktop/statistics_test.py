"""Exercise the writable Usage view with synthetic imported KTB1 data."""
from contextlib import closing
import os
from pathlib import Path
import shutil
import tempfile

from catalog_test import click, paint
from host import HERE, Workspace, connect
from panes_test import fixture, image, store
from paint import FACES, Pango, PangoCairo, cairo
from usage import snapshot, usage_page

REF = HERE.parent / "statistics/reference"
NOW = 1710072900


def labels(w):
    return [n.text for n in w.tree if n.role == 2]


def redraw(w, key):
    assert click(w, key) == ("redraw", ())
    w.send(16, 0, *map(int, w.tree[0].rect[2:]))


def check_text(node, layout):
    # Pango rounds glyph advances independently from native measurements.
    size, weight = FACES[node.face]
    font = Pango.FontDescription()
    font.set_family("Liberation Mono" if node.face in (5, 6, 8) else "Inter")
    font.set_absolute_size(size * Pango.SCALE)
    font.set_weight(Pango.Weight.BOLD if weight >= 600 else Pango.Weight.MEDIUM
                    if weight >= 500 else Pango.Weight.NORMAL)
    layout.set_font_description(font)
    layout.set_text(node.text, -1)
    width, _ = layout.get_pixel_size()
    assert width <= node.rect[2], (node, width)


def check_frame(scene, w):
    assert w.tree[0].key == "usage"
    width, height = w.tree[0].rect[2:]
    surface = cairo.ImageSurface(cairo.FORMAT_ARGB32, 1, 1)
    layout = PangoCairo.create_layout(cairo.Context(surface))
    for node in w.tree:
        assert node.role != 5
        x, y, dx, dy = node.rect
        assert x >= 0 and y >= 0 and x + dx <= width and y + dy <= height, node
        if node.role == 2:
            assert dx > 0 and dy > 0, node
            if not node.clip:
                check_text(node, layout)
    assert w.action(15) == w.action(85) == click(w, "close") == ("back", ())
    assert w.action(1) == w.action(13) == w.action(18) == ("ignore", ())
    paint(scene, w)


def inspect_day(scene, size):
    with closing(usage_page(scene, 24, 0, now=NOW, zone="UTC")) as page:
        w = page.window
        w.send(16, 0, *size)
        check_frame(scene, w)
        assert {"131", "$1.137347", "13", "59", "31", "17", "24", "8", "5", "Unreported",
                "Default (2)", "6", "Lean (4)", "50000012"} <= set(labels(w))
        if size[1] >= 540:
            bars = [n for n in w.tree if n.key.startswith("tick-usage-")]
            assert len(bars) == 4 and bars[-1].rect[3] > bars[0].rect[3] > 0
        for section in (1, 2, 3):
            redraw(w, f"section-{section}")
            for span in (24, 7, 30, 90):
                assert click(w, f"range-{span}") == ("usage", (span, section))
            rows = []
            for _ in range(24):
                check_frame(scene, w)
                rows.extend(labels(w))
                if not any(n.key == "usage-next" for n in w.tree):
                    break
                redraw(w, "usage-next")
            else:
                raise AssertionError("end of usage table not reached")
            if section == 1:
                assert rows.index("claude") < rows.index("codex") < rows.index("cost only")
                assert {"90*", "$0.762346*", "Unknown", "Unreported", "$0.00",
                        "$0.000001", 'retired "π"'} <= set(rows), rows
            if section == 2:
                assert {'quoted "π\\', "Unknown model", "85", "$0.012346", "$0.00*"} <= set(rows)
            if section == 3:
                assert sum(n.key.startswith("tick-usage-") for n in w.tree) == 4
                assert {"No activity", "110", "$1.137347", "Unreported"} <= set(rows)
                assert "2024-03-09 13:00" in rows
                assert rows.index("2024-03-10 12:00") < rows.index("2024-03-10 11:00")
            if size[0] == 480:
                redraw(w, "usage-prev")
                assert any(n.key == "usage-next" for n in w.tree)


def ranges(scene):
    for span in (7, 30, 90):
        with closing(usage_page(scene, span, 3, now=NOW, zone="UTC")) as page:
            w = page.window
            assert next(n for n in w.tree if n.key == f"range-{span}").kind == 2
            assert "2024-03-10" in labels(w)
            check_frame(scene, w)
    for span, now, zone, expected in (
        (30, 1500000000, "UTC", {"No replies in this range."}),
        (7, 1600000000, "UTC", {"1000000008064", "$1000000.00", "Unknown"}),
        (24, 1730646000, "America/Los_Angeles", {"42", "Unreported", "Unknown", "Lean (0)"}),
    ):
        with closing(usage_page(scene, span, 0, now=now, zone=zone)) as page:
            w = page.window
            w.send(16, 0, 480, 360)
            assert expected <= set(labels(w)), labels(w)
            check_frame(scene, w)
            if span == 7:
                redraw(w, "section-2")
                assert "1 to 3 of 256" in labels(w)
                w.send(16, 0, 1440, 900)
                check_frame(scene, w)
                for _ in range(16):
                    redraw(w, "usage-next")
                assert "241 to 255 of 256" in labels(w)
                redraw(w, "usage-next")
                assert "256 to 256 of 256" in labels(w)
                w.send(16, 0, 480, 360)
                check_frame(scene, w)


def isolation(root):
    scene = fixture(root, "workspace")
    with connect(scene) as w:
        w.send(14, 0, 0, 0, "Private draft 漢字")
        w.send(14, 0, 0, 0, "!")
        w.send(0, 1)
        before = w.handover()
        assert click(w, "usage") == w.action(85) == ("usage", (30, 0))
        with closing(usage_page(scene, 30, 0, now=NOW, zone="UTC")) as page:
            assert "Private" not in "".join(labels(page.window))
            assert page.window.action(15) == ("back", ())
        assert w.handover() == before
        w.send(11, 2, 0, 0, "z")
        assert w.record()[1].decode() == "Private draft 漢字"
        w.send(11, 3, 0, 0, "z")
        assert w.record()[1].decode() == "Private draft 漢字!"
        w.send(16, 0, 480, 360)
        assert click(w, "usage") == w.action(85)
    store(scene, "save-layout", 11)
    with connect(scene) as w:
        w.send(16, 0, 480, 360)
        assert click(w, "usage") == ("usage", (30, 0))
    with connect("chat-black") as w:
        assert w.action(85) == ("pass", ()) and all(n.key != "usage" for n in w.tree)


def main():
    with tempfile.TemporaryDirectory(dir=os.environ.get("TMPDIR", "/var/tmp")) as folder:
        root = Path(folder)
        scene = Workspace(shutil.copytree(REF / "store", root / "tables"), editable=True)
        before = image(scene)
        for size in ((480, 360), (1440, 900)):
            inspect_day(scene, size)
        ranges(scene)
        for bad, span, now in ((Workspace(scene.directory), 30, NOW), (scene, 2, NOW), (scene, 24, -1)):
            try:
                snapshot(bad, span, now=now)
                raise AssertionError("invalid usage request succeeded")
            except ValueError:
                pass
        assert image(scene) == before
        isolation(root)
    print("usage: native ranges, rankings, timeline, first context, 480 and wide frames, draft and undo passed")


if __name__ == "__main__":
    main()
