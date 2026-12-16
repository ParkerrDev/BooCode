"""Exercise the writable Usage view with synthetic imported KTB1 data."""
from contextlib import closing
import os
from pathlib import Path
import shutil
import sys
import tempfile
from unittest.mock import patch

from catalog_test import click, paint
from host import Display, HERE, Workspace, connect, scene_file
from panes_test import fixture, image, store
from paint import FACES, Pango, PangoCairo, cairo
from usage import snapshot, usage_page

REF = HERE.parent / "statistics/reference"
NOW = 1710072900
sys.path.insert(0, str(REF.parent))
from forms import source, storage, table
from page_test import compare_page, share_label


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


def figure(value, cost, partial):
    if value is None:
        return "Unreported" if cost else "Unknown"
    label = str(value)
    if cost:
        dollars, micros = divmod(value, 1000000)
        cents = f"{micros:06d}".rstrip("0").ljust(2, "0")
        label = f"${dollars}.{cents}"
    return label + ("*" if partial else "")


def provider_page(w, rows, total):
    # Read each provider's own labels in tree order, including empty share
    # slots. Check their placement as well as the exact text.
    names = [n for n in w.tree if n.role == 2 and n.clip]
    assert names
    first = next(i for i, row in enumerate(rows) if row[0] == names[0].text)
    wide = "Token share" in labels(w)
    assert wide == ("Cost share" in labels(w)) == (w.tree[0].rect[2] >= 752)
    for rank, name in enumerate(names, first):
        provider, _, replies, tokens, cost, unpriced, unreported = rows[rank]
        assert provider == name.text
        group = w.tree[name.parent].parent
        start, height = w.tree[group].rect[1::2]
        cells = [n for n in w.tree if n.role == 2 and start <= n.rect[1] < start + height]
        expected = [str(rank + 1), provider, str(replies)]
        for money, value, whole, partial in ((False, tokens, total[-3], unreported),
                                              (True, cost, total[-2], unpriced)):
            expected.append(figure(value, money, partial))
            percent = share_label(value, whole)
            if percent:
                expected.append(percent)
        assert [n.text for n in cells] == expected, (provider, [n.text for n in cells], expected)
        for i, cell in enumerate(cells):
            if cell.text.endswith("%"):
                x, y, dx, dy = cell.rect
                ax, ay, aw, ah = cells[i-1].rect
                if wide:
                    assert x >= ax + aw and abs(y + dy/2 - ay - ah/2) <= 1
                else:
                    assert y >= ay + ah and abs(x + dx - ax - aw) <= 1
    return first, first + len(names)


def provider_ranges(scene):
    for span, case in ((24, "day"), (7, "week"), (30, "month"), (90, "quarter"), (7, "limits")):
        now = 1600000000 if case == "limits" else NOW
        data = snapshot(scene, span, now=now, zone="UTC")
        report = compare_page((REF / f"{case}.out").read_bytes(), data)
        rows, total = report["by_provider"], report["usage"][0]
        with closing(usage_page(scene, span, 1, now=now, zone="UTC")) as page:
            w = page.window
            for width, height in ((480, 360), (1440, 900)):
                w.send(16, 0, width, height)
                redraw(w, "section-1")
                start = 0
                for _ in range(64):
                    first, end = provider_page(w, rows, total)
                    assert first == start and end > start
                    if end == len(rows):
                        assert not any(n.key == "usage-next" for n in w.tree)
                        break
                    redraw(w, "usage-next")
                    start = end
                else:
                    raise AssertionError("provider paging failed")
                check_frame(scene, w)
                if start:
                    redraw(w, "usage-prev")
                    first, end = provider_page(w, rows, total)
                    assert end == start
                    for new_width in (751, 752, 480):
                        w.send(16, 0, new_width, height)
                        a, b = provider_page(w, rows, total)
                        assert a <= first < b
                        first = a
                        check_frame(scene, w)


def ranking_caps(root):
    # Make the 65th name dwarf the first 64. The final model of g63
    # falls past the 256-model cap but still belongs in both totals.
    scene = Workspace(shutil.copytree(REF / "store", root / "caps"), editable=True)
    path = scene.directory / "reply_usage.ktb"
    usage = storage.decode(path.read_bytes())
    records = []
    for row in usage.rows:
        if row[4] == 1600000000:
            value = 10**12 if row[3] == "g64" else 1
            records.append((*row[:5], value, 0, 0, 0, 0, value))
    path.write_bytes(storage.encode(table.Table(usage.columns, tuple(records))))
    data, _ = source.parse(snapshot(scene, 7, now=1600000000, zone="UTC").decode())
    rows = data["by_provider"].value.rows
    total, = data["usage"].value.rows
    assert len(rows) == 64 and len(data["by_model"].value.rows) == 256
    assert total[-3:] == (257, 257, None)
    assert rows[0][0] == "g00" and rows[-1][0] == "g63"
    with closing(usage_page(scene, 7, 1, now=1600000000, zone="UTC")) as page:
        w = page.window
        w.send(16, 0, 480, 360)
        assert provider_page(w, rows, total)[0] == 0
        assert labels(w).count("1.9%") == 2
        w.send(16, 0, 1440, 900)
        for _ in range(3):
            redraw(w, "usage-next")
        assert provider_page(w, rows, total)[1] == 64
        check_frame(scene, w)


def exact_shares(scene):
    # Synthetic pages hit the arithmetic bounds without allocating the
    # quarter-million source rows already exercised by statistics/check.
    report = snapshot(scene, 7, now=NOW, zone="UTC").decode()
    assets, _ = source.parse(report)
    high = 4 * 262144 * 10**12
    price = 4294967295999999

    def measured(values):
        return None if all(v is None for v in values) else sum(v or 0 for v in values)

    for tokens, costs in (
        ((high - 1, 1), (price - 1, 1)),
        ((high * 999 // 1000, high // 1000), (1999, 1)),
        ((high * 999 // 1000 + 1, high // 1000 - 1), (999, 1)),
        ((high * 13 // 16 - 1, high * 3 // 16 + 1), (3, 13)),
        ((13, 3), (15, 1)),
        ((0, None), (None, 0)),
        ((None, None), (None, None)),
        ((1, 0), (None, 1)),
    ):
        total = (*assets["usage"].value.rows[0][:-3], measured(tokens), measured(costs), None)
        # The desktop reader needs quoted labels, without shorthand cells.
        rows = tuple((f"Provider {i}", None, 2, t, c, 1, 1)
                     for i, (t, c) in enumerate(zip(tokens, costs, strict=True)))
        report_rows = report
        for key, cells in (("usage", (total,)), ("by_provider", rows)):
            prefix = f"table {key} {{\n"
            start = report_rows.index(prefix) + len(prefix)
            stop = report_rows.index("\n}", start)
            body = table.encode(table.Table(assets[key].value.columns, cells))
            report_rows = report_rows[:start] + body + report_rows[stop:]
        data = (HERE / "catalog.kn").read_bytes() + b"table usage_view {\ntab\n1\n}\n"
        with closing(Display(scene, page=data + report_rows.encode())) as page:
            for width in (480, 1440):
                page.window.send(16, 0, width, 360)
                assert provider_page(page.window, rows, total) == (0, 2)
                check_frame(scene, page.window)


def isolation(root):
    scene = fixture(root, "workspace")
    with connect(scene) as w:
        w.send(14, 0, 0, 0, "Private draft 漢字")
        w.send(14, 0, 0, 0, "!")
        w.send(0, 1)
        before = w.handover()
        assert click(w, "usage") == w.action(85) == ("usage", (30, 0))
        with closing(usage_page(scene, 30, 0, now=NOW, zone="UTC")) as page:
            redraw(page.window, "section-1")
            page.window.send(16, 0, 480, 360)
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


def transport(scene):
    report = snapshot(scene, 24, now=NOW, zone="UTC")
    layout = (HERE / "workspace.kn").read_bytes() + (HERE / "catalog.kn").read_bytes()
    with patch("usage.Display", scene_file_adapter):
        for tab in range(4):
            with usage_page(scene, 24, tab, now=NOW, zone="UTC") as (path, handles):
                header = f"table usage_view {{\ntab\n{tab}\n}}\n".encode()
                assert path.read_bytes() == layout + header + report
                assert len(handles) == 1
        for tab in (-1, 4, True, "snapshot"):
            try:
                with usage_page(scene, 24, tab, now=NOW, zone="UTC"):
                    raise AssertionError("invalid tab accepted")
            except ValueError:
                pass


def scene_file_adapter(scene, *, page):
    return scene_file(scene, page)


def main():
    with tempfile.TemporaryDirectory(dir=os.environ.get("TMPDIR", "/var/tmp")) as folder:
        root = Path(folder)
        scene = Workspace(shutil.copytree(REF / "store", root / "tables"), editable=True)
        before = image(scene)
        transport(scene)
        with closing(usage_page(scene, 24, 0, zone="UTC")) as live:
            assert live.window.tree[0].key == "usage"
        provider_ranges(scene)
        ranking_caps(root)
        exact_shares(scene)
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
    print("usage: full-range provider shares, exact totals, paging, timeline, first context, resize, draft and undo passed")


if __name__ == "__main__":
    main()
