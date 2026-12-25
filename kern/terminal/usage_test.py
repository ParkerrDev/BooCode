"""Replay desktop Usage references through the compiled terminal and real adapter."""
from contextlib import contextmanager
from hashlib import sha256
from pathlib import Path
import os
import shutil
import subprocess
import sys
from tempfile import TemporaryDirectory
from unittest.mock import patch

from build import change, program

from catalog_test import visible
from compare import B, DOWN, END, HERE, HOME, LEFT, PAGE_DOWN, PAGE_UP, QUIT, RIGHT, TAB, UP, frame
import delivery_test as d
from editor_test import BEGIN, END as FINISH, SHIFT_LEFT, HIGHLIGHT, image, saved, terminal
from launch_test import ENTER, ESC, RELOAD, replace
from providers_test import MENU, setup_cli, no_tickets
from pty_test import window

sys.path.insert(0, str(HERE.parent / "statistics"))
from page_test import compare_page, share_label

OPEN = B + b"s"
REF = HERE.parent / "statistics/reference"
RANGES = {"day": (b"1", 24), "week": (b"2", 7), "month": (b"3", 30), "quarter": (b"4", 90)}
NOW = 1710072900


def fixture(root, name):
    store, private = d.fixture(root, name)
    for p in (REF / "store").glob("*.ktb"):
        shutil.copyfile(p, store / p.name)
    return store, private


def snapshot(store):
    return {p.name: sha256(p.read_bytes()).digest() for p in store.iterdir()
            if p.suffix in (".ktb", ".ktl")}


@contextmanager
def fixed_report(store, private=None):
    # Compile outside the timed loop. Both frontends use the same statistics binary.
    with TemporaryDirectory() as directory:
        root = Path(directory)
        for binary in d.BIN.iterdir():
            if binary.name not in ("terminal", "terminal.arm"):
                (root / binary.name).symlink_to(binary)
        source = root / "fixed.kn"
        source.write_text(change(program(), 'put(rw_spec,n,"now")', f'put(rw_spec,n,"{NOW}")'))
        target = root / "terminal"
        subprocess.run([os.environ["KERN"], "--json", "build", source, "--include",
                        os.environ["KERN_TREE"], "--io", "--files", "--spawn", "-o", target], check=True)
        with drive(store, private, task=target) as send:
            yield send


@contextmanager
def drive(store, private=None, task=None):
    output = []
    with patch.object(terminal, "TASK", task or d.BIN / "terminal"), \
            patch.object(terminal, "write", output.append), \
            terminal.launch(private, "0", [store]) as proc:
        def send(keys=b"", width=120, height=22):
            terminal.exchange(proc, (width, height), keys or b"", expired=keys is None)
            raw = output.pop()
            if not raw:
                return {}
            result = frame(HIGHLIGHT.sub(rb"\1", raw))
            assert all(x < width and y < height for x, y in result)
            return result
        yield send
        send(QUIT)


def proxy(root, code):
    root.mkdir()
    for p in d.BIN.iterdir():
        if p.name != "statistics":
            (root / p.name).symlink_to(p)
    helper = root / "statistics"
    helper.write_text("#!/usr/bin/python3 -I\nimport os, sys\nfrom pathlib import Path\n"+code)
    helper.chmod(0o700)
    return root / "terminal"


def money(value):
    return f"${value//1000000}.{value%1000000:06}"


def amount(value, partial=0, cost=False, whole=None):
    if value is None:
        return "Unknown"
    text = money(value) if cost else str(value)
    text += "*" if partial else ""
    return text + ("  " + share_label(value, whole) if whole else "")


def label(s):
    return "".join(" " if ord(c) < 32 else c for c in (s or "Unnamed"))


def trend(points, width):
    cells = min(width-11, len(points))
    peak = max(p[2] or 0 for p in points)
    chart = "Tokens   "
    for i in range(cells):
        bucket = points[i*len(points)//cells:(i+1)*len(points)//cells]
        high = max((p[2] for p in bucket if p[2] is not None), default=None)
        if not any(p[1] for p in bucket):
            chart += "·"
        elif high is None:
            chart += "?"
        elif not high:
            chart += "0"
        else:
            chart += "▁▂▃▄▅▆▇█"[(high*8-1)//peak]
    return chart


def overview(view, page):
    total, = page["usage"]
    assert view[1, 2][1] == trend(page["timeline"], 120)
    for y, index in enumerate((9, 10, 4, 5, 6, 7, 8, 11, 1, 0, 2, 3), 3):
        partial = total[3] if index == 10 else total[2] if index in range(4, 10) else 0
        expected = amount(total[index], partial, index in (10, 11))
        assert view[18, y][1] == expected, (index, view[18, y], expected)
    for y, (n, average) in enumerate(page["first_context"], 15):
        assert view[18, y][1] == f"{amount(average)}  ({n})"


def ranking(send, page, provider):
    rows = page["by_provider" if provider else "by_model"]
    view = send(TAB)
    total, = page["usage"]
    if not rows:
        assert "No replies in this range" in visible(view)
    for i, (name, model, replies, tokens, cost, unpriced, missing) in enumerate(rows):
        if i and not i % 17:
            view = send(PAGE_DOWN)
        y = i % 17 + 3
        want = (label(name) if provider else f"{label(model)} / {label(name)}",
                str(replies), amount(tokens, missing, False, total[9] if provider else None),
                amount(cost, unpriced, True, total[10] if provider else None))
        got = tuple(view[x, y][1] for x in (1, 41, 52, 85))
        assert got == want, (i, got, want)


def timeline(send, page):
    rows = page["timeline"]
    view = send(TAB)
    peak = max(p[2] or 0 for p in rows)
    for i, (stamp, count, tokens, cost) in enumerate(reversed(rows)):
        if i and not i % 17:
            view = send(PAGE_DOWN)
        y = i % 17 + 3
        assert view[1, y][1] == stamp
        if not count:
            assert view[19, y][1] == "No activity"
            continue
        assert view[19, y][1] == amount(tokens)
        assert view[40, y][1] == amount(cost, cost=True)
        bars = "█"*(tokens*54//peak) or "▏" if tokens else ""
        assert view[65, y][1] == bars


def references(root):
    store, _ = fixture(root, "reports")
    initial = snapshot(store)
    total = [0, 0, 0]
    for line in (REF / "cases.txt").read_text().splitlines():
        case, span, clock, zone = line.split()
        key, periods = RANGES[span]
        # Check the live request before substituting the fixture date and zone.
        task = proxy(root / ("tools-"+case), f"""
assert len(sys.argv)==5 and sys.argv[2]=='usage-page' and sys.argv[4]=='now'
binary={str(d.BIN / 'statistics')!r}
os.execv(binary, [binary, *sys.argv[1:4], {clock!r}, {zone!r}])
""")
        native = subprocess.check_output([d.BIN / "statistics", store, "usage-page", span, clock, zone],
                                         timeout=15)
        page = compare_page((REF / (case+".out")).read_bytes(), native)
        with drive(store, task=task) as send:
            send()
            assert "Overview" in visible(send(OPEN))
            view = send(key)
            assert f"Usage   {periods}" in visible(view), (case, visible(view))
            overview(view, page)
            ranking(send, page, True)
            timeline(send, page)
            ranking(send, page, False)
            assert send(TAB) == view
            total = [n+len(page[name]) for n, name in zip(total, ("by_provider", "timeline", "by_model"))]
    assert snapshot(store) == initial
    print(f"usage: 12 Rust reports, {total[0]} providers, {total[1]} periods and {total[2]} models")


def private_view(root):
    store, private = fixture(root, "private")
    original = snapshot(store)
    with fixed_report(store, private) as send:
        send("draft π".encode()+SHIFT_LEFT)
        send(TAB + b"other")
        send(TAB)
        before = image(private, store).read_bytes()
        menu = send(MENU)
        assert "Usage   ^B s" in visible(menu)
        initial = send(DOWN*10 + ENTER)
        assert "30d   Overview" in visible(initial)
        for text in (d.paste(b"1234"+d.SEND+QUIT+ESC), b"accidental typing", d.SEND,
                     b"\x15", ENTER, d.STOP):
            assert send(text) == initial
        view = send(b"4", 40, 8)
        assert "90d" in visible(view)
        assert len(view[1, 2][1]) == 38
        assert "Lean avg" in visible(send(END, 40, 8))
        send(HOME, 40, 8)
        providers = send(RIGHT, 40, 8)
        assert "Providers" in visible(providers) and "%" in visible(providers)
        assert send(PAGE_DOWN, 40, 8) == send(HOME+DOWN, 40, 8)
        assert send(PAGE_UP, 40, 8) == providers
        assert "Resize" in visible(send(TAB, 39, 7))
        assert send(b"", 40, 8) == providers
        assert "Timeline" in visible(send(RIGHT, 40, 8))
        assert "Models" in visible(send(RIGHT, 40, 8))
        send(LEFT*3)
        send(ESC)
        send(None)
        assert image(private, store).read_bytes() == before
        assert saved(private, store)[62][-3:] == (8, 6, "draft π")
        assert saved(private, store)[61][-1] == "other"
        send(B+b"u")
        assert 62 not in saved(private, store)
        send(B+b"y")
        assert saved(private, store)[62][-1] == "draft π"
    assert snapshot(store) == original
    no_tickets(store)
    print("usage: command list, two panes, paste and send isolation, resize, directed selection and undo")


def failures(root):
    store, private = fixture(root, "failure")
    good = subprocess.check_output([d.BIN / "statistics", store, "usage-page", "day", str(NOW), "UTC"])
    path = root / "page"
    path.write_bytes(good)
    task = proxy(root / "reader", f"""
data = Path({str(path)!r}).read_bytes()
sys.stdout.buffer.write(data.rstrip(b'!'))
sys.exit(int(data.endswith(b'!')))
""")
    malformed = [good+b"x", good+b"!", b"x"*917505, good.replace(b" 131 ", b" 12 ", 1),
                 good.replace(b"131", b"9"*20, 1), good.replace(b" 13 ", b" ~ ", 1),
                 good.replace(b"claude", b"\xff"), good.replace(b"codex", b"\\q"),
                 good.replace(b"codex", b"\\ "),
                 good.replace(b"codex", b"x"*4097), good.replace(b"quoted", b"x"*201),
                 good.replace(b" 1137347 ", b" 0 ", 1), good.replace(b" 59 ", b" -1 ", 1)]
    malformed.extend(good[:cut] for cut in (0, 1, 13, 121, 150, 260, 570, 1010, len(good)-1))
    assert len(set(malformed)) == len(malformed) and good not in malformed
    with drive(store, private, task=task) as send:
        send(b"safe")
        initial = image(private, store).read_bytes()
        assert "Usage unavailable" in visible(send(OPEN))  # a day instead of the requested month
        view = send(b"1")
        assert "131*" in visible(view)
        ranked = send(TAB)
        assert "claude" in visible(ranked)
        for i, bad in enumerate(malformed):
            path.write_bytes(bad)
            old = send(RELOAD)
            assert "Showing previous data" in visible(old), (i, visible(old)[-120:])
            assert all(old[k] == ranked[k] for k in old if k[1] != 20)
        path.write_bytes(good.replace(b"codex", b'new\\u001b\\t\\b\\r'+ "\u202e名".encode()))
        new = visible(send(RELOAD))
        assert "new    名" in new and "codex" not in new
        path.write_bytes(good)
        assert send(RELOAD) == ranked
        send(ESC)
        send(None)
        assert image(private, store).read_bytes() == initial
    print(f"usage: {len(malformed)} rejected snapshots, retained data, control filtering and recovery")


def pty(root):
    store, private = fixture(root, "pty")
    original = snapshot(store)
    setup_cli(root)
    with window(d.CLI, store) as w:
        w.screen()
        w.screen(OPEN, marker=b"Overview")
        w.screen(b"2", marker=b"7d")
        w.screen(TAB, marker=b"Providers")
        w.screen(ESC, marker=b"^Q quit")
        w.finish(0, QUIT)
    child = HERE.parent / "provider/fixture.py"
    with window(d.CLI, *d.args(store, private, 62, child=child)) as w:
        w.screen()
        w.screen(b"draft"+d.SEND, marker=b"Sending in")
        w.screen(OPEN, marker=b"Finish active sends")
        w.screen(d.STOP, marker=b"Cancelled")
        # Delivery can install the empty ticket table on first use.
        after_cancel = snapshot(store)
        assert all(after_cancel[k] == v for k, v in original.items())
        assert after_cancel.keys()-original.keys() <= {"send_tickets.ktb"}
        w.screen(OPEN, marker=b"Overview")
        w.screen(d.SEND, marker=b"Overview")
        w.screen(ESC, marker=b"^Q quit")
        w.finish(0, QUIT)
    no_tickets(store)
    assert snapshot(store) == after_cancel and saved(private, store)[62][-1] == "draft"
    print("usage: PTY with native system clock, viewer, held countdown, cancellation and terminal restoration")


def check_delivered(w, count):
    view = w.screen(OPEN, marker=b"Esc back")
    expected = (str(21*count), "Unknown", str(10*count), str(8*count), "0",
                str(3*count), str(3*count), "Unknown", str(count), str(count),
                "0", str(count), "10  (1)", "3  (1)" if count == 2 else "Unknown  (0)")
    actual = tuple(view[18, y][1] for y in range(3, 17))
    assert actual == expected, actual
    providers = w.screen(TAB, marker=b"Esc back")
    assert providers[1, 3][1].lower() == "codex"
    assert providers[52, 3][1] == f"{21*count}  100.0%"
    w.finish(0, QUIT)


def fresh_turns(root):
    store, private = d.fixture(root, "new-turns", "Codex")
    child = HERE.parent / "provider/fixture.py"
    for count, thread in enumerate((61, 62), 1):
        if count == 2:
            d.command(store, "harness", "codex", "lean", "default")
        args = d.args(store, private, thread, child=child, profile="Codex")
        with window(d.CLI, *args) as w:
            w.screen()
            w.screen(d.paste(d.PROMPT)+d.SEND, marker=b"Sending in")
            d.wait(w, b"Completed")
            check_delivered(w, count)
        assert len(d.rows(store, "send_tickets")) == count
    d.command(store, "compact")
    rows = d.rows(store, "reply_usage")
    assert len(rows) == 2 and all(row[5:] == (10, 8, 0, 3, 3, None) for row in rows)
    assert d.rows(store, "reply_context") == ((rows[0][1], 10, 0), (rows[1][1], 3, 1))
    before = snapshot(store)
    with window(d.CLI, store) as w:
        w.screen()
        check_delivered(w, 2)
    assert snapshot(store) == before
    print("usage: two offline Codex turns, Default and Lean first requests, compaction and reopen")

def main(root):
    d.BIN = root / ".build"
    root = root / "usage-tests"
    root.mkdir()
    references(root)
    private_view(root)
    failures(root)
    pty(root)
    fresh_turns(root)


if __name__ == "__main__":
    main(Path(sys.argv[1]).absolute())
