"""Exercise the real desktop protocol offscreen. Only this test can approve a review."""
from contextlib import closing
import os
from pathlib import Path
import tempfile

from catalog_test import click, paint
from host import HERE, connect
from limits import limits_page, unavailable
from paint import PangoCairo, cairo
from panes_test import fixture, image
from statistics_test import check_text, frame_fonts, labels, redraw

EMPTY = b"""table limit_accounts {
kind name enabled signed_in plan status credits expires
}
table limit_windows {
owner label used minutes reset credit
}
"""


REF = HERE.parent / "limits/reference"
NOW = 1893456000
IGNORE = ("ignore", ())
DRAW = ("redraw", ())
BACK = ("back", ())


def repaint(w, response):
    assert response == DRAW, response
    w.send(16, 0, *map(int, w.tree[0].rect[2:]))


def frame(scene, w):
    assert w.tree[0].key in ("limits", "limits-add")
    assert sum(n.role == 5 for n in w.tree) == int(w.tree[0].key == "limits-add")
    width, height = w.tree[0].rect[2:]
    surface = cairo.ImageSurface(cairo.FORMAT_ARGB32, 1, 1)
    layout = PangoCairo.create_layout(cairo.Context(surface))
    fonts = frame_fonts(w)
    for i, node in enumerate(w.tree):
        x, y, dx, dy = node.rect
        assert x >= 0 and y >= 0 and x + dx <= width and y + dy <= height, node
        if node.role == 2 and not node.clip and not node.wrap:
            check_text(node, layout, fonts[i])
    paint(scene, w)


def has(w, key):
    return any(n.key == key for n in w.tree)


def fixture_page(scene, size):
    with closing(limits_page(scene, REF / "sample.kn", now=NOW)) as page:
        w = page.window
        w.send(16, 0, *size)
        frame(scene, w)
        assert w.action(85) == w.action(72) == w.action(1) == IGNORE
        assert click(w, "close") == w.action(76) == w.action(15) == BACK
        assert w.action(7) == ("limits", ())
        # Pool order, all members and credit shares from Rust, including a hidden account.
        rust = (REF / "limits.out").read_text().splitlines()
        summary = labels(w)
        assert summary.index("Codex · 5h") < summary.index("Codex · Weekly")
        for j in (0, 3):
            label, left, speed, best = rust[j].split("|")
            assert {"Codex · " + label, left, speed, "Best " + best} <= set(summary)
        for member, j in ((1, 1), (3, 2), (2, 4), (4, 5)):
            name, left, even, speed, reset, restore, credits = rust[j].split("|")
            assert "Reset " + reset in summary
            redraw(w, f"limits-member-{member}")
            frame(scene, w)
            facts = labels(w)
            assert {name, left + " left", even, speed, credits, "Pro Lite"} <= set(facts)
            assert any(s.endswith(" · in " + reset) for s in facts)
            assert has(w, "limits-use-reset") == bool(restore)
            if restore:
                assert restore in facts and "Reported hidden" in facts
            repaint(w, w.action(15))
        redraw(w, "limits-accounts")
        frame(scene, w)
        assert {"Main", "Hydronautica", "Third", "Codex", "Snapshot · enabled",
                "Snapshot · hidden", "Signed out"} <= set(labels(w))
        redraw(w, "limits-linked-3")
        frame(scene, w)
        assert {"Signed out", "Reset credits unknown", "Sign-in is unavailable here."} <= set(labels(w))
        assert not has(w, "limits-use-reset")
        redraw(w, "limits-back")
        redraw(w, "limits-windows")
        assert labels(w) == summary
        reset_flow(scene, w, size)


class FakeBackend:
    def __init__(self):
        self.offer = None
        self.redeemed = []

    def review(self, w):
        name, args = click(w, "limits-use-reset")
        assert name == "limit-review" and args[0] == 2
        self.offer = args
        return args[1]

    def confirm(self, w):
        name, args = click(w, "limits-use-credit")
        assert name == "limit-confirm" and args == self.offer
        self.offer = None
        self.redeemed.append(args)
        return args[1]


def reset_flow(scene, w, size):
    redraw(w, "limits-member-4")
    name, args = click(w, "limits-use-reset")
    assert name == "limit-review"
    repaint(w, unavailable(w, *args))
    assert "Reset credits are unavailable here. Nothing changed." in labels(w)
    assert not has(w, "limits-use-credit")
    fake = FakeBackend()
    old = fake.review(w)
    w.send(16, 0, *size)
    assert has(w, "limits-dialog") and not has(w, "limits-use-credit")
    assert w.action(18) == w.action(7) == IGNORE
    repaint(w, w.action(15))
    assert w.action(77, old, 1) == IGNORE
    request = fake.review(w)
    assert w.action(77, old, 1) == w.action(77, request, 12) == IGNORE
    repaint(w, w.action(77, request, 1))
    frame(scene, w)
    assert "Use a reset credit?" in labels(w) and has(w, "limits-use-credit")
    assert not has(w, "limits-member-1") and w.action(77, request, 1) == IGNORE
    redraw(w, "limits-cancel")
    assert not fake.redeemed and w.action(77, request, 1) == IGNORE
    for result, text in ((3, "Nothing to reset right now."), (4, "No reset credit left."),
                         (5, "That credit was already redeemed."),
                         (6, "This account does not offer reset credits."),
                         (7, "Could not use the reset credit.")):
        repaint(w, w.action(77, fake.review(w), result))
        assert text in labels(w)
    for code in (17, 12):
        repaint(w, w.action(77, fake.review(w), 1))
        current = fake.confirm(w)
        assert click(w, "limits-use-credit") == IGNORE
        w.send(16, 0, *size)
        assert "Using reset credit…" in labels(w) and w.action(15) == IGNORE
        assert w.action(77, current, 1) == IGNORE
        repaint(w, w.action(77, current, code))
        assert w.action(77, current, 12) == IGNORE
        if code == 17:
            assert "Could not use the reset credit." in labels(w)
    assert len(fake.redeemed) == 2 and not has(w, "limits-use-reset")
    assert "Reset applied. Your windows have cleared." in labels(w)


def supply(path, accounts, windows):
    path.write_text(EMPTY.decode().replace("expires\n", "expires\n" + accounts + "\n")
                    .replace("credit\n", "credit\n" + windows + "\n"))
    return path


def timing(scene, path):
    a = '0 "Alpha" 1 1 ~ "Current" 1 1893456001'
    b = '0 "Beta" 0 1 ~ "Stale" 0 ~'
    rows = ('1 "Unknown" 0 ~ ~ 0\n1 "Short" 55 10 1893456300 0\n'
            '2 "Short" 45 ~ 1893456001 0\n1 "Long" 30 1440 1893542400 0')
    with closing(limits_page(scene, supply(path, a + "\n" + b, rows), now=NOW)) as page:
        w = page.window
        s = labels(w)
        assert s.index("Codex · Short") < s.index("Codex · Long") < s.index("Codex · Unknown")
        assert {"On pace", "Pace unknown", "50% left", "Best +28%", "Reset 1m"} <= set(s)
        assert has(w, "tick-even-2") and not has(w, "tick-even-3")
        redraw(w, "limits-member-2")
        assert {"On pace", "50% left by now", "1 reset credit banked · next expires in 1m",
                "Jan 1, 00:05 UTC · in 5m"} <= set(labels(w))
        for seconds, pace in ((-6, "Ahead of pace"), (60, "On pace"), (66, "Under pace")):
            repaint(w, w.action(78, NOW + seconds))
            assert pace in labels(w)
        repaint(w, w.action(78, NOW + 300))
        assert {"0% left by now", "1 reset credit banked", "Jan 1, 00:05 UTC"} <= set(labels(w))
        redraw(w, "limits-back")
        redraw(w, "limits-member-1")
        assert "Unknown" in labels(w) and "Restores" not in labels(w)


def bounded(scene, path):
    accounts = '\n'.join(f'0 "A{i}" 1 1 ~ "Current" ~ ~' for i in range(32))
    windows = '\n'.join(f'{i} "W{j}" 10 {j} ~ 0' for i in range(1, 33) for j in range(9, 1, -1))
    with closing(limits_page(scene, supply(path, accounts, windows), now=NOW)) as page:
        w = page.window
        w.send(16, 0, 480, 360)
        first = labels(w)
        assert "Codex · W2" in first
        redraw(w, "limits-next")
        redraw(w, "limits-prev")
        assert labels(w) == first
        seen = []
        for _ in range(100):
            seen.extend(n.key for n in w.tree if n.key.startswith("limits-member-"))
            if not has(w, "limits-next"):
                break
            redraw(w, "limits-next")
        assert len(seen) == len(set(seen)) == 256
        frame(scene, w)
        redraw(w, "limits-accounts")
        assert "A0" in labels(w)
        redraw(w, "limits-next")
        assert "A0" not in labels(w)
    accounts = '0 "A" 0 1 ~ "Stale" ~ ~\n1 "A" 1 1 ~ "Current" ~ ~\n2 "B" 1 1 ~ "Current" ~ ~'
    accounts += ''.join(f'\n1 "Other{i}" 1 1 ~ "Current" ~ ~' for i in range(17))
    windows = '2 "duplicate" 50 60 ~ 0\n3 "codex" 50 60 ~ 0\n4 "credit" 20 ~ ~ 1\n4 "empty" ~ ~ ~ 0'
    windows += ''.join(f'\n{i} "Once" 70 60 1893456001 0' for i in range(4, 21))
    with closing(limits_page(scene, supply(path, accounts, windows), now=NOW)) as page:
        w = page.window
        w.send(16, 0, 960, 1800)
        assert [s for s in labels(w) if " · " in s and s.endswith("Once")] == [
            f"Other{i} · Once" for i in range(16)]
        assert not any(s.endswith(("duplicate", "codex", "credit", "empty")) for s in labels(w))
        assert labels(w).count("Pace unknown") == 16


def isolation(root, path):
    scene = fixture(root, "source")
    before = image(scene)
    with connect(scene) as w:
        w.send(14, 0, 0, 0, "private text")
        w.send(14, 0, 0, 0, "!")
        w.send(0, 1)
        saved = w.handover()
        assert w.action(76) == ("limits", ())
        assert w.action(85) == ("usage", (30, 0)) and w.action(72) == ("harness", ())
        with closing(limits_page(scene)) as empty:
            e = empty.window
            e.send(16, 0, 480, 360)
            frame(scene, e)
            assert "No limits feed. Remaining usage is unknown." in labels(e)
            assert not any("%" in s or "private" in s for s in labels(e))
            assert e.action(78, NOW) == IGNORE
        data = (REF / "sample.kn").read_bytes()
        for bad in (b"", b"x"*262145, data[:-3], data.replace(b"33 300", b"101 300"),
                    data.replace(b"33 300", b"33 0"), data.replace(b'1 "Weekly"', b'7 "Weekly"'),
                    data + b"table activation {\nthread\n1\n}", data.replace(b"Main", b"Third")):
            path.write_bytes(bad)
            try:
                with closing(limits_page(scene, path)):
                    raise AssertionError("accepted invalid limits data")
            except ValueError:
                pass
        assert w.handover() == saved
        w.send(11, 2, 0, 0, "z")
        assert w.record()[1] == b"private text"
        w.send(11, 3, 0, 0, "z")
        assert w.record()[1] == b"private text!"
    assert before == image(scene)
    with connect("chat-black") as w:
        assert w.action(76) == ("pass", ())


if __name__ == "__main__":
    with tempfile.TemporaryDirectory(dir=os.environ.get("TMPDIR", "/var/tmp")) as folder:
        root = Path(folder)
        scene = fixture(root, "profiles")
        path = root / "snapshot.kn"
        for size in ((480, 360), (1420, 900)):
            fixture_page(scene, size)
        timing(scene, path)
        bounded(scene, path)
        isolation(root, path)
    print("limits: Rust pools, account cards, clocks, offline review, paging, errors and isolation passed")
