"""Compare each response and the entire keyed mutation with the Rust trace."""
from pathlib import Path
from struct import pack, unpack_from
import os
import subprocess
import sys

sys.path.insert(0, os.environ["KERN_TREE"])
from forms.log import MAGIC, Put, Delete, apply, read, record
from forms.storage import decode, encode
from forms.table import Table

REF = Path(__file__).resolve().parent / "reference/branches"


def fields(data):
    while data:
        n, = unpack_from("<I", data)
        if len(data) < n + 4:
            raise ValueError("truncated case")
        yield data[4:n + 4]
        data = data[n + 4:]


def run(exe, directory, request, log):
    payload = pack("<I", len(request)) + request + log
    return subprocess.run([exe, directory], input=payload, capture_output=True, timeout=15)


def rejected(proc, error):
    if (proc.returncode, proc.stdout, proc.stderr) != (2, b"", error + b"\n"):
        raise AssertionError((error, proc.returncode, proc.stdout[:100], proc.stderr))


def success(proc):
    if proc.returncode or proc.stderr:
        raise AssertionError((proc.returncode, proc.stderr))
    n, = unpack_from("<I", proc.stdout)
    outcome = proc.stdout[4:n + 4]
    frame = proc.stdout[n + 4:]
    log = read(MAGIC + frame)
    if log.torn or len(log.transactions) != 1:
        raise AssertionError("expected one intact transaction")
    return outcome, frame, log.transactions[0]


def indexed(changes):
    rows = {}
    for change in changes:
        key = change.row[0] if isinstance(change, Put) else change.key[0]
        at = change.table, key
        if at in rows:
            raise AssertionError(f"duplicate change for {at}")
        rows[at] = change
    return rows


def compare(actual, expected):
    a, b = indexed(actual), indexed(expected)
    for key in sorted(a.keys() | b.keys()):
        if a.get(key) != b.get(key):
            raise AssertionError((key, a.get(key), b.get(key)))


def trace(exe, work, compact):
    tables = {p.stem: decode(p.read_bytes()) for p in REF.glob("*.ktb")}
    keys = dict.fromkeys(tables, 1)
    log = read((REF / "expected.ktl").read_bytes())
    if log.torn:
        raise ValueError("torn reference log")
    requests = fields((REF / "calls.in").read_bytes())
    results = fields((REF / "calls.out").read_bytes())
    history = MAGIC
    wanted = actual = tables
    directory = REF
    steps = errors = 0
    for i, (request, result) in enumerate(zip(requests, results, strict=True), 1):
        try:
            proc = run(exe, directory, request, history)
            if result[:8] == bytes(8):
                rejected(proc, result[8:])
                errors += 1
                continue
            outcome, frame, changes = success(proc)
            if outcome != result:
                raise AssertionError((outcome[:200], result[:200]))
            expected = log.transactions[steps]
            compare(changes, expected)
            actual = apply(actual, [changes], keys)
            wanted = apply(wanted, [expected], keys)
            if actual != wanted:
                raise AssertionError("different post-transaction tables")
            steps += 1
            if compact:
                directory = work
                for name, table in actual.items():
                    (directory / f"{name}.ktb").write_bytes(encode(table))
            else:
                history += frame
        except Exception as error:
            raise AssertionError(f"case {i}, {unpack_from('<5q', request)}") from error
    if steps != len(log.transactions) or (steps, errors) != (32, 37):
        raise AssertionError((steps, errors, len(log.transactions)))


def request(op, target, version=0, other=0, flag=0, text=None):
    header = pack("<5q", op, target, version, other, flag)
    if text is None:
        return header
    return header + pack("<I", len(text)) + text


def controls(exe, work):
    fork = request(0, 27, 1, flag=1)
    merge = request(2, 1, other=2, flag=1)
    rewind = request(4, 5, other=19, flag=1, text=b"live")
    over = 2**63 - 1
    cases = [
        (fork, Put("message_versions", 1, (27, 2)),
         b"Message changed on another client. Reopen it before saving"),
        (merge, Delete("thread_folders", (2,)), b"Choose another conversation in the same folder"),
        (rewind, Put("live_turns", 1, (5, "other", 1, 0)),
         b"Turn unavailable or cancellation not permitted"),
        (rewind, Put("context_versions", 1, (5, 1)),
         b"The conversation changed. Review the latest turn."),
        (rewind, Put("messages", 1, (500, 5, "error", "tail", None)),
         b"No current local turn to rewind"),
        (fork, Put("messages", 1, (500, 3, "user", "collision", "fork:4294967321:2")),
         b"branch: fork source already allocated"),
        (fork, Put("messages", 1, (over, 3, "user", "high", None)), b"branch: id exhausted"),
        (fork, Put("attachments", 1, (over, 2, "high", "a", "b", 0, b"")), b"branch: id exhausted"),
        (request(0, 2, text=b"\xc0\x80"), None, b"branch: invalid text"),
        (request(1, 2, text=b"a" * 131073), None,
         b"Enter between 1 and 131072 bytes of text without NUL characters"),
        (request(0, 7, text=b"a" * 2097153), None,
         b"Enter a reply up to 2 MiB without NUL characters"),
        (request(4, 5), None, b"branch: invalid request"),
    ]
    for call, change, error in cases:
        log = MAGIC if change is None else MAGIC + record([change])
        rejected(run(exe, REF, call, log), error)
    rejected(run(exe, REF, fork, MAGIC + b"x"), b"branch: incomplete input log")
    for path in REF.glob("*.ktb"):
        (work / path.name).write_bytes(path.read_bytes())
    path = work / "attachments.ktb"
    base = decode(path.read_bytes())
    path.write_bytes(encode(Table(base.columns[:3] + ("mime", "name") + base.columns[5:], base.rows)))
    rejected(run(exe, work, fork, MAGIC), b"branch: unexpected column order")
    path.write_bytes(encode(Table(base.columns, ((1, 2, "x", "y", "z", 0, "text"),))))
    rejected(run(exe, work, fork, MAGIC), b"branch: unexpected column type")

    # Verify that the copied payload comes from replayed rows, including
    # metadata deletions. This log has never been part of the Rust trace.
    changes = [
        Put("attachments", 1, (300, 7, "late", "a", "b", 4, b"\x00\x01\xff\x00")),
        Delete("message_citations", (21,)),
        Put("transfer_details", 1, (2, None, 1, 2, None)),
    ]
    _, _, tx = success(run(exe, REF, fork, MAGIC + record(changes)))
    rows = indexed(tx)
    if (rows["attachments", 302].row != (302, 4294967335, "late", "a", "b", 4, b"\x00\x01\xff\x00")
            or any(c.table == "message_citations" for c in tx)
            or rows["transfer_details", 4294967334].row[1:] != (None, 1, 2, None)):
        raise AssertionError("copied stale side rows")
    for message, limit in ((2, 131072), (7, 2097152)):
        body = b"a" * limit
        _, _, tx = success(run(exe, REF, request(0, message, text=body), MAGIC))
        saved = [c.row[3] for c in tx if c.table == "messages"]
        if not saved or saved[-1].encode() != body:
            raise AssertionError(f"lost text at {limit} bytes")
    print(f"ok   {len(cases) + 3} branch rejection controls, replayed metadata and two size limits")


if __name__ == "__main__":
    exe, work = map(Path, sys.argv[1:])
    trace(exe, work, False)
    trace(exe, work, True)
    print("ok   branches (32 commits and 37 rejections, log replay and fresh tables)")
    controls(exe, work)
