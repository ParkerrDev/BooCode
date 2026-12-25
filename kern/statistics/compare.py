"""Compare imported and replayed tables against the frozen Rust answers."""
from binascii import crc32
import fcntl
from pathlib import Path
from random import Random
import shutil
from struct import pack
import subprocess
import sys
from time import time_ns

BIN, TREE = (Path(x).resolve() for x in sys.argv[1:3])
REF = Path(__file__).resolve().parent / "reference"
WORK = BIN.parent
CASES = [line.split() for line in (REF / "cases.txt").read_text().splitlines()]
DAY = ("day", "1710072900", "UTC")
sys.path.insert(0, str(TREE))
from forms.log import MAGIC, Delete, Put, record
from forms.storage import decode, encode
from forms.table import Table
from page_test import compare_page


def run(root, *args, code=0, verb="statistics"):
    p = subprocess.run([BIN, root, verb, *args], cwd=WORK, env={}, capture_output=True,
                       timeout=15)
    assert p.returncode == code, (args, p.returncode, p.stderr, p.stdout[:100])
    if code:
        assert not p.stdout
    else:
        assert not p.stderr and 0 < len(p.stdout) <= 1048576
    return p.stdout


def live_clock(root):
    for verb in ("statistics", "usage-page"):
        before = time_ns() // 10**9
        live = run(root, "day", "now", "UTC", verb=verb)
        after = time_ns() // 10**9
        assert live in (run(root, "day", str(stamp), "UTC", verb=verb)
                        for stamp in {before, after})
        for bad in ("Now", "now ", "now0", "2145916800"):
            run(root, "day", bad, "UTC", code=64, verb=verb)


def compare(root):
    for case, *args in CASES:
        want = (REF / f"{case}.out").read_bytes()
        got = run(root, *args)
        raw = run(root, *args, verb="usage-page")
        page = compare_page(want, raw)
        span = {"day": "24", "week": "7", "month": "30", "quarter": "90"}[args[0]]
        for tab in ("snapshot", "0", "1", "2", "3"):
            header = b"" if tab == "snapshot" else f"table usage_view {{\ntab\n{tab}\n}}\n".encode()
            assert run(root, span, tab, *args[1:], verb="usage-view") == header + raw
        if case == "day":
            assert page["by_provider"][-4:] == (
                ("cost only", None, 1, None, 1, 0, 1),
                ('retired "π"', None, 1, None, None, 0, 1),
                ("unknown", None, 1, None, None, 0, 1),
                ("zero", None, 1, 0, 0, 0, 0),
            )
        if want != got:
            for i, (a, b) in enumerate(zip(want.splitlines(), got.splitlines()), 1):
                assert a == b, (case, i, a, b)
            raise AssertionError((case, len(want), len(got)))


def replay(root):
    # Remove rows from all three images. The log must restore them and erase
    # a stale row, including when only part of a later transaction is present.
    inserts, updates, deletes = [], [], []
    for path in sorted(root.glob("*.ktb")):
        table = decode(path.read_bytes())
        inserts.extend(Put(path.stem, 1, row) for row in table.rows[::2])
        updates.append(Put(path.stem, 1, table.rows[1]))
        stale = (99999, *table.rows[0][1:])
        if path.stem == "reply_usage":
            stale = (99999, 99999, *stale[2:])
        deletes.append(Delete(path.stem, (99999,)))
        path.write_bytes(encode(Table(table.columns, (*table.rows[1::2], stale))))
    # Change the thread, context and usage date before restoring each row.
    first = []
    for put in updates:
        row = list(put.row)
        row[4 if put.table == "reply_usage" else 1] = 777
        first.append(Put(put.table, 1, tuple(row)))
    log = root / "log.ktl"
    prefix = MAGIC + record(first + inserts)
    log.write_bytes(prefix)
    assert run(root, *DAY) != (REF / "day.out").read_bytes()
    final = prefix + record(updates + deletes)
    tail = record([Delete("messages", (1,))])[:-1]
    log.write_bytes(final + tail)
    images = {p: p.read_bytes() for p in root.glob("*.kt*")}
    compare(root)
    assert all(p.read_bytes() == data for p, data in images.items())
    # A complete deletion should remove usage and first context via the join.
    log.write_bytes(final + record([Delete("messages", (1,))]))
    after = run(root, *DAY).splitlines()
    assert after[1].startswith(b"total 2 12 ") and b"first 0 1 0" in after
    broken = bytearray(final)
    broken[16] ^= 1
    log.write_bytes(broken)
    run(root, *DAY, code=2)


def changes(root):
    log = root / "log.ktl"
    row = (999, 1, "new", "claude", 1710072900, 0, 0, 0, 0, 0, None)
    for change in (Put("reply_usage", 2, row), Put("messages", 1, (1, 2)),
                   Put("reply_context", 1, (1, -1, 1)), Put("reply_context", 1, (1, 0, 2)),
                   Put("reply_usage", 1, (999, 1, "x"*201, *row[3:])),
                   Put("reply_usage", 1, (*row[:-1], -1)),
                   Put("reply_usage", 1, (*row[:-1], 10**12+1))):
        log.write_bytes(MAGIC + record([change]))
        run(root, *DAY, code=2)
    # A later replacement must not mask a negative measurement, even
    # outside the requested range. Neither output may include partial totals.
    for col in range(5, 11):
        bad = list(row)
        bad[4], bad[col] = 0, -1
        dirty = MAGIC + record([Put("reply_usage", 1, tuple(bad))])
        hidden = dirty + record([Put("reply_usage", 1, row)])
        for frames in (dirty, hidden):
            log.write_bytes(frames)
            for verb in ("statistics", "usage-page"):
                run(root, *DAY, code=2, verb=verb)
            run(root, "24", "0", *DAY[1:], code=2, verb="usage-view")
            assert log.read_bytes() == frames
    # Replaying a second physical row with the same logical key must not double spend.
    log.write_bytes(MAGIC + record([Put("reply_usage", 1, row), Put("reply_usage", 1, (1000, *row[1:]))]))
    run(root, *DAY, code=2)
    log.write_bytes(MAGIC + record([Put("reply_usage", 1, row)]))
    got = run(root, *DAY)
    assert b'model "claude" "new" 1 1 0 0 0 0 0 0 ~\n' in got
    # Isolate a future hour with unknown usage and an explicit free, zero-token reply.
    args = ("day", "1900000000", "UTC")
    for value in (None, 0):
        only = (999, 1, "solo", "isolated", 1900000000, *([value] * 6))
        context = Put("reply_context", 1, (1, 0, 0))
        log.write_bytes(MAGIC + record([Put("reply_usage", 1, only), context]))
        page = compare_page(run(root, *args), run(root, *args, verb="usage-page"))
        assert page["usage"][0][-3:] == (value, value, None)
        assert page["first_context"] == ((1, 0), (0, None))
        assert page["timeline"][-1][1:] == (1, value, value)
    # Long escaped labels would overflow the desktop buffer. No partial report is valid.
    overflow = [Put("reply_usage", 1, (1000+i, i+1, f"m{i}", "\x01"*4096, *row[4:]))
                for i in range(50)]
    log.write_bytes(MAGIC + record(overflow[:38]))
    assert len(run(root, *DAY, verb="usage-page")) > 917504
    for tab in ("snapshot", "0"):
        run(root, "24", tab, *DAY[1:], code=2, verb="usage-view")
    log.write_bytes(MAGIC + record(overflow))
    run(root, *DAY, code=2, verb="usage-page")
    run(root, *DAY, code=2)
    log.unlink()
    path = root / "reply_usage.ktb"
    data = path.read_bytes()
    path.write_bytes(data[:-1])
    run(root, *DAY, code=2)
    path.write_bytes(data)


def invalid(root):
    for args in ((), ("24", "0"), ("day", "0", "0"), ("024", "0", "0"),
                 ("24", "0", "-1"), ("24", "0", "1", "../etc"),
                 ("24", "0", "1", "UTC", "extra")):
        run(root, *args, code=64, verb="usage-view")
    for tab in ("-1", "4", "00", "", "snapshotx"):
        run(root, "24", tab, *DAY[1:], code=64, verb="usage-view")
    for args in ((), ("day",), ("year", "0"), ("week", "-1"), ("day", "2145916800"),
                 ("day", "9223372036854775808"), ("day", "bad"), (*DAY, "extra"),
                 ("day", "1", "../etc"), ("day", "1", ""), ("day", "1", "/etc/localtime")):
        run(root, *args, code=64)
    run(root, "day", "1", "Nonexistent/Zone", code=2)
    assert b'period "1969-12-31 01:00"\n' in run(root, "day", "0", "UTC")
    assert b'period "2037-12-31"\n' in run(root, "month", "2145916799", "UTC")
    # Never acquire a write lock, and wait for an existing exclusive owner.
    with (root / "lock").open("rb") as lock:
        fcntl.flock(lock, fcntl.LOCK_SH)
        run(root, *DAY)
        fcntl.flock(lock, fcntl.LOCK_EX)
        with subprocess.Popen([BIN, root, "statistics", *DAY], stdout=subprocess.PIPE,
                              stderr=subprocess.PIPE, env={}) as proc:
            try:
                proc.wait(timeout=.1)
                raise AssertionError("read through the writer lock")
            except subprocess.TimeoutExpired:
                fcntl.flock(lock, fcntl.LOCK_UN)
            got, err = proc.communicate(timeout=5)
            assert (proc.returncode, got, err) == (0, (REF / "day.out").read_bytes(), b"")


def varint(v):
    data = bytearray()
    while v >= 128:
        data.append(128 | (v & 127))
        v >>= 7
    data.append(v)
    return data


def large(path, n, data):
    # forms.table.Table stops at 65,536 rows. Use KTB1 delta runs and
    # repeated dictionary references to reach the native reader's limits.
    columns = decode((REF / "store" / path.name).read_bytes()).columns
    assert len(data) == len(columns)
    image = bytearray(b"KTB1") + bytes([len(columns)]) + varint(n)
    for name, item in zip(columns, data, strict=True):
        image += bytes([len(name)]) + name.encode()
        if item is None:
            image.append(0)
        elif isinstance(item, bytes):
            image += b"\x02" + varint(2*len(item)) + item + b"\x01"*(n-1)
        else:
            first, step = item
            image += b"\x05" + varint(first*2) + varint(n-1) + varint(step*2)
    path.write_bytes(image + pack("<I", crc32(image)))


def empty(root):
    for path in root.glob("*.ktb"):
        path.write_bytes(encode(Table(decode(path.read_bytes()).columns, ())))
    assert run(root, "month", "1500000000", "UTC") == (REF / "empty.out").read_bytes()
    # A new store can consist solely of replayed changes over untyped empty columns.
    ops = [Put(path.stem, 1, row) for path in sorted((REF / "store").glob("*.ktb"))
           for row in reversed(decode(path.read_bytes()).rows)]
    (root / "log.ktl").write_bytes(MAGIC + record(ops))
    compare(root)


def limits(root):
    n = 262144
    seq, high, zero = (1, 1), (10**12, 0), (0, 0)
    large(root / "messages.ktb", n+1, [seq, (7, 0), b"assistant", b"private", None])
    (root / "reply_context.ktb").write_bytes(encode(Table(("message", "tokens", "lean"), ())))
    data = [seq, seq, b"m", b"h", (1710072900, 0), high, high, high, high, zero, high]
    large(root / "reply_usage.ktb", n, data)
    answer = run(root, *DAY)
    total = n*10**12
    assert answer.splitlines()[1] == (
        f"total 1 {n} 0 0 {total} {total} {total} {total} 0 {4*total} ~ ~".encode())
    assert b"private" not in answer and f"point {4*total} 0".encode() in answer
    large(root / "reply_usage.ktb", n+1, data)
    run(root, *DAY, code=2)


def additional_dates(root, reference):
    # Use the real Rust clock conversion on times not in the frozen reports.
    rng = Random(1324)
    zones = [None, "UTC", "Europe/Berlin", "Asia/Kathmandu", "America/Los_Angeles", "Australia/Lord_Howe"]
    for zone in zones:
        env = dict(HOME=str(WORK / "home"), TMPDIR=str(WORK), PATH="")
        if zone:
            env["TZ"] = zone
        for span, stamp in (("day", 1710072900-1), ("day", 1730624400),
                            ("week", 1710072900+1), ("month", 951782400),
                            ("quarter", rng.randrange(1710072900, 1715000000))):
            args = [span, str(stamp)]
            rust = subprocess.run([reference, WORK / "state", *args], env=env, cwd=WORK / "project",
                                  capture_output=True, check=True, timeout=10)
            if zone:
                args.append(zone)
            assert run(root, *args) == rust.stdout, args
    print("ok   statistics (30 additional local-time comparisons with Rust)")


assert {p.stem for p in REF.glob("*.out")} == {case for case, *_ in CASES}
base = shutil.copytree(REF / "store", WORK / "tables")
compare(base)
live_clock(base)
if len(sys.argv) == 4:
    additional_dates(base, Path(sys.argv[3]).resolve())
invalid(base)
changes(base)
replay(shutil.copytree(base, WORK / "replay"))
empty(shutil.copytree(base, WORK / "empty"))
limits(base)
print(f"ok   statistics ({len(CASES)} Rust reports on images and replay, locking, corruption and bounds)")
