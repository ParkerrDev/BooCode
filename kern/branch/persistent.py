"""Exercise the branch-enabled store through independent native CLI invocations."""
from contextlib import ExitStack
from dataclasses import dataclass
import fcntl
import os
from pathlib import Path
import select
import shutil
import signal
from struct import unpack_from
import subprocess
import sys
import tempfile

HERE = Path(__file__).resolve().parent
sys.path[:0] = [str(HERE.parent / "store"), str(HERE.parent / "core")]
from branches import REF, compare, fields, rejected
from recovery import instrument, pause, process
from replay import MAGIC, STORE, Delete, Put, Table, apply, decode, encode, read, record, render

BASE = {p.stem: decode(p.read_bytes()) for p in REF.glob("*.ktb")}
KEYS = dict.fromkeys(BASE, 1)


@dataclass(frozen=True)
class Call:
    args: tuple
    body: bytes
    thread: int
    output: bytes
    changes: tuple
    views: tuple


def arguments(request):
    verb, target, version, other, flag = unpack_from("<5q", request)
    body = b""
    if len(request) > 40:
        body, = fields(request[40:])
    name = ("branch", "retry", "snapshot", "rewind", "rewind-checked")[verb]
    if verb < 2 and len(request) > 40:
        name += "-edit"
    args = [name, str(target)]
    if verb in (0, 1) and flag:
        args.append(str(version))
    if verb == 2 and flag:
        args.append(str(other))
    if verb == 4:
        args.extend(map(str, (other, version, flag)))
    return tuple(args), body


def answer(result):
    thread, = unpack_from("<q", result)
    if not thread:
        return thread, result[8:]
    size, = unpack_from("<I", result, 8)
    prompt = result[12:12 + size].decode()
    count, = unpack_from("<I", result, 12 + size)
    at = 16 + size
    rows = [(thread, prompt or None, None, None, None, None)]
    for _ in range(count):
        values = []
        for _ in range(3):
            n, = unpack_from("<I", result, at)
            values.append(result[at + 4:at + 4 + n].decode())
            at += 4 + n
        amount, = unpack_from("<I", result, at)
        at += 4
        rows.append((thread, None, *values, amount))
    assert at == len(result)
    table = Table(tuple("thread prompt token name mime size".split()), tuple(rows))
    return thread, render(table).encode()


def trace():
    expected = read((REF / "expected.ktl").read_bytes())
    assert not expected.torn
    transactions = iter(expected.transactions)
    views = iter(fields((REF / "views.out").read_bytes()))
    calls = []
    for request, result in zip(fields((REF / "calls.in").read_bytes()),
                               fields((REF / "calls.out").read_bytes()), strict=True):
        args, body = arguments(request)
        thread, output = answer(result)
        reads = (next(views), next(views)) if thread else ()
        calls.append(Call(args, body, thread, output, next(transactions) if thread else (), reads))
    assert next(views, None) is None
    assert next(transactions, None) is None
    return calls


def fixture(work, name):
    path = work / name
    path.mkdir()
    for p in REF.glob("*.ktb"):
        shutil.copyfile(p, path / p.name)
    # The branch oracle exports thread content separately from its two projects.
    shutil.copyfile(HERE.parent / "store/reference/store/projects.ktb", path / "projects.ktb")
    return path


def image(path):
    return {p.name: p.read_bytes() for p in path.iterdir() if p.name != "lock"}


def log_bytes(path):
    log = path / "log.ktl"
    return log.read_bytes() if log.exists() else b""


def invoke(path, *args, body=b""):
    return subprocess.run([STORE, path, *args], input=body, capture_output=True, timeout=15)


def check_response(p, expected):
    if (p.returncode, p.stdout, p.stderr) != (0, expected, b""):
        raise AssertionError((p.args, p.returncode, p.stdout[:240], p.stderr, expected[:240]))


def check_log(path, prefix, expected):
    data = log_bytes(path)
    assert data.startswith(prefix)
    log = read(MAGIC + data[len(prefix):])
    assert not log.torn and len(log.transactions) == len(expected)
    for actual, wanted in zip(log.transactions, expected, strict=True):
        compare(actual, wanted)


def reopened(path, tables, names):
    for name in names:
        check_response(invoke(path, "table", name, "1"), render(tables[name]).encode())


def projection(path, call):
    threads, messages = call.views
    check_response(invoke(path, "threads"), threads)
    check_response(invoke(path, "messages", str(call.thread)), messages)


def step(path, current, call):
    before = image(path)
    p = invoke(path, *call.args, body=call.body)
    if not call.thread:
        rejected(p, call.output)
        assert image(path) == before
        return current
    check_response(p, call.output)
    check_log(path, before.get("log.ktl", MAGIC), [call.changes])
    wanted = apply(current, [call.changes], KEYS)
    reopened(path, wanted, {c.table for c in call.changes})
    projection(path, call)
    return wanted


def compact(path, expected):
    check_response(invoke(path, "compact"), b"")
    assert log_bytes(path) == MAGIC
    for name, table in expected.items():
        assert (path / f"{name}.ktb").read_bytes() == encode(table), name


def history(work, calls):
    path = fixture(work, "history")
    current = BASE
    for i, call in enumerate(calls):
        current = step(path, current, call)
        if i < 4:
            compact(path, current)
            reopened(path, current, current)
    compact(path, current)
    reopened(path, current, current)
    print(f"ok   {len(calls)} persistent branch calls and 5 compactions")


def race(work, name, calls, at):
    path = fixture(work, name)
    pair = calls[at:at + 2]
    a, b = pair
    assert (a.args, a.body) == (b.args, b.body)
    prior = [call.changes for call in calls[:at] if call.thread]
    prefix = MAGIC + b"".join(map(record, prior))
    with ExitStack() as stack:
        gate = stack.enter_context((path / "lock").open("a+b"))
        fcntl.flock(gate, fcntl.LOCK_EX)
        children = []
        for call in pair:
            child = subprocess.Popen([STORE, path, *call.args], stdin=subprocess.PIPE,
                                     stdout=subprocess.PIPE, stderr=subprocess.PIPE)
            stack.enter_context(child)
            stack.callback(child.kill)
            child.stdin.write(call.body)
            child.stdin.close()
            children.append(child)
        pipes = [pipe for child in children for pipe in (child.stdout, child.stderr)]
        for mode in (fcntl.LOCK_EX, fcntl.LOCK_SH):
            if mode == fcntl.LOCK_SH:
                # Commit history while both requests wait. Each writer must
                # observe it, and a shared lock still excludes writers.
                (path / "log.ktl").write_bytes(prefix)
                fcntl.flock(gate, mode)
            assert not select.select(pipes, [], [], 0.1)[0]
            assert all(child.poll() is None for child in children)
        assert log_bytes(path) == prefix
        fcntl.flock(gate, fcntl.LOCK_UN)
        results = [(p.wait(timeout=15), p.stdout.read(), p.stderr.read()) for p in children]
    expected = [(0, c.output, b"") if c.thread else (2, b"", c.output + b"\n") for c in pair]
    assert sorted(results) == sorted(expected), (name, results)
    committed = [c.changes for c in pair if c.thread]
    check_log(path, prefix, committed)
    reopened(path, apply(BASE, prior + committed, KEYS), BASE)
    projection(path, b if b.thread else a)


def refused(path, args, body=b"", error=None):
    before = image(path)
    p = invoke(path, *args, body=body)
    if error is not None:
        rejected(p, error)
    else:
        assert p.returncode != 0 and not p.stdout and p.stderr, (p.args, p.returncode)
    assert image(path) == before, args


def short_write(work, calls, at):
    import resource
    import signal

    path = fixture(work, f"short-{at}")
    prior = [c.changes for c in calls[:at] if c.thread]
    current = apply(BASE, prior, KEYS)
    before = MAGIC + b"".join(map(record, prior))
    (path / "log.ktl").write_bytes(before)
    call = calls[at]
    # Only the child gets this smaller file size limit. The real append
    # writes a header and part of the transaction, then runs out of room.
    def limit_child():
        signal.signal(signal.SIGXFSZ, signal.SIG_IGN)
        limit = len(before) + 35
        resource.setrlimit(resource.RLIMIT_FSIZE, (limit, limit))

    p = subprocess.run([STORE, path, *call.args], input=call.body, capture_output=True,
                       preexec_fn=limit_child, timeout=15)
    assert p.returncode != 0 and not p.stdout
    torn = log_bytes(path)
    assert torn.startswith(before) and len(torn) == len(before) + 35
    assert read(torn).torn and read(torn).valid == len(before)
    reopened(path, current, current)
    stale = next(c for c in calls if b"another client" in c.output and c.args[1] == "2")
    refused(path, stale.args, stale.body, stale.output)
    check_response(invoke(path, *call.args, body=call.body), call.output)
    check_log(path, before, [call.changes])
    reopened(path, apply(current, [call.changes], KEYS), current)
    projection(path, call)


def failures(work, calls):
    path = fixture(work, "failures")
    fork = calls[0]
    refused(path, ("branch", "invalid"))
    refused(path, ("rewind-checked", "5", "19", "0", "2"), b"live")
    refused(path, ("snapshot", "1", "2", "3"))
    refused(path, ("branch-edit", "2"), b"\xff", b"branch: invalid text")
    refused(path, ("branch-edit", "7"), b"x" * 2097153, b"branch: input exceeds 2 MiB")
    (path / "lock").unlink(missing_ok=True)
    (path / "lock").mkdir()
    refused(path, fork.args, error=b"store: cannot open the lock file")
    (path / "lock").rmdir()
    broken = bytearray(record(fork.changes))
    broken[-1] ^= 1
    for data in (MAGIC + broken, MAGIC + bytes(12)):
        (path / "log.ktl").write_bytes(data)
        refused(path, calls[2].args, calls[2].body, b"store: suspect final record")
    (path / "log.ktl").write_bytes(MAGIC + broken + record(calls[1].changes))
    refused(path, fork.args)
    (path / "log.ktl").unlink()
    table = path / "attachments.ktb"
    data = table.read_bytes()
    table.write_bytes(data[:-1])
    refused(path, fork.args)
    assert not log_bytes(path)
    table.write_bytes(data)
    step(path, BASE, fork)


def schemas(work, calls):
    # Each family must compact independently and with the other writes.
    changes = {}
    for call in calls:
        for change in call.changes:
            changes.setdefault(change.table, []).append(change)
    assert len(changes) == 18
    for name, ops in sorted(changes.items()):
        path = fixture(work, name)
        (path / "log.ktl").write_bytes(MAGIC + record(ops))
        compact(path, apply(BASE, [ops], KEYS))
    print(f"ok   {len(changes)} branch schemas compact independently")


def bad_values(work, first):
    path = fixture(work, "bad-values")
    for name, row in (
        ("conversation_branches", (3, 1, 3, 2, 1, "branch")),
        ("conversation_branches", (3, 1, 2, 2, 1, "alternate")),
        ("transfer_details", (2, "ok", 33, None, None)),
        ("prompt_models", (2, "B", "ok", "é"*257)),
    ):
        file = path / f"{name}.ktb"
        original = file.read_bytes()
        log = path / "log.ktl"
        file.write_bytes(encode(Table(BASE[name].columns, (row,))))
        refused(path, first.args, first.body, b"store: invalid stored value")
        file.write_bytes(original)
        log.write_bytes(MAGIC + record([Put(name, 1, row)]) + record([Delete(name, (row[0],))]))
        refused(path, first.args, first.body, b"store: invalid stored value")
        log.unlink()
    step(path, BASE, first)
    print("ok   snapshots refused invalid ancestry, actions, transfer counts and effort before cloning")


def malformed(work):
    path = fixture(work, "invalid")
    data = (REF / "expected.ktl").read_bytes()
    row = BASE["attachments"].rows[0]
    valid = Put("attachments", 1, row)
    incompatible = b"Incompatible workspace format. Check your P3 Code version before opening it."
    for bad, reason in [
        (Put("attachments", 1, (*row[:-1], "text")), incompatible),
        (Put("attachments", 1, (*row[:2], None, *row[3:])), b"store: unexpected null in change"),
        (Put("transfer_details", 1, (1, None, None, "1", None)), incompatible),
        (Put("prompt_models", 1, (1, None, None, None)), b"store: unexpected null in change"),
        (Put("live_turns", 1, (1, "stop", 0, None)), b"store: unexpected null in change"),
        (Put("other", 1, (1,)), incompatible),
    ]:
        (path / "log.ktl").write_bytes(data + record([bad, valid]))
        refused(path, ("compact",), error=reason)
    (path / "log.ktl").write_bytes(data)
    table = Table(BASE["attachments"].columns, ((*row[:-1], "text"),))
    (path / "attachments.ktb").write_bytes(encode(table))
    refused(path, ("compact",), error=b"Incompatible workspace format. Check your P3 Code version before opening it.")
    print("ok   malformed branch tables and hidden changes preserve all files")


def interrupted(work):
    tool = instrument(work)
    log = (REF / "expected.ktl").read_bytes()
    transactions = read(log).transactions
    names = {op.table for changes in transactions for op in changes}
    expected = apply(BASE, transactions, KEYS)
    stops = 4 * (len(names) + 1)
    for step_index in range(stops):
        with tempfile.TemporaryDirectory(dir=work) as folder:
            path = fixture(Path(folder), "interrupted")
            (path / "log.ktl").write_bytes(log)
            with process(tool, path, "compact") as child:
                pause(child, step_index)
                child.kill()
                assert child.wait(timeout=10) == -signal.SIGKILL
            assert log_bytes(path) == (log if step_index < stops - 2 else MAGIC)
            reopened(path, expected, ("messages", "attachments", "live_turns"))
            compact(path, expected)
    print(f"ok   {stops} interrupted branch table and log replacements")


def excessive_copy(work):
    # Two valid input transactions can exceed the single-record limit
    # together. Neither the new thread nor any prefix may be published.
    path = fixture(work, "large")
    blob = bytes(1 << 20)
    with (path / "log.ktl").open("wb") as log:
        log.write(MAGIC)
        for start in (300, 308):
            log.write(record(Put("attachments", 1, (i, 23, str(i), "a", "b", len(blob), blob))
                             for i in range(start, start + 8)))
    refused(path, ("snapshot", "6"), error=b"ktl: invalid transaction")
    reopened(path, BASE, ("threads", "messages", "conversation_branches"))


def staged_history(work):
    # A table absent from the on-disk log can be changed by the proposed
    # frame. Re-read it for the preview, even when the user cancels.
    for changed in (False, True):
        path = shutil.copytree(HERE.parent / "store/reference/store", work / f"preview-{changed}")
        initial = Put("analysis_cache", 1, (1, "unrelated", "value"))
        if changed:
            initial = Put("messages", 1, (1126, 2, "assistant", "old replayed text", None))
        prefix = MAGIC + record([initial])
        (path / "log.ktl").write_bytes(prefix)
        before = image(path)
        text = b"staged conversation 1126"
        request = len(text).to_bytes(4, "little") + text
        args = ("pane-change", "7", "1", "1126", "0", "1", "2", "11")
        cancelled = invoke(path, *args, body=request + b"\0")
        assert cancelled.returncode and b"cancelled" in cancelled.stderr, cancelled.stderr
        assert text in cancelled.stdout and image(path) == before
        saved = invoke(path, *args, body=request + b"\1")
        check_response(saved, cancelled.stdout)
        size, = unpack_from("<I", saved.stdout)
        assert size == len(saved.stdout)-4 and log_bytes(path).startswith(prefix)
        reopened = invoke(path, "desktop-view")
        assert reopened.returncode == 0 and not reopened.stderr and text in reopened.stdout
        check_response(invoke(path, "check-links"), b"ok\n")
        stale = invoke(path, *args, body=request + b"\1")
        assert stale.returncode and b"Message changed" in stale.stderr
    print("ok   message previews, cancellation, save and stale retry on replayed and untouched tables")


def main(work):
    staged_history(work)
    calls = trace()
    history(work, calls)
    race(work, "new", calls, 0)
    race(work, "merged", calls, 4)
    race(work, "stop", calls, len(calls) - 3)
    print("ok   competing snapshot, merge and live rewind writers")
    failures(work, calls)
    short_write(work, calls, 4)
    short_write(work, calls, len(calls) - 3)
    schemas(work, calls)
    malformed(work)
    bad_values(work, calls[0])
    interrupted(work)
    excessive_copy(work)
    print("ok   refused writes, short append, reader recovery and retry")


if __name__ == "__main__":
    with tempfile.TemporaryDirectory(dir=os.environ.get("TMPDIR", "/var/tmp")) as root:
        main(Path(root))
