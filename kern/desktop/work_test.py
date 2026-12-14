"""Check on-demand saved activity through the writable desktop's real pipes."""
from pathlib import Path
from statistics import median
from struct import pack
import subprocess
import sys
from tempfile import TemporaryDirectory
from time import perf_counter
from unittest.mock import patch

from catalog_test import click, paint
from host import HERE, Workspace, connect, read_calls
from paint import PangoCairo
from panes_test import fixture, image, store

sys.path.append(str(HERE.parent / "store"))
from activity_test import ARGS, MAX, OTHER, TURN, replace, sample, setup

CASES = [(0, 0, 0), (1999, 0, 0), (2000, 0, 0), (0, 1, 0), (1, 1, 1), (999, 2, 1),
         (1000, 3, 2), (59001, 4, 0), (60000, 63, 0), (61000, 64, 1), (123999, 65, 2),
         (3599999, 1024, 0), (3600000, 3, 3), (3661000, 5, 4), (MAX, MAX, MAX)]


def rust_labels(root):
    # Compile the actual view helpers and the saved header's label expression.
    work = HERE.parents[1] / "desktop/src/work"
    view = (work / "view.rs").read_text()
    rows = (work / "rows.rs").read_text()

    def function(source, first):
        start = source.index(first)
        return source[start:source.index("\n}", start)+2]

    label = view[view.index("let label = if duration == 0"):view.index("let details = self.work.expanded")]
    driver = """
use std::io::{self, Write};
struct Live { seconds: u64 }
struct Job { live: Live, permission: Option<()> }
impl Job {
    fn stopping(&self) -> bool { false }
}
fn main() -> io::Result<()> {
    let mut out = io::stdout().lock();
    for (ms, n, issues) in [VALUES] {
        let duration = u64::from(ms) / 1000;
        LABEL
        let mut job = Job { live: Live { seconds: duration }, permission: None };
        let status = working_status(&job);
        job.permission = Some(());
        writeln!(out, "{}|{}|{}|{}|{}", label, tool_count(n, issues), self::duration(ms),
                 status, working_status(&job))?;
    }
    Ok(())
}
"""
    values = ",".join(f"({ms}u32,{n}usize,{issues}u32)" for ms, n, issues in CASES)
    source = "\n".join((function(view, "fn time("), function(view, "fn tool_count("),
                       function(view, "fn working_status("),
                       function(rows, "fn duration(").replace("super::view::time", "time"),
                       driver.replace("VALUES", values).replace("LABEL", label)))
    binary = root / "time"
    subprocess.run([HERE.parents[1] / "bin/rustc-slot", "rustc", "--edition=2024", "-Funsafe_code",
                    "-Dwarnings", "-o", binary, "-"], cwd=root, check=True, input=source.encode(), timeout=60)
    return subprocess.check_output([binary], cwd=root, env={}, timeout=5).decode().splitlines()


def children(w, key):
    return [n.text for n in w.tree if n.parent >= 0 and w.tree[n.parent].key == key and n.text]


def present(w, key):
    return any(n.key == key for n in w.tree)


def load(w, scene, id_=12):
    action, args = click(w, f"tools-{id_}")
    assert action == "reply-tools"
    w.install_calls(read_calls(scene, args))


def redraw(w, key):
    assert click(w, key) == ("redraw", ())
    w.send(16, 0, *map(int, w.tree[0].rect[2:]))


def labels(root):
    scene = fixture(root, "reference")
    expected = rust_labels(root)
    from contextlib import closing
    from preview_test import bind, snapshot
    from host import Display

    with closing(Display(scene, page=snapshot())) as page:
        w = page.window
        left, right = bind(w), bind(w, 2, 62, OTHER)
        for (ms, _, _), line in sorted(zip(CASES, expected, strict=True)):
            status, waiting = line.split("|")[-2:]
            assert left.status(w, ms // 1000, False)
            assert status in children(w, "working-61")
            assert right.status(w, ms // 1000, True)
            assert waiting in children(w, "working-62") and status in children(w, "working-61")
            assert right.status(w, ms // 1000, False)
            assert status in children(w, "working-62")
        assert not left.status(w, 1, False) and not right.status(w, 1, True)
        assert left.clear(w) and not left.status(w, MAX // 1000, True)
    print("live work: 15 Rust clock and permission captions, independent panes, stale and late updates")
    for (ms, total, issues), answer in zip(CASES, expected, strict=True):
        header, label, duration = answer.split("|")[:3]
        data = sample(min(total, 1), ms, issues)
        if total:
            data[-1][0] = (*data[-1][0][:6], ("file.rs", ms, 1))
        setup(scene.directory, (TURN, ms, total, issues, data[-1]))
        with connect(scene) as w:
            visible = bool(total or ms >= 2000)
            assert children(w, "work-12") == ([header] if visible else [])
            if total:
                assert children(w, "tools-12") == ["›", label]
                load(w, scene)
                assert children(w, "call-12-0") == ["Read  file.rs", duration, "Declined"]
            else:
                assert not present(w, "tools-12")
    # Listing replies never opens the detail tables. Expanding a damaged
    # log must keep the existing draft and transcript usable.
    (scene.directory / "activity.ktb").write_bytes(b"bad")
    with connect(scene) as w:
        w.send(14, value="unsent")
        before = w.editors()
        name, args = click(w, "tools-12")
        assert name == "reply-tools"
        refused(read_calls, scene, args)
        assert w.editors() == before and not present(w, "calls-12")
    print(f"saved work: {len(expected)} Rust caption cases including zero, missing and maximum duration")


def exercise(root):
    scene = fixture(root, "two panes")
    data = sample(70, 61000, 2)
    data[-1].append((80, 2, f"local:{OTHER}:1", "tool_call", "declined", "Write", ("Résumé 🦀", 0, 1)))
    setup(scene.directory, data)
    original = image(scene)
    with connect(scene) as w:
        w.send(14, 0, 0, 0, "private 🐛")
        w.send(0, 1)
        before = w.editors()
        assert not any("item-" in n.text for n in w.tree)
        load(w, scene)
        assert children(w, "tools-12") == ["⌄", "70 tool calls · 2 issues"]
        assert "Latest 64 calls" in children(w, "calls-12")
        assert children(w, "call-12-60") == ["Read  item-67.rs", "1.0s", "Failed"]
        load(w, scene, 22)
        assert children(w, "call-22-0") == ["Write  Résumé 🦀", "<1 ms", "Declined"]
        render = PangoCairo.show_layout

        def show(ctx, layout):
            if layout.get_text() in ("1.0s", "Failed", "70 tool calls · 2 issues", "Worked for 1m 01s"):
                assert not layout.is_ellipsized(), layout.get_text()
            render(ctx, layout)

        with patch.object(PangoCairo, "show_layout", show):
            for width in (320, 480, 1420):
                w.send(16, 0, width, 800)
                paint(scene, w)
        for pos in range(60, -1, -4):
            if pos < 60:
                redraw(w, "older-tools-12")
            for j in range(pos, pos+4):
                n = j + 7
                label = "Read" if n % 11 == 0 else f"Read  item-{n}.rs"
                line = children(w, f"call-12-{j}")
                assert line[0] == label
                if n % 11 == 0 or n % 9 == 1:
                    assert len(line) == 2
            assert present(w, "call-22-0")
        assert not present(w, "older-tools-12")
        for pos in range(4, 64, 4):
            redraw(w, "newer-tools-12")
            assert present(w, f"call-12-{pos}")
        assert not present(w, "newer-tools-12")
        redraw(w, "tools-12")
        assert not present(w, "calls-12") and present(w, "calls-22")
        assert w.editors() == before
        state = w.handover()
        assert b"item-70.rs" not in state and "Résumé".encode() not in state
    with connect(scene, state=state) as w:
        assert not present(w, "calls-22") and w.editors() == before
        w.send(11, 2, 0, 0, "z")
        assert w.editors() != before
    with connect(Workspace(scene.directory)) as w:
        assert not present(w, "tools-12")
    assert image(scene) == original
    print("saved work: 64 calls in both directions, split panes, error reply, 320/480/1420 paint and undo")


def refused(call, *args):
    try:
        call(*args)
    except ValueError:
        return
    raise AssertionError(f"unexpected success for {call}")


def damage(root):
    scene = fixture(root, "changed")
    setup(scene.directory, sample(3))
    raw = read_calls(scene, ARGS[1:])
    invalid = [raw[:i] for i in range(80, len(raw))] + [raw+b"x"]
    for i in (0, 8, 16, 24, 32, 36, 40, 44, 48, 79):
        invalid.append(raw[:i]+bytes([raw[i]^1])+raw[i+1:])
    for i, val in [(44, pack("<I", 65)), (84, pack("<I", 1)), (84, pack("<I", 6)),
                   (88, pack("<q", -2)), (88, pack("<q", 2**32)), (96, pack("<I", 1025)),
                   (100, pack("<I", MAX)), (104, b"\xff"), (104, b"\x1b"), (108, "\u202e".encode())]:
        invalid.append(raw[:i]+val+raw[i+len(val):])
    with connect(scene) as w:
        refused(w.install_calls, raw)
        refused(read_calls, Workspace(scene.directory), ARGS[1:])
        for packet in invalid:
            assert click(w, "tools-12") == ARGS[:1]+(ARGS[1:],)
            refused(w.install_calls, packet)
            refused(w.install_calls, raw)
        load(w, scene)
        assert children(w, "call-12-0") == ["Read  item-1.rs", "Declined"]
        redraw(w, "tools-12")
        replace(scene.directory, "message_versions", [(12, 3)])
        refused(read_calls, scene, ARGS[1:])
        click(w, "tools-12")
        w.send(25, 1, 12, 0, "replaced")
        refused(w.install_calls, raw)
        assert not present(w, "tools-12")
    # Listing replies never opens the detail tables. Expanding a damaged
    # log must keep the existing draft and transcript usable.
    (scene.directory / "activity.ktb").write_bytes(b"bad")
    with connect(scene) as w:
        w.send(14, value="unsent")
        before = w.editors()
        name, args = click(w, "tools-12")
        assert name == "reply-tools"
        refused(read_calls, scene, args)
        assert w.editors() == before and not present(w, "calls-12")
    print(f"saved work: {len(invalid)} damaged frames, replay, stale selection and changed body rejected")


def watched(root):
    from delivery_test import rows, session, workspace

    scene = workspace(root, "watched")
    with session(scene) as s:
        s.step("attach", "ready")
        s.type('tools "π"\n')
        s.step("submit", "held")
        s.step("now", "starting")
        accepted = s.poll("accepted")
        assert s.poll("completed").turn == accepted.turn
    turn, = rows(scene, "reply_turns")
    assert turn[1] == accepted.turn
    reply = turn[4]
    with connect(scene) as w:
        assert children(w, f"tools-{reply}") == ["›", "3 tool calls · 2 issues"]
        load(w, scene, reply)
        assert [children(w, f"call-{reply}-{i}") for i in range(3)] == [
            ["Read  sample.rs", "Completed"], ["Edit", "Failed"], ["Bash", "Interrupted"]]
        assert not any("/hidden/" in n.text or "path?q" in n.text for n in w.tree)
    print("saved work: offline watched Claude fixture through acceptance, receipt, reload and expansion")


def rect(w, key):
    return next(n.rect for n in w.tree if n.key == key)


def history(root):
    scene = fixture(root, "history")
    d = scene.directory
    setup(d, sample(70, 61000, 2))
    replace(d, "panes", [(0, 1)])
    elapsed = []
    for count in (8, 40, 2048):
        replace(d, "messages", [(i, 1, "user" if i % 2 else "assistant", "history", None)
                                for i in range(1, count+1)])
        for reply in (count-4, count):
            replace(d, "reply_turns", [(8, TURN, 1, reply-1, reply, 61000, 70)])
            with connect(scene) as w:
                w.send(16, 0, 1420, 800)
                baseline = w.layout
                top = rect(w, f"work-{reply}")[1]
                start = perf_counter()
                load(w, scene, reply)
                elapsed.append(perf_counter()-start)
                _, y, _, height = rect(w, "thread-1/conversation")
                _, label, _, _ = rect(w, f"work-{reply}")
                _, card, _, size = rect(w, f"calls-{reply}")
                assert y <= label < card and card + size <= y + height
                if reply < count:
                    assert label == top
                if count > 32:
                    state, measured = w.handover(), w.measured_rows()
                    with connect(scene, state=state, measured=measured) as warm, connect(scene, state=state) as cold:
                        assert warm.layout == cold.layout and not present(warm, f"calls-{reply}")
                redraw(w, f"tools-{reply}")
                assert baseline == w.layout
    print(f"saved work: 8/40/2048 rows at and above tail, measured transfer, "
          f"median load and layout {median(elapsed)*1000:.2f} ms ({len(elapsed)} runs)")


def compare_snapshots(scene, baseline, current, *, exact=False):
    # Alternate launch order and check identical inputs. Strip only the new
    # summary when comparing the two outputs. Include process and pipe cost.
    clocks = {binary: [] for binary in (baseline, current)}
    outputs = {}
    pairs = 100 if exact else 20
    for i in range(pairs+2):
        for binary in ((baseline, current) if i % 2 else (current, baseline)):
            start = perf_counter()
            output = subprocess.check_output([binary, scene.directory, "desktop-view"], timeout=10)
            elapsed = perf_counter()-start
            if i >= 2:
                clocks[binary].append(elapsed*1000)
            assert outputs.setdefault(binary, output) == output
    if exact:
        assert outputs[baseline] == outputs[current]
    else:
        head, tail = outputs[current].split(b"table saved_work {\n")
        assert head + tail.split(b"\n}\n", 1)[1] == outputs[baseline]
    before, after = (median(clocks[binary]) for binary in (baseline, current))
    print(f"desktop-view: {pairs} pairs of 8192 messages, median {before:.3f} to {after:.3f} ms, "
          f"{len(outputs[baseline])} to {len(outputs[current])} bytes")


def capacity(root):
    scene = fixture(root, "capacity")
    d = scene.directory
    case = sample(64)
    for i, event in enumerate(case[-1][:64]):
        case[-1][i] = (*event[:5], "🌍"*256, ("🐈"*256, None, i))
    setup(d, case)
    with connect(scene) as w:
        load(w, scene)
        assert children(w, "call-12-63")[0] == "🌍"*256+"  "+"🐈"*256
        paint(scene, w)
    replace(d, "threads", [(i, 1, None, f"Panel {i}", "Codex", "idle", None) for i in range(1, 5)])
    replace(d, "panes", [(i-1, i) for i in range(1, 5)])
    replace(d, "messages", [(i, 1+(i-1)//2048, "user" if i % 2 else "assistant", "test", None)
                            for i in range(1, 8193)])
    replace(d, "reply_turns", [(i//2, f"{i:032x}", 1+(i-1)//2048, i-1, i, 1200, 2)
                               for i in range(2, 8193, 2)])
    replace(d, "reply_context", [(i, 3500, 0) for i in range(2, 8193, 2)])
    if sys.argv[1:2] == ["--compare-store"]:
        compare_snapshots(scene, Path(sys.argv[2]).resolve(), Path(sys.argv[3]).resolve())
    if sys.argv[1:2] == ["--compare-exact"]:
        for every in (0, 5):
            replace(d, "turn_issues", [(i//2, f"{i:032x}", 1) for i in range(2, 8193, 10)] if every else [])
            compare_snapshots(scene, Path(sys.argv[2]).resolve(), Path(sys.argv[3]).resolve(), exact=True)
    with connect(scene) as w:
        for reply in (2048, 4096, 6144, 8192):
            assert present(w, f"first-request-{reply}")
            load(w, scene, reply)
            assert children(w, f"calls-{reply}") == ["No saved tool details"]
        assert sum(n.key.startswith("calls-") for n in w.tree) == 4
    print("saved work: largest packet and 8192 messages with 4096 saved turns and context captions")


def malformed(root):
    scene = fixture(root, "invalid")
    setup(scene.directory, sample(1))
    good = store(scene, "desktop-view")
    row = f'12 8 2012 1 0 "{TURN}"'.encode()
    assert good.count(row) == 1
    for bad in (row+b"\n"+row, row.replace(b"12 8", b"23 8"), row.replace(b"12 8", b"12 0"),
                row.replace(b"2012", b"-1"), row.replace(b"1 0", b"1 2"),
                row.replace(TURN.encode(), b"X"*32), row.replace(TURN.encode(), b"a"*31)):
        try:
            with connect(scene, preview=good.replace(row, bad)):
                raise AssertionError("malformed activity accepted")
        except ValueError as error:
            assert "invalid saved" in str(error), error
    print("saved work: 7 malformed summaries refused before paint")


def main():
    with TemporaryDirectory() as folder:
        root = Path(folder)
        if sys.argv[1:] == ["--rust"]:
            labels(root)
        exercise(root)
        damage(root)
        watched(root)
        history(root)
        capacity(root)
        malformed(root)


if __name__ == "__main__":
    main()
