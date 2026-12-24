"""Compare saved reply measurements and launch choices with Rust, entirely offline."""
from contextlib import ExitStack
import fcntl
import json
import os
from pathlib import Path
import tempfile

from compact import compact, fixture, verify_images
from receipts import begin, finish, reduce, setup, transcript, FROZEN
from recovery import instrument, pause, process
from replay import MAGIC, STORE, Put, Table, decode, encode, read, run
from turns import accepted, rejected
from writes import REF, image, tables
from forms.table import parse

RUST = REF / "harness"
CASES = (RUST / "cases.txt").read_text().splitlines()
FIRST = next(i for i, line in enumerate(CASES) if line.startswith("thread "))
MODES = ("default", "lean")
HEADER = b"thread message version tokens lean command current\n"
STALE = "Message changed on another client. Reopen it before saving"
CHANGED = "store: harness setting changed"


def output(store, *args):
    p = run(store, *args)
    assert p.returncode == 0 and not p.stderr, p
    return p.stdout


def points(store):
    before = image(store)
    rows = {}
    for line in CASES[FIRST:]:
        if line.startswith("thread "):
            thread = int(line.split()[1])
            rows[thread] = []
        else:
            msg, version, tokens, lean = map(int, line.split())
            choice = {1: ("claude", 0), 2: ("codex", 1)}.get(thread, (None, None))
            rows[thread].append((thread, msg, version, tokens, lean, *choice))
    for thread, expected in rows.items():
        body = output(store, "first-requests", str(thread))
        assert body.startswith(HEADER) and parse(body.decode()).rows == tuple(expected), body
        for row in expected:
            args = ["first-request", *map(str, row[:3])]
            assert accepted(run(store, *args)) == row
            assert output(store, *args) == output(store, *args[:-1])
    missing = accepted(run(store, "first-request", "1", "2", "0"))
    assert missing == (1, 2, 0, None, None, "claude", 0)
    assert image(store) == before


def rust(work):
    store = fixture(work, "choices", MAGIC)
    expected = {p.stem: decode(p.read_bytes()) for p in RUST.glob("*.ktb")}
    expected["settings"] = Table(("id", "body"), ((1, "untouched π"),))
    for name, table in expected.items():
        if name != "harness_modes":
            (store / f"{name}.ktb").write_bytes(encode(table))
    changes = [(), ("codex", 0), ("claude", 1), ("codex", 1), ("codex", 1), ("claude", 0)]
    for step, change in enumerate(changes):
        want = ("command lean\n" + "\n".join(CASES[2*step:2*step+2]) + "\n").encode()
        before = image(store)
        if change:
            name, value = change
            assert output(store, "harness", name, MODES[value]) == want
            assert accepted(run(store, "harness-lean", name)) == (1, value)
            if step == 4:
                assert image(store) == before
            else:
                rowid = 1 if name == "codex" else 2
                assert read(image(store)).transactions[-1] == (Put("harness_modes", 1, (rowid, name, value)),)
        assert output(store, "harness") == want
        assert output(store, "harness-page") == b"table harness {\n" + want + b"}\n"
    assert len(read(image(store)).transactions) == 4
    for line in CASES[2*len(changes):FIRST]:
        alias, end = json.JSONDecoder().raw_decode(line)
        assert accepted(run(store, "harness-lean", alias)) == (0, 0)
        rejected(store, "harness", alias, "lean", reason=line[end+1:])
    for args in [("codex",), ("claude", "Lean"), ("codex", "default", "1")]:
        rejected(store, "harness", *args, reason="Expected harness [codex|claude default|lean]")
    tables(store, expected)
    points(store)
    compact(store)
    verify_images(store, expected)
    points(store)
    return store


def renderer_actions(work):
    # Replay the same frozen changes in renderer order, including a no-op.
    store = fixture(work, "renderer", MAGIC)
    for step, action in enumerate(("2 0 0", "1 0 1", "2 0 1", "2 1 1", "1 1 0"), 1):
        before = image(store)
        result = output(store, "set-harness", *action.split())
        assert result == ("command lean\n" + "\n".join(CASES[2*step:2*step+2]) + "\n").encode()
        assert output(store, "harness-page") == b"table harness {\n" + result + b"}\n"
        if step == 4:
            assert image(store) == before
    assert len(read(image(store)).transactions) == 4
    for bad in ("", "1 1", "1 0 1 1", "1 0 1 1 1", "1 0 1 1 1 0 0", "3 0 1", "0 0 1",
                "1 -1 1", "1 2 1", "1 0 2", "1 0 -1", "1 0 1 0 1 0", "1 0 1 1 0 0",
                "1 0 1 1 1 -1", "1 0 1 1 1 9223372036854775808", "codex 0 1"):
        rejected(store, "set-harness", *bad.split())
    rejected(store, "set-harness", "1", "1", "0", reason=CHANGED)


def snapshot(store):
    # Deliberately reverse pane order. The renderer looks measurements up
    # by message ID even when their owning pane is not active.
    output(store, "save-layout", "2", "1")
    plain = output(store, "workspace")
    assert b"table firsts" not in plain
    for current in (0, 1, 0):
        output(store, "harness", "claude", MODES[current])
        view = output(store, "desktop-view")
        rows = parse(view.split(b"table firsts {\n")[1].removesuffix(b"}\n").decode()).rows
        assert rows == ((1, 1, 1, 0, 1, "claude", current),
                        (2, 3, 0, 42, 0, "codex", 1),
                        (1, 4, 0, 100000000, 0, "claude", current),
                        (1, 7, 0, 99, 0, "claude", current))
        assert output(store, "workspace") == plain
        compact(store)
        assert output(store, "desktop-view") == view


def captions(store):
    snapshot(store)
    switch = ("harness", "claude", "lean", "default")
    for args, error in [
        (("1", "1", "0"), STALE),
        (("2", "1", "1"), "Message belongs to a different pane."),
        (("1", "9", "0"), "Query returned no rows"),
        (("1", "1", "-1"), "store: invalid version"),
    ]:
        rejected(store, "first-request", *args, reason=error)
        rejected(store, *switch, *args, reason=error)
    rejected(store, *switch, "1", "2", "0", reason="store: reply has no measurement")
    for args in [("2", "3", "0"), ("3", "5", "0"), ("4", "6", "0")]:
        rejected(store, *switch, *args, reason="store: reply harness unavailable or changed")
    output(store, *switch, "1", "1", "1")
    rejected(store, *switch, "1", "1", "1", reason=CHANGED)
    assert accepted(run(store, "first-request", "1", "4")) == (1, 4, 0, 100000000, 0, "claude", 1)
    output(store, "harness", "claude", "default", "lean", "1", "7", "0")
    points(store)
    (store / "disabled.ktb").write_bytes(encode(Table(("rowid", "name"), ((1, "Claude"),))))
    assert accepted(run(store, "first-request", "1", "1")) == (1, 1, 1, 0, 1, None, None)
    rejected(store, *switch, "1", "1", "1", reason="store: reply harness unavailable or changed")
    assert accepted(run(store, "harness-lean", "claude")) == (1, 0)
    for tokens, lean in [(-1, 0), (100000001, 0), (7, 2)]:
        context = Table(("message", "tokens", "lean"), ((1, tokens, lean),))
        (store / "reply_context.ktb").write_bytes(encode(context))
        rejected(store, "first-requests", "1", reason="store: invalid reply context")
        rejected(store, *switch, "1", "1", "1", reason="store: invalid reply context")


def page(work):
    store = fixture(work, "page", MAGIC)
    messages = [(i, 1 if i % 3 else 2, "assistant", "reply", None) for i in range(1, 8001)]
    # Gaps in the measurement table, another thread and a dangling legacy key.
    contexts = [(i, i, i % 2) for i in range(1, 8002) if i % 7]
    for name, rows in (("messages", messages), ("reply_context", contexts)):
        path = store / f"{name}.ktb"
        path.write_bytes(encode(Table(decode(path.read_bytes()).columns, tuple(rows))))
    (store / "threads.ktb").write_bytes((RUST / "threads.ktb").read_bytes())
    rows = parse(output(store, "first-requests", "1").decode()).rows
    wanted = [(i, n, mode) for i, n, mode in contexts if i <= 8000 and i % 3]
    assert len(rows) == 4096
    assert [(r[1], r[3], r[4]) for r in rows] == wanted[-4096:]
    assert accepted(run(store, "first-request", "1", "1"))[3:5] == (1, 1)


def watched(work):
    for command in ("claude", "codex"):
        store, _ = setup(work, command, command)
        saved = []
        for lean in (0, 1):
            args, prompt = begin(store, command, lean)
            rejected(store, "first-request", "61", str(prompt), reason="store: expected a saved reply")
            output(store, "harness", command, MODES[1-lean], MODES[lean])
            compact(store)
            wire = reduce(transcript(command, "paired", lean), command, lean)
            reply, _ = finish(store, args, wire)
            path = FROZEN / "receipt" / f"{command}-paired-{MODES[lean]}.out"
            tokens, flag = map(int, path.read_text().splitlines()[0].split("|")[-2:])
            saved.append((61, reply, 0, tokens, flag, command))
            compact(store)
            result = parse(output(store, "first-requests", "61").decode()).rows
            assert result == tuple((*r, 1-lean) for r in saved)
        args, _ = begin(store, command, 0)
        reply, _ = finish(store, args, reduce(b"confirmed 2:ok\nidle\n", command))
        assert accepted(run(store, "first-request", "61", str(reply)))[3:5] == (None, None)
        assert parse(output(store, "first-requests", "61").decode()).rows == result

        # A text edit invalidates the caption action, even though the
        # underlying first request and effective launch setting both survive.
        original = result[0]
        msg = str(original[1])
        edit = run(store, "edit", msg, "0", data=b"edited reply")
        assert (edit.returncode, edit.stdout, edit.stderr) == (0, b"", b"")
        rejected(store, "first-request", "61", msg, "0", reason=STALE)
        switch = ("harness", command, "lean", "default", "61", msg)
        rejected(store, *switch, "0", reason=STALE)
        compact(store)
        current = accepted(run(store, "first-request", "61", msg, "1"))
        assert current == (*original[:2], 1, *original[3:])
        output(store, *switch, "1")
        assert accepted(run(store, "harness-lean", command)) == (1, 1)


def race(work):
    store = fixture(work, "race", MAGIC)
    view = output(store, "desktop-view")
    with ExitStack() as stack:
        writers = []
        with (store / "lock").open("a+b") as gate:
            fcntl.flock(gate, fcntl.LOCK_EX)
            for name in ("claude", "codex"):
                for _ in range(2):
                    writers.append(stack.enter_context(process(
                        STORE, store, "harness", name, "lean", "default")))
            reader = stack.enter_context(process(STORE, store, "harness"))
        for i in (0, 2):
            replies = [(p.wait(timeout=10), p.stdout.read(), p.stderr.read()) for p in writers[i:i+2]]
            ok, conflict = sorted(replies)
            assert ok[0] == 0 and not ok[2] and ok[1].startswith(b"command lean\n")
            assert conflict == (2, b"", (CHANGED + "\n").encode())
        assert reader.wait(timeout=10) == 0 and not reader.stderr.read()
        assert reader.stdout.read() in {
            f'command lean\n"claude" {a}\n"codex" {b}\n'.encode() for a in (0, 1) for b in (0, 1)}
    assert len(read(image(store)).transactions) == 2
    compact(store)
    assert output(store, "harness") == b'command lean\n"claude" 1\n"codex" 1\n'
    assert output(store, "desktop-view") == view


def interrupted(work):
    store = fixture(work, "torn", MAGIC)
    output(store, "harness", "codex", "lean")
    before = image(store)
    switch = ("harness", "claude", "lean", "default")
    final = output(store, *switch)
    after = image(store)
    log = store / "log.ktl"
    for end in range(len(before), len(after)):
        log.write_bytes(after[:end])
        assert accepted(run(store, "harness-lean", "claude")) == (1, 0)
        rejected(store, "harness", "codex", "default", "default", reason=CHANGED)
        assert output(store, *switch) == final and image(store) == after
    log.write_bytes(after[:-1] + bytes([after[-1] ^ 1]))
    rejected(store, *switch, reason="store: suspect final record")
    tool = instrument(work)
    expected = Table(("rowid", "command", "lean"), ((1, "codex", 1), (2, "claude", 1)))
    for step in range(8):
        copy = fixture(work, f"interrupt-{step}", after)
        with process(tool, copy, "compact") as child:
            pause(child, step)
            child.kill()
            child.wait(timeout=10)
        assert output(copy, "harness") == final
        compact(copy)
        verify_images(copy, {"harness_modes": expected})
    print(f"harness: {len(after)-len(before)} torn frame prefixes and 8 compaction interruptions passed")


def damaged(work):
    store = fixture(work, "invalid", MAGIC)
    for rows in [((1, "codex", 2),), ((1, "Claude", 0),), ((1, "claude", 0), (2, "claude", 1))]:
        table = Table(("rowid", "command", "lean"), rows)
        (store / "harness_modes.ktb").write_bytes(encode(table))
        rejected(store, "harness", "claude", "default", reason="store: invalid harness settings")
        rejected(store, "harness", reason="store: invalid harness settings")


if __name__ == "__main__":
    with tempfile.TemporaryDirectory(dir=os.environ["STORE_TMP"]) as folder:
        root = Path(folder)
        renderer_actions(root)
        captions(rust(root))
        page(root)
        watched(root)
        race(root)
        damaged(root)
        interrupted(root)
    print("harness: Rust settings, aliases, first requests, stale captions, paired receipts and races passed")
