"""Exercise only synthetic crash metadata and local reports, never a journal."""
from contextlib import ExitStack
import fcntl
import json
import os
from pathlib import Path
import tempfile
import time

from compact import ORIGINAL, compact, fixture, verify_images
from recovery import instrument, pause, process
from replay import MAGIC, STORE, Put, Table, apply, decode, encode, read, record, run
from turns import accepted, rejected
from writes import REF, image, tables
from forms.table import parse

COLUMNS = decode(ORIGINAL["incidents"]).columns
CASES = [line.split("\t") for line in (REF / "incidents.txt").read_text().splitlines()]
STALE = b"The report changed. Reload it.\n"
CRASH = ("capture-crash", "57", "/synthetic/private/editor", "SIGABRT")


def row(text):
    value, = parse(" ".join(COLUMNS) + "\n" + text + "\n").rows
    return value


SEED = Table(COLUMNS, tuple(row(text) for cmd, *_, text in CASES if cmd == "seed"))


def state(store):
    base = decode((store / "incidents.ktb").read_bytes())
    return apply({"incidents": base}, read(image(store)).transactions, {"incidents": 1})["incidents"]


def checkpoint(store, expected):
    tables(store, {"incidents": expected})
    compact(store)
    compact(store)
    verify_images(store, {"incidents": expected})
    tables(store, {"incidents": expected})


def rust(work):
    store = fixture(work, "rust", MAGIC)
    (store / "incidents.ktb").write_bytes(encode(SEED))
    expected = {r[0]: r for r in SEED.rows}
    writes = failures = 0
    for cmd, *args, answer in CASES:
        if cmd == "seed":
            continue
        args = [json.loads(arg) if arg.startswith('"') else arg for arg in args]
        if answer.startswith("!"):
            rejected(store, cmd, *args, reason=answer[1:])
            failures += 1
            continue
        before = image(store)
        earliest = int(time.time()) - 1
        result = accepted(run(store, cmd, *args))
        latest = int(time.time()) + 1
        after = image(store)
        assert after.startswith(before) and b"synthetic/private" not in after
        log = read(MAGIC + after[len(before):])
        assert not log.torn and len(log.transactions) == 1
        change, = log.transactions[0]
        actual = change.row
        assert change == Put("incidents", 1, actual)
        wanted = list(row(answer))
        key = wanted[0]
        assert result == (key, wanted[7])
        if cmd == "dismiss-incident":
            assert actual[8:10] == expected[key][8:10]
        else:
            assert earliest <= actual[9] <= latest
            if key in expected:
                assert actual[8] == expected[key][8]
            else:
                assert actual[8] == actual[9]
        for i in (8, 9):
            if wanted[i] == 0:
                wanted[i] = actual[i]
        assert actual == tuple(wanted), (args, actual, wanted)
        expected[key] = actual
        writes += 1
        current = Table(COLUMNS, tuple(expected.values()))
        assert state(store) == current
        tables(store, {"incidents": current})
        if writes % 4 == 2:
            checkpoint(store, current)
    checkpoint(store, Table(COLUMNS, tuple(expected.values())))
    print(f"incidents: {writes} Rust row comparisons and {failures} exact rejections passed")


def old_sources(work):
    first = SEED.rows[0]
    for label in ("Tasto", "P3 Code", "BooCode"):
        store = fixture(work, "from-" + label, MAGIC)
        prior = (*first[:2], label, *first[3:])
        (store / "incidents.ktb").write_bytes(encode(Table(COLUMNS, (prior,))))
        assert accepted(run(store, "capture-crash", "44", "p3code", "11")) == (1, 2)
        changed, = state(store).rows
        assert changed[:3] == (*prior[:2], "BooCode")
        assert changed[3:9] == ("p3code", prior[4], 44, None, 2, prior[8])
        assert changed[10:] == prior[10:]
        checkpoint(store, state(store))
    print("incidents: three source labels retained the report ID, fingerprint and first occurrence")


def limits(work):
    store = fixture(work, "limits", MAGIC)
    for pid, signal in (("-1", "1"), ("1", "-1"), ("", "1"), ("3", "1 "),
                        ("1", "0"*512+"1"), ("3", "SIGπ"), ("3", "SIG-A")):
        rejected(store, "capture-crash", pid, "bin", signal, reason="Check the PID and signal")
    rejected(store, "capture-crash", "1", b"\xff", "11")
    rejected(store, "suggest-incident", "elsewhere", "tool", reason="Choose omarchy or tasto")
    assert image(store) == MAGIC
    assert accepted(run(store, "capture-crash", "+1", "a"*131071, "0"*511+"1")) == (1, 1)
    assert state(store).rows[0][3] == "a"*64
    assert accepted(run(store, "capture-crash", "1", "clean", "11", data=b"private detail")) == (2, 1)
    assert b"private detail" not in image(store)
    # 63, 64 and 65 byte fingerprint inputs cross a compression boundary.
    for size in range(1, 66):
        label = "a"*size
        key, _ = accepted(run(store, "suggest-incident", "tasto", label))
        assert accepted(run(store, "suggest-incident", "omarchycode", label))[0] == key
    assert len(state(store).rows) == 66
    checkpoint(store, state(store))


def prefixes(work):
    store = fixture(work, "prefixes", MAGIC)
    path = store / "log.ktl"
    assert accepted(run(store, *CRASH)) == (1, 1)
    total = 0
    for args, output in ((CRASH, (1, 2)), (("dismiss-incident", "1", "2"), (1, 2))):
        before, old = image(store), state(store)
        assert accepted(run(store, *args)) == output
        full, final = image(store), state(store)
        for i in range(len(before)+1, len(full)):
            path.write_bytes(full[:i])
            tables(store, {"incidents": old})
            total += 1
        assert accepted(run(store, *args)) == output
        assert state(store).rows[0][:8] == final.rows[0][:8]
        assert state(store).rows[0][10:] == final.rows[0][10:]
    full = image(store)
    path.write_bytes(full[:-1] + bytes([full[-1] ^ 1]))
    rejected(store, *CRASH, reason="store: suspect final record")
    rejected(store, "dismiss-incident", "1", "2", reason="store: suspect final record")
    rejected(store, "compact", reason="store: suspect final record")
    path.write_bytes(full)
    checkpoint(store, state(store))
    print(f"incidents: {total} torn prefixes, retries and final checksum damage passed")


def malformed(work):
    store = fixture(work, "malformed", MAGIC)
    path = store / "incidents.ktb"
    base = SEED.rows[0]
    duplicate = (2, *base[1:])
    path.write_bytes(encode(Table(COLUMNS, (base, duplicate))))
    rejected(store, "capture-crash", "44", "p3code", "11", reason="store: duplicate open reports")
    path.write_bytes(encode(Table(COLUMNS, ((*base[:7], 0, *base[8:]),))))
    rejected(store, "capture-crash", "44", "p3code", "11", reason="store: invalid report count")
    rejected(store, "dismiss-incident", "1", "0", reason="store: invalid report count")
    path.write_bytes(encode(Table(COLUMNS, ((2**63-1, *base[1:]),))))
    rejected(store, *CRASH, reason="store: report ids exhausted")
    path.write_bytes(encode(SEED))
    # A missing required field must not be retired by compaction.
    bad = Put("incidents", 1, (*base[:2], None, *base[3:]))
    (store / "log.ktl").write_bytes(MAGIC + record([bad]))
    rejected(store, "compact", reason="store: unexpected null in change")
    assert path.read_bytes() == encode(SEED)


def together(store, commands):
    with ExitStack() as stack:
        with (store / "lock").open("a+b") as gate:
            fcntl.flock(gate, fcntl.LOCK_EX)
            children = [stack.enter_context(process(STORE, store, *args)) for args in commands]
        results = []
        for child in children:
            data, error = child.communicate(timeout=15)
            results.append((child.returncode, data, error))
        return results


def races(work):
    store = fixture(work, "races", MAGIC)
    reader = ("table", "incidents", "1")
    writers = [("capture-crash", str(i), "editor", "SIGABRT") for i in range(1, 5)]
    results = together(store, [*writers, reader, ("compact",)])
    assert all(code == 0 and not err for code, _, err in results)
    assert sorted(parse(data.decode()).rows[0] for _, data, _ in results[:4]) == [(1, i) for i in range(1, 5)]
    visible = parse(results[4][1].decode()).rows
    if visible:
        seen, = visible
        assert results[seen[5]-1][1] == f"id occurrences\n1 {seen[7]}\n".encode()
    initial, = state(store).rows
    assert initial[7] == 4 and results[initial[5]-1][1].endswith(b"1 4\n")
    close = ("dismiss-incident", "1", "4")
    capture, dismiss = together(store, [CRASH, close])
    assert capture[0] == 0
    final = state(store)
    if dismiss[0] == 0:
        assert [(r[0], r[7], r[10]) for r in final.rows] == [(1, 4, "closed"), (2, 1, "open")]
    else:
        assert dismiss == (2, b"", STALE)
        assert [(r[0], r[7], r[10]) for r in final.rows] == [(1, 5, "open")]
    current = final.rows[-1]
    close = ("dismiss-incident", str(current[0]), str(current[7]))
    pair = sorted(together(store, [close, close]))
    assert pair[0][0] == 0 and pair[1] == (2, b"", STALE)
    assert all(r[10] == "closed" for r in state(store).rows)
    checkpoint(store, state(store))


def interrupted(work):
    tool = instrument(work)
    for step in range(8):
        store = fixture(work, f"interrupt-{step}", MAGIC)
        accepted(run(store, *CRASH))
        accepted(run(store, "dismiss-incident", "1", "1"))
        accepted(run(store, *CRASH))
        expected = state(store)
        with process(tool, store, "compact") as child:
            pause(child, step)
            child.kill()
            child.wait(timeout=10)
        assert state(store) == expected
        assert accepted(run(store, *CRASH)) == (2, 2)
        checkpoint(store, state(store))
    print("incidents: races and eight interrupted replacements passed")


if __name__ == "__main__":
    with tempfile.TemporaryDirectory(dir=os.environ["STORE_TMP"]) as directory:
        root = Path(directory)
        rust(root)
        old_sources(root)
        limits(root)
        prefixes(root)
        malformed(root)
        races(root)
        interrupted(root)
