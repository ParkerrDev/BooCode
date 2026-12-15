"""Interrupt a disposable build at each durable replacement boundary."""
from contextlib import closing, contextmanager
import fcntl
import os
from pathlib import Path
import select
import signal
import sqlite3
import subprocess
import tempfile

from compact import BASE, COMMITS, KEYS, LOG, NAMES, compact, fixture, verify_images
from freeze_revisions import snapshot
from replay import HERE, KERN, MAGIC, STORE, Delete, Put, Table, apply, decode, encode, record, render, run
from writes import image, tables


def refused(store, reason):
    before = snapshot(store), image(store)
    inodes = {p: p.lstat().st_ino for p in store.iterdir() if p.name != "lock"}
    p = run(store, "compact")
    assert p.returncode == 2 and not p.stdout and reason in p.stderr, p
    assert (snapshot(store), image(store)) == before
    assert {p: p.lstat().st_ino for p in store.iterdir() if p.name != "lock"} == inodes


# One legal native row, followed by column changes to exercise both
# sides of the SQLite CHECKs. The shipped schema decides each outcome.
def value_samples():
    top = 2**63 - 1
    model = "🎵" * 32768
    effort = "e\u0301" * 128
    flag = (1, -1, 2)
    version = (top, 0, -1)
    yield "threads", (1, 1, None, "title", "Codex", "idle", None), {
        5: ("running", "stopped", "failed", "Idle", "", "idle ")}
    yield "messages", (1, 1, "user", "text", None), {
        2: ("assistant", "error", "bot", "userx", "User")}
    yield "message_versions", (1, 1), {1: version}
    yield "context_versions", (1, 1), {1: version}
    yield "live_turns", (1, "turn", 0, 0), {2: flag, 3: flag}
    yield "conversation_branches", (3, 1, 2, 1, 0, "branch"), {
        1: (2, 3), 2: (1, 3, 0), 5: ("resend", "regenerate", "branch ", "fork")}
    yield "transfer_details", (1, None, None, None, None), {
        1: (model, model + "a"), 2: (0, 32, -1, 33), 3: (0, 2**27, -1, 2**27+1),
        4: (0, 1024, -1, 1025)}
    yield "prompt_models", (1, "Codex", None, None), {
        2: (model, model + "a"), 3: (effort, effort + "a")}
    yield "harness_modes", (1, "codex", 0), {1: ("claude", "Codex", "unknown"), 2: flag}
    yield "reply_context", (1, 0, 0), {1: (-1, 100000000, 100000001), 2: flag}
    yield "reply_usage", (1, 1, "m", "codex", -1, *([None] * 6)), {
        c: (0, top, -1, -2**63) for c in range(5, 11)}


def accepted(db, name, columns, row):
    marks = ",".join("?" for _ in columns)
    try:
        db.execute(f"INSERT INTO {name}({','.join(columns)}) VALUES({marks})", row)
        return True
    except sqlite3.IntegrityError as exc:
        assert exc.sqlite_errorname == "SQLITE_CONSTRAINT_CHECK", (name, exc)
        return False
    finally:
        db.rollback()


def input_probe(work):
    # Send the raw inspector through the same checked read used by the app
    # so every value has a direct oracle, independent of workflow coverage.
    source = (HERE / "store.kn").read_text()
    raw = "dump_table(keyed_table(n,k,0))"
    assert source.count(raw) == 1
    task, tool = work / "checked.kn", work / "checked"
    task.write_text(source.replace(raw, "dump_table(keyed_table(n,k,1))"))
    subprocess.run([os.environ["SLOP"], "build", task, "--include", KERN,
                    "--io", "--files", "-o", tool], check=True, timeout=60)
    return tool


def checked(tool, store, name, valid):
    p = subprocess.run([tool, store, "table", name, "1"], capture_output=True, timeout=10)
    if valid:
        assert p.returncode == 0 and p.stdout and not p.stderr, (name, p.stderr)
    else:
        assert p.returncode == 2 and not p.stdout and b"invalid" in p.stderr, (name, p.stderr)


def value_checks(work):
    probe = input_probe(work)
    # Build only the real table declarations. Keep foreign keys and app
    # triggers outside this row-local comparison.
    with closing(sqlite3.connect(":memory:")) as schema, closing(sqlite3.connect(":memory:")) as db:
        schema.executescript((HERE.parents[1] / "src/schema.sql").read_text())
        db.execute("PRAGMA foreign_keys=OFF")
        store = fixture(work, "values", None)
        log = store / "log.ktl"
        prefix = MAGIC + record([Put("prompts", 1, (1, "must not publish early"))])
        good = bad = 0
        for name, base, variants in value_samples():
            db.execute(schema.execute("SELECT sql FROM sqlite_schema WHERE name=?", (name,)).fetchone()[0])
            image_path = store / (name + ".ktb")
            columns = decode(image_path.read_bytes()).columns
            assert accepted(db, name, columns, base)
            first = encode(Table(columns, (base,)))
            reset = record([Put(name, 1, base)])
            for col, values in variants.items():
                for value in values:
                    row = (*base[:col], value, *base[col+1:])
                    entry = record([Put(name, 1, row)])
                    image_path.write_bytes(first)
                    if accepted(db, name, columns, row):
                        log.write_bytes(MAGIC + entry)
                        checked(probe, store, name, True)
                        compact(store)
                        assert decode(image_path.read_bytes()).rows == (row,)
                        log.write_bytes(MAGIC + reset)
                        checked(probe, store, name, True)
                        compact(store)
                        assert decode(image_path.read_bytes()).rows == (base,)
                        good += 1
                        continue
                    # A later valid replacement cannot hide a bad committed
                    # value. A valid table earlier in the batch must survive.
                    for suffix in (b"", reset):
                        log.write_bytes(prefix + entry + suffix)
                        checked(probe, store, name, False)
                        refused(store, b"invalid stored value")
                    image_path.write_bytes(encode(Table(columns, (row,))))
                    log.write_bytes(prefix + reset)
                    checked(probe, store, name, False)
                    refused(store, b"invalid stored value")
                    bad += 1
            image_path.write_bytes(first)
        assert good > 0 and bad > 0
        print(f"recovery: reads and compaction preserved {good} SQLite values, refused {bad} violations in three positions")


def repeated_text(work):
    # One dictionary entry can serve many rows. A new literal must still
    # be checked even when it has the same byte length as its predecessor.
    store = fixture(work, "repeated", None)
    log = store / "log.ktl"
    for name, base, c, bad in (
        ("messages", (1, "assistant", "a", None), 2, "assistann"),
        ("prompt_models", ("Codex", None, "é" * 256), 3, "é" * 255 + "ab"),
        ("transfer_details", ("🎵" * 32768, None, None, None), 1, "🎵" * 32767 + "éé"),
    ):
        table = store / (name + ".ktb")
        columns = decode(table.read_bytes()).columns
        rows = tuple((k, *base) for k in range(1, 17))
        end = (*rows[-1][:c], bad, *rows[-1][c+1:])
        assert len(bad.encode()) == len(rows[-1][c].encode())
        table.write_bytes(encode(Table(columns, (*rows[:-1], end))))
        log.write_bytes(MAGIC + record([Put(name, 1, rows[-1])]))
        refused(store, b"invalid stored value")
        table.write_bytes(encode(Table(columns, rows)))
        compact(store)
        assert decode(table.read_bytes()).rows == rows
    print("recovery: repeated roles and Unicode limits, equal-byte bad final literals refused")


def guarded_paths(work):
    from turns import prepare

    # Write valid data, then swap in only one damaged image or log frame.
    # Check raw recovery access and refuse use before application output.
    cases = [
        ("messages", (1, 1, "user", "saved", None), 2, "unknown", ("edit", "1")),
        ("threads", (1, 1, None, "saved", "Codex", "idle", None), 5, "gone", ("save-layout", "1")),
        ("message_versions", (1, 1), 1, 0, ("edit", "1")),
        ("context_versions", (1, 1), 1, -1, ("edit", "1")),
        ("live_turns", (1, "turn", 0, 0), 3, 2, ("begin", "61")),
        ("reply_context", (1, 1, 0), 1, -1, ("desktop-view",)),
        ("harness_modes", (1, "codex", 0), 2, 3, ("harness", "codex", "lean")),
        ("panes", (0, 1), 0, 4, ("layout",)),
        ("transfer_details", (1, None, 0, None, None), 2, 33, ("begin", "61")),
        ("prompt_models", (1, "Codex", None, "ok"), 3, "é" * 257, ("begin", "61")),
        ("messages", (1, 1, "user", "saved", None), 3, None, ("messages", "1")),
    ]
    for i, (name, base, col, bad, args) in enumerate(cases):
        store, _ = prepare(work, f"guard-{i}")
        table = store / f"{name}.ktb"
        log = store / "log.ktl"
        original = decode(table.read_bytes())
        # Preserve other messages and threads referenced by the rest of the workspace.
        rest = tuple(row for row in original.rows if row[0] != base[0]) if name in ("messages", "threads") else ()
        clean = encode(Table(original.columns, (base, *rest)))
        invalid = (*base[:col], bad, *base[col+1:])
        dirty = encode(Table(original.columns, (invalid, *rest)))
        put = record([Put(name, 1, invalid)])
        reset = record([Put(name, 1, base)])
        if name == "panes":
            reset = record([Delete(name, (bad,)), Put(name, 1, base)])
        for body, frames in ((dirty, b""), (dirty, reset), (clean, put), (clean, put + reset)):
            table.write_bytes(body)
            log.write_bytes(MAGIC + frames)
            raw = run(store, "table", name, "1")
            assert raw.returncode == 0 and raw.stdout and not raw.stderr, (name, raw)
            before = snapshot(store), image(store)
            p = run(store, *args, data=b"replacement")
            assert p.returncode == 2 and not p.stdout and b"invalid" in p.stderr, (name, args, p)
            assert (snapshot(store), image(store)) == before, name
        table.write_bytes(clean)
        log.write_bytes(MAGIC)
        p = run(store, *args, data=b"replacement")
        assert p.returncode == 0 and not p.stderr, (name, args, p)
        if args[0] not in ("desktop-view", "layout", "messages"):
            assert image(store) != MAGIC, name
    print(f"recovery: {len(cases)} application paths refused bad images, puts and hidden values before use")


def value_race(work):
    from turns import prepare

    # The writer holding the lock installs a well-formed frame with a bad
    # status after each client starts. Validation must see the locked bytes.
    store, _ = prepare(work, "row-race")
    gate = store / "lock"
    log = store / "log.ktl"
    put = Put("threads", 1, (1, 1, None, "same shape", "Codex", "future", None))
    for command in (("workspace-id",), ("threads",), ("save-layout", "1")):
        log.write_bytes(MAGIC)
        with gate.open("a+b") as lock:
            fcntl.flock(lock, fcntl.LOCK_EX)
            with process(STORE, store, *command) as child:
                blocked(child)
                log.write_bytes(MAGIC + record([put]))
                before = snapshot(store), image(store)
                fcntl.flock(lock, fcntl.LOCK_UN)
                out, err = child.communicate(timeout=5)
                assert (child.returncode, out, err) == (2, b"", b"store: invalid stored value\n")
                assert (snapshot(store), image(store)) == before
                assert not (store / "sync-id").exists()
    print("recovery: three shape-preserving updates under the writer lock stopped use")


def damaged(work):
    store = fixture(work, "damage")
    path = store / "log.ktl"
    setup = MAGIC + record(COMMITS[0])
    for offset in (4, 8, 12, 16, len(setup) - 1):
        data = bytearray(LOG)
        data[offset] ^= 1
        path.write_bytes(data)
        refused(store, b"damaged record before committed data")
    for offset in (4, 8, 12, 16, len(setup) - 1):
        data = bytearray(setup)
        data[offset] ^= 1
        path.write_bytes(data)
        refused(store, b"suspect final record")
    path.write_bytes(b"KTL2" + LOG[4:])
    refused(store, b"newer format")
    # The later valid put must not hide an invalid change.
    valid = Put("prompts", 1, (1, "valid"))
    for bad, reason in (
        (Delete("unknown", (1,)), b"Incompatible workspace format"),
        (Delete("projects", (1,)), b"unsupported table"),
        (Delete("prompts", ("unexpected",)), b"Incompatible workspace format"),
        (Put("prompts", 2, (1, "wide")), b"Incompatible workspace format"),
        (Put("prompts", 1, (1,)), b"Incompatible workspace format"),
        (Put("prompts", 1, (1, b"raw")), b"Incompatible workspace format"),
        (Put("prompts", 1, (1, None)), b"unexpected null"),
    ):
        path.write_bytes(LOG + record([bad, valid]))
        refused(store, reason)
    path.write_bytes(LOG)
    table = store / "thread_speed.ktb"
    original = table.read_bytes()
    for bad, reason in (
        (original[:-1] + bytes([original[-1] ^ 1]), b"checksum mismatch"),
        (encode(Table(("thread", "other"), ())), b"Incompatible workspace format"),
        (encode(Table(("thread", "tier"), ((1, 3),))), b"Incompatible workspace format"),
        (encode(Table(("thread", "tier"), ((1, None),))), b"null in table"),
        (encode(Table(("thread", "tier"), ((2, "a"), (1, "b")))), b"keys out of order"),
    ):
        table.write_bytes(bad)
        refused(store, reason)
    table.unlink()
    refused(store, b"missing compaction table")
    for target in (table, path):
        saved = target.with_suffix(".saved")
        if target == table:
            saved.write_bytes(original)
        else:
            target.rename(saved)
        target.symlink_to(saved)
        refused(store, b"regular workspace file")
        assert target.is_symlink()
        target.unlink()
        target.hardlink_to(saved)
        refused(store, b"unsafe compaction target")
        saved.unlink()


def stale(work):
    store = fixture(work, "stale")
    first = store / ".compact.0"
    first.write_bytes(b"left over")
    second = store / ".compact.1"
    second.symlink_to("log.ktl")
    (store / ".compact.2").mkdir()
    for i in range(3, 64):
        (store / f".compact.{i}").touch()
    refused(store, b"too many stale")
    (store / ".compact.63").unlink()
    compact(store)
    verify_images(store, apply(BASE, COMMITS, KEYS))
    assert first.read_bytes() == b"left over" and second.readlink() == Path("log.ktl")
    assert not (store / ".compact.63").exists()


def instrument(work, source=None):
    # Only the test binary waits for a byte after each operation. The
    # original command, file descriptors, lock and durable writes run as usual.
    if source is None:
        source = (HERE / "store.kn").read_text()
    start = source.index("  proc publish_stage(")
    end = source.index("  proc compact_cmd(")
    lines = source[start:end].splitlines(keepends=True)
    steps = ("try sync(fd)", "try rename(", "try sync(directory)", "write(fd,", "blob_output(fd,")
    matches = [i for i, line in enumerate(lines) if line.strip().startswith(steps)]
    assert len(matches) == len(steps)
    for i, step in zip(matches, steps, strict=True):
        assert lines[i].strip().startswith(step)
        lines[i] += '''    write(1,head,0,put(head,0,"."));
    if read(0,head,0,1)!=1 { fail("missing test acknowledgement"); }
'''
    task, tool = work / "interrupt.kn", work / "interrupt"
    task.write_text(source[:start] + "".join(lines) + source[end:])
    subprocess.run([os.environ["KERN"], "build", task, "--include", KERN,
                    "--io", "--files", "--no-solver", "-o", tool], check=True, timeout=60)
    return tool


@contextmanager
def process(tool, store, *args):
    with subprocess.Popen([tool, store, *args], stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                          stderr=subprocess.PIPE, bufsize=0) as child:
        try:
            yield child
        finally:
            if child.poll() is None:
                child.kill()
            child.wait(timeout=10)


def pause(child, step):
    if step:
        child.stdin.write(b"+" * step)
    for _ in range(step + 1):
        assert select.select([child.stdout], [], [], 10)[0], step
        assert child.stdout.read(1) == b".", step


def interrupted(work, tool):
    expected = apply(BASE, COMMITS, KEYS)
    total = 4 * (len(NAMES) + 1)
    for step in range(total):
        with tempfile.TemporaryDirectory(dir=work) as folder:
            store = fixture(Path(folder), "restart")
            old = {p: p.stat().st_ino for p in store.glob("*.ktb")}
            with process(tool, store, "compact") as child:
                pause(child, step)
                child.kill()
                assert child.wait(timeout=10) == -signal.SIGKILL
            installed = sum(p.stat().st_ino != ino for p, ino in old.items())
            assert installed == min(len(NAMES), (step + 2) // 4), step
            assert image(store) == (LOG if step < total - 2 else MAGIC), step
            staged = store / ".compact.0"
            assert staged.exists() == (step % 4 < 2), step
            if staged.exists():
                saved = staged.read_bytes()
            tables(store, expected)
            compact(store)
            verify_images(store, expected)
            if step % 4 < 2:
                assert staged.read_bytes() == saved
    print(f"recovery: {total} interrupted table and log replacements passed")


def attachment_rows(contents):
    return tuple((i, 1, f"file{i}", f"{i}.bin", "application/octet-stream", len(data or b""), data)
                 for i, data in enumerate(contents, start=1))


def binary_history(work):
    # The first and second log literals match a later and an earlier
    # image literal respectively. Another file loses its first reference.
    root = fixture(work, "binary-input", None)
    original = snapshot(root)
    page = bytes(range(256)) * 256
    big = page * 16 + b"tail"
    small = page[:-1]
    files = (None, small, big, big, None, b"x", b"", b"", None, b"\0\xff")
    name = "attachments"
    base = Table(decode(original[name]).columns, attachment_rows(files))
    original[name] = encode(base)
    new = attachment_rows((small, small, big, big, big, small[:-1]+b"y",
                           b"", None, None, b"\0\xff", b"\0\xff"))
    changes = [Put("prompts", 1, (1, "before")), Delete(name, (3,)),
               *(Put(name, 1, new[i]) for i in (0, 4, 5, 7, 10)),
               Put("disabled", 1, (1, "after"))]
    tables_in = {key: decode(original[key]) for key in ("prompts", name, "disabled")}
    result = apply(tables_in, [changes], dict.fromkeys(tables_in, 1))
    final = original | {key: encode(value) for key, value in result.items()}
    return original, MAGIC + record(changes), final


def binary_interruptions(work):
    original, log, final = binary_history(work)
    source = (HERE / "store.kn").read_text()
    mark = "    blob_written=blob_written+blob_end;"
    assert source.count(mark) == 1
    # Stop after the first 64 KiB while the new image is still incomplete.
    probe = source.replace(mark, """    if blob_written==0 {
      write(1,head,0,put(head,0,"."));
      if read(0,head,0,1)!=1 { fail("missing test acknowledgement"); }
    }
""" + mark)
    tool = instrument(work, probe)
    for step in range(17):
        with tempfile.TemporaryDirectory(dir=work) as folder:
            store = fixture(Path(folder), "restart", log)
            path = store / "attachments.ktb"
            path.write_bytes(original["attachments"])
            with process(tool, store, "compact") as child:
                pause(child, step)
                child.kill()
                assert child.wait(timeout=10) == -signal.SIGKILL
            expected = original.copy()
            for key, at in (("prompts", 2), ("attachments", 7), ("disabled", 11)):
                if step >= at:
                    expected[key] = final[key]
            assert snapshot(store) == expected, step
            assert image(store) == (log if step < 15 else MAGIC), step
            staged = store / ".compact.0"
            leftover = staged.read_bytes() if staged.exists() else None
            if step == 4:
                assert leftover == final["attachments"][:65536]
            if step in (5, 6):
                assert leftover == final["attachments"]
            compact(store)
            assert snapshot(store) == final and image(store) == MAGIC, step
            if leftover is not None:
                assert staged.read_bytes() == leftover
    # Simulate a writer ignoring the workspace lock and mutating the
    # pinned input in place after the first output page. The source
    # needs repair, but the compactor must never publish its own copy.
    store = fixture(work, "interference", log)
    path = store / "attachments.ktb"
    raw = original["attachments"]
    path.write_bytes(raw)
    with process(tool, store, "compact") as child:
        pause(child, 4)
        offset = raw.index(b"tail", 1 << 20)
        altered = raw[:offset] + b"T" + raw[offset+1:]
        with path.open("r+b") as stream:
            stream.seek(offset)
            stream.write(b"T")
        output, error = child.communicate(b"+", timeout=10)
        assert (child.returncode, output, error) == (2, b"", b"store: attachment changed\n"), error
    assert path.read_bytes() == altered and image(store) == log
    path.write_bytes(raw)
    compact(store)
    assert snapshot(store) == final and image(store) == MAGIC
    print("recovery: 17 interrupted binary writes and replacements plus a changed source during publication")


def binary_variants(work):
    store = fixture(work, "binary-cases", None)
    path = store / "attachments.ktb"
    log = store / "log.ktl"
    keys = {"attachments": 1}
    columns = decode(path.read_bytes()).columns
    edge = bytes(range(256)) * 4096
    values = (None, b"", b"\x00", b"a"*63, b"b"*64, b"c"*8191, b"d"*8192,
              edge[:65535], edge[:65536], edge[:65537], edge+b"e")
    count = 0
    for initial in ((), (None,)*11, values[:-1], values):
        base = Table(columns, attachment_rows(initial))
        for new in ((), (None,)*11, values, values[::-1], (*values[:9], b"", b"x")):
            change = [Put("attachments", 1, row) for row in attachment_rows(new)]
            change.extend(Delete("attachments", (i+1,)) for i in range(len(new), len(initial)))
            if not change:
                continue
            path.write_bytes(encode(base))
            frame = MAGIC + record(change)
            expected = apply({"attachments": base}, [change], keys)["attachments"]
            for _ in range(2):
                log.write_bytes(frame)
                compact(store)
                assert path.read_bytes() == encode(expected) and image(store) == MAGIC
                count += 1
    with tempfile.TemporaryDirectory(dir=work) as case:
        original, frame, final = binary_history(Path(case))
    log.write_bytes(frame)
    broken = bytearray(original["attachments"])
    broken[-5] ^= 1
    path.write_bytes(broken)
    refused(store, b"checksum")
    path.write_bytes(original["attachments"])
    log.write_bytes(frame + record([Put("reply_context", 1, (2, -1, 0))]))
    refused(store, b"invalid stored value")
    assert not list(store.glob(".compact.*"))
    log.write_bytes(frame)
    compact(store)
    assert snapshot(store) == final
    print(f"recovery: {count} binary compactions across size boundaries, empty and null columns, duplicate replay and two refusals")


def resume_write(work, tool):
    # Kill the compactor just after the log rename, then make a real
    # conditional undo the first operation after restart.
    setup = MAGIC + record(COMMITS[0])
    store = fixture(work, "resume", setup)
    steps = 4 * (len({op.table for op in COMMITS[0]}) + 1)
    with process(tool, store, "compact") as child:
        pause(child, steps - 2)
        child.kill()
        assert child.wait(timeout=10) == -signal.SIGKILL
    assert image(store) == MAGIC
    p = run(store, "undo", "2", "2")
    assert (p.returncode, p.stdout, p.stderr) == (0, b"", b"")
    expected = apply(BASE, COMMITS[:2], KEYS)
    tables(store, expected)
    compact(store)
    verify_images(store, expected)


def blocked(child):
    # A reader that bypassed the lock could fill its output pipe and
    # block there. Check for output as well as early termination.
    ready, _, _ = select.select([child.stdout, child.stderr], [], [], 0.1)
    assert not ready and child.poll() is None, child.args


def concurrent(work, tool):
    setup = MAGIC + record(COMMITS[0])
    store = fixture(work, "concurrent", setup)
    before = apply(BASE, COMMITS[:1], KEYS)
    after = apply(BASE, COMMITS[:2], KEYS)
    # Hold the exclusive lock across the first table rename.
    with process(tool, store, "compact") as child:
        pause(child, 2)
        with process(STORE, store, "table", "messages", "1") as reader, \
                process(STORE, store, "undo", "2", "2") as writer:
            blocked(reader)
            blocked(writer)
            remaining = 4 * (len({op.table for op in COMMITS[0]}) + 1) - 3
            assert child.communicate(b"+" * (remaining + 1), timeout=10) == (b"." * remaining, b"")
            assert child.returncode == 0
            answer, err = reader.communicate(timeout=10)
            assert reader.returncode == 0 and not err
            assert answer in [render(t["messages"]).encode() for t in (before, after)]
            assert writer.communicate(timeout=10) == (b"", b"") and writer.returncode == 0
    tables(store, after)
    compact(store)
    verify_images(store, after)

    # A waiting compactor must load the log after the preceding writer.
    waiting = fixture(work, "waiting", setup)
    with (waiting / "lock").open("a+b") as gate:
        fcntl.flock(gate, fcntl.LOCK_EX)
        with process(STORE, waiting, "compact") as child:
            blocked(child)
            (waiting / "log.ktl").write_bytes(setup + record(COMMITS[1]))
            fcntl.flock(gate, fcntl.LOCK_UN)
            assert child.communicate(timeout=10) == (b"", b"") and child.returncode == 0
    verify_images(waiting, after)


if __name__ == "__main__":
    with tempfile.TemporaryDirectory(dir=os.environ["STORE_TMP"]) as directory:
        work = Path(directory)
        value_checks(work)
        repeated_text(work)
        guarded_paths(work)
        value_race(work)
        damaged(work)
        stale(work)
        tool = instrument(work)
        interrupted(work, tool)
        resume_write(work, tool)
        concurrent(work, tool)
        binary_variants(work)
        binary_interruptions(work)
    print("recovery: damage, unsupported changes, stale files and concurrent access passed")
