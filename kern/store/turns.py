"""Differential tests for two-phase, text-only native turns on disposable stores."""
from contextlib import ExitStack
import fcntl
import json
import os
from pathlib import Path
import subprocess
import tempfile
import time

from compact import ORIGINAL, compact, fixture, verify_images
from freeze_turns import normalize
from recovery import blocked, process
from replay import MAGIC, STORE, Put, apply, decode, encode, read, record, run
from writes import REF, image, tables
from forms.table import parse


SETUP, *CHANGES = read((REF / "turns.ktl").read_bytes()).transactions
NAMES = {op.table for tx in [SETUP, *CHANGES] for op in tx}
KEYS = dict.fromkeys(NAMES, 1)
BASE = apply({name: decode(ORIGINAL[name]) for name in NAMES}, [SETUP], KEYS)
VARIABLE = ("live_turns", "reply_turns", "reply_usage")
STALE = "The running turn changed before saving its reply"
BUSY = "Thread already has a running agent"


def prepare(work, name):
    store = fixture(work, name, MAGIC)
    root = work / "project"
    root.mkdir(exist_ok=True)
    stat = root.stat()
    changes = [
        Put("projects", 1, (3, "Turn fixture", json.dumps([str(root)]), None)),
        Put("folder_identities", 1, (2, 3, str(root), f"{stat.st_dev}:{stat.st_ino}")),
    ]
    initial = apply(BASE, [changes], KEYS)
    for table, value in initial.items():
        (store / f"{table}.ktb").write_bytes(encode(value))
    return store, initial


def accepted(p):
    assert (p.returncode, p.stderr) == (0, b""), p
    row, = parse(p.stdout.decode()).rows
    return row


def rejected(store, *args, data=b"", reason=""):
    before = image(store)
    p = run(store, *args, data=data)
    assert p.returncode == 2 and not p.stdout and p.stderr, p
    if reason:
        assert p.stderr == (reason + "\n").encode(), p
    assert image(store) == before, args


def advance(store, before, actual, expected, change, ids, earliest, retire):
    data = image(store)
    assert data.startswith(before)
    log = read(MAGIC + data[len(before):])
    assert len(log.transactions) == 1 and not log.torn
    assert {op.table for op in log.transactions[0]} == {op.table for op in change}
    actual = apply(actual, log.transactions, KEYS)
    expected = apply(expected, [change], KEYS)
    normal = normalize({n: actual[n] for n in VARIABLE}, ids, earliest, int(time.time()) + 1)
    assert all(ms == 37 for _, _, _, _, reply, ms, _ in actual["reply_turns"].rows if reply)
    for name, table in (actual | normal).items():
        assert table == expected[name], (name, table.rows[-2:], expected[name].rows[-2:])
    tables(store, {op.table: actual[op.table] for op in change})
    if retire:
        compact(store)
        verify_images(store, actual)
    return actual, expected


def calls(work, retire):
    store, actual = prepare(work, f"calls-{retire}")
    expected = actual
    ids = {}
    earliest = int(time.time()) - 1
    lines = (REF / "turns.txt").read_text().splitlines()
    for i, line in enumerate(lines):
        thread, prompt, kind = line.split("\t")
        start, finish = CHANGES[2*i:2*i+2]
        before = image(store)
        row = accepted(run(store, "begin", thread, data=json.loads(prompt).encode()))
        actual, expected = advance(store, before, actual, expected, start, ids, earliest, retire)
        _, key, _, message, *_ = actual["reply_turns"].rows[-1]
        provider = actual["prompt_models"].rows[-1][1]
        assert row[:-1] == (int(thread), key, message, provider, str(work / "project"), 0)
        reply, = [op.row for op in finish if op.table == "messages"]
        if kind == "assistant":
            assert row[-1] == reply[3], (row, reply)
        rejected(store, "edit", str(message), data=b"change", reason="Stop the agent before editing this conversation")
        rejected(store, "begin", thread, data=b"busy", reason=BUSY)
        rejected(store, "finish", thread, "f"*32, kind, "37", data=b"" if kind == "stopped" else b"x", reason=STALE)
        before = image(store)
        if retire and i == len(lines) - 1:
            finish = CHANGES[-1]
            row = accepted(run(store, "recover", thread, key))
            assert row == (int(thread), key, None, "stopped")
        else:
            body = b"" if kind == "stopped" else reply[3].encode()
            row = accepted(run(store, "finish", thread, key, kind, "37", data=body))
            assert row == (int(thread), key, reply[0], "idle" if kind == "assistant" else kind)
        actual, expected = advance(store, before, actual, expected, finish, ids, earliest, retire)
        rejected(store, "recover", thread, key, reason=STALE)
        rejected(store, "finish", thread, key, "assistant", "0", data=b"late", reason=STALE)
    compact(store)
    verify_images(store, actual)


def invalid(work):
    store, _ = prepare(work, "reject")
    for line in (REF / "turn-errors.txt").read_text().splitlines():
        thread, prompt, error = line.split("\t")
        rejected(store, "begin", thread, data=json.loads(prompt).encode(), reason=error)
    for body in (b"\xff", b"x"*131073, "\u2002/github\u3000check".encode()):
        rejected(store, "begin", "61", data=body)
    for name, row in [
        ("thread_models", (61, "other")),
        ("thread_effort", (61, "high")),
        ("thread_speed", (61, "fast")),
        ("thread_folders", (61, "invalid")),
        ("disabled", (1, "Claude")),
        ("recovery_roots", (1, 3, "path", "id")),
        ("ci_repos", (1, "org/repo", 3, 1, 0, 0, 0)),
        ("github_watches", (1, 61, "url", "snapshot", 0, 0, 0, 0, None)),
        ("folder_identities", (2, 3, str(work / "project"), "1:2")),
        # Missing handoff metadata must still fail closed.
        ("threads", (61, 3, 62, "child", "Claude", "idle", None)),
    ]:
        (store / "log.ktl").write_bytes(MAGIC + record([Put(name, 1, row)]))
        rejected(store, "begin", "61", data=b"unsupported")
    (store / "log.ktl").write_bytes(MAGIC)
    body = ("🦀"*32768).encode()
    _, key, prompt, *_, request = accepted(run(store, "begin", "61", data=body))
    assert request.encode() == body
    for token, kind, ms, value in [
        ("../", "assistant", "0", b"bad"),
        (key, "unknown", "0", b"bad"),
        (key, "failed", "-1", b"bad"),
        (key, "stopped", "0", b"bad"),
        (key, "failed", "0", b"\xff"),
        (key, "assistant", "0", b"\x00"),
        (key, "assistant", "0", b"  "),
        (key, "assistant", "0", b"x"*2097153),
    ]:
        rejected(store, "finish", "61", token, kind, ms, data=value)
    rejected(store, "finish", "62", key, "assistant", "0", data=b"wrong", reason=STALE)
    before = image(store)
    for change in [
        Put("message_versions", 1, (prompt, 1)),
        Put("messages", 1, (prompt+1, 61, "user", "new", None)),
        Put("reply_turns", 1, (1, key, 62, prompt, None, 0, 0)),
        Put("reply_turns", 1, (1, key, 61, prompt, prompt+1, 0, 0)),
        Put("prompt_models", 1, (prompt, "Codex", None, None)),
    ]:
        (store / "log.ktl").write_bytes(before + record([change]))
        rejected(store, "finish", "61", key, "assistant", "0", data=b"late", reason=STALE)
    (store / "log.ktl").write_bytes(before)
    accepted(run(store, "finish", "61", key, "assistant", "4294967296", data=b"x"*2097152))
    compact(store)
    assert decode((store / "reply_turns.ktb").read_bytes()).rows[-1][-2:] == (4294967295, 0)
    _, _, _, _, _, _, request = accepted(run(store, "begin", "61", data=b"next"))
    assert request == ("Conversation history for context:\nassistant: " + "x"*8192 +
                       "\n[Middle of message omitted]\n" + "x"*24576 + "\n\nCurrent request:\nnext")


def delegated_context(work):
    # Imported stores can have more than 32 frozen revisions. Rust applies
    # its message limit only after removing errors and changed revisions.
    store, _ = prepare(work, "child-context")
    changes = [
        Put("threads", 1, (61, 3, 62, "New thread", "Claude", "idle", None)),
        Put("handoffs", 1, (61, 1249)),
        Put("messages", 1, (1249, 62, "error", "excluded error", None)),
        Put("messages", 1, (1250, 62, "user", "later parent", None)),
    ]
    for i in range(1, 49):
        changes.extend([
            Put("messages", 1, (1200 + i, 62, "assistant", f"line {i}", None)),
            Put("message_versions", 1, (1200 + i, 1 if i <= 32 else 2)),
            Put("handoff_revisions", 1, (i, 61, 1200 + i, 1)),
        ])
    (store / "log.ktl").write_bytes(MAGIC + record(changes))
    _, key, *_, request = accepted(run(store, "begin", "61", data=b"review"))
    frozen = "".join(f"assistant: line {i}\n" for i in range(1, 33))
    assert request == f"Conversation history for context:\n{frozen}\nCurrent request:\nreview"
    accepted(run(store, "finish", "61", key, "assistant", "4", data=b"answer"))
    compact(store)
    threads = decode((store / "threads.ktb").read_bytes()).rows
    assert next(row for row in threads if row[0] == 61)[2:6] == (62, "review", "Claude", "idle")
    _, key, *_, request = accepted(run(store, "begin", "61", data=b"continue"))
    assert request.count("assistant: line ") == 30
    assert request.endswith("user: review\nassistant: answer\n\nCurrent request:\ncontinue")
    accepted(run(store, "recover", "61", key))
    compact(store)
    threads = decode((store / "threads.ktb").read_bytes()).rows
    assert next(row for row in threads if row[0] == 61)[2:6] == (62, "review", "Claude", "stopped")
    print("turns: 48 delegated revisions, cutoff, filtering before limit and parent identity passed")


def context_edges(work):
    store, before = prepare(work, "context-edges")
    start = before["messages"].rows[-1][0] + 1
    marker = "\n[Middle of message omitted]\n"
    # A byte count below the scalar limit is enough to skip scanning.
    # Just above it, ASCII and multi-byte messages behave differently.
    cases = [(s, s) for s in ("x"*32767, "x"*32768, "🦀"*8192, "猫"*10923, "猫"*32764)]
    cases.extend([
        ("A"*8192+"Q"+"Z"*24576, "A"*8192+marker+"Z"*24576),
        ("A"*8192+"π"*4+"Z"*24576, "A"*8192+marker+"Z"*24576),
        ("π"*32768, "π"*32768),
        ("🐟"*8192+"x"*24576, "🐟"*8192+"x"*24576),
    ])
    # "assistant: " and one final LF take 12 bytes. Fit exactly,
    # exceed by one and cut through each byte position of a final scalar.
    head = "🦀"*8192
    for extra in range(5):
        body = head + "🐟"*16381 + "x"*extra
        room = 98304 - 12 - len((head + marker).encode()) - extra
        expected = body if extra == 0 else head + marker + "🐟"*(room//4) + "x"*extra
        cases.append((body, expected))
    for body, expected in cases:
        msg = Put("messages", 1, (start, 61, "assistant", body, None))
        (store / "log.ktl").write_bytes(MAGIC + record([msg]))
        request = accepted(run(store, "begin", "61", data=b"next"))[-1]
        assert request == f"Conversation history for context:\nassistant: {expected}\n\nCurrent request:\nnext", len(body)
    print(f"turns: {len(cases)} history lengths at the scalar and UTF-8 byte boundaries passed")


def race(store, commands):
    with ExitStack() as stack:
        children = []
        with (store / "lock").open("a+b") as gate:
            fcntl.flock(gate, fcntl.LOCK_EX)
            for args, body in commands:
                p = stack.enter_context(subprocess.Popen([STORE, store, *args], stdin=subprocess.PIPE,
                                                          stdout=subprocess.PIPE, stderr=subprocess.PIPE))
                p.stdin.write(body)
                p.stdin.close()
                children.append(p)
        for p in children:
            p.wait(timeout=15)
        successes = [p.stdout.read() for p in children if p.returncode == 0]
        assert len(successes) == 1
        for p in children:
            if p.returncode:
                assert p.returncode == 2 and p.stderr.read().decode().strip() in (BUSY, STALE)
        return parse(successes[0].decode()).rows[0]


def contention(work):
    store, _ = prepare(work, "race")
    with (store / "thread-61.lock").open("a+b") as lease:
        fcntl.flock(lease, fcntl.LOCK_EX)
        _, key, *_ = race(store, [(["begin", "61"], b"once")] * 4)
        rejected(store, "recover", "61", key, reason=BUSY)
        row = race(store, [(["finish", "61", key, "assistant", "4"], b"answer")] * 3 +
                   [(["recover", "61", key], b"")])
        assert row[-1] == "idle"
    assert len(read(image(store)).transactions) == 2
    _, fresh, *_ = accepted(run(store, "begin", "61", data=b"again"))
    assert key != fresh
    rejected(store, "recover", "61", key, reason=STALE)
    rejected(store, "finish", "61", key, "failed", "1", data=b"late", reason=STALE)
    row = race(store, [(["finish", "61", fresh, "stopped", "0"], b""),
                       (["recover", "61", fresh], b"")])
    assert row[-1] == "stopped"
    assert len(read(image(store)).transactions) == 4
    compact(store)
    assert not decode((store / "live_turns.ktb").read_bytes()).rows


def interrupted(work):
    store, base = prepare(work, "interrupted")
    path = store / "log.ktl"
    _, key, *_ = accepted(run(store, "begin", "61", data=b"survive"))
    started = image(store)
    accepted(run(store, "finish", "61", key, "assistant", "3", data=b"answer"))
    complete = image(store)
    active = apply(base, read(started).transactions, KEYS)
    for data in (started, complete):
        damaged = bytearray(data)
        damaged[-1] ^= 1
        path.write_bytes(damaged)
        rejected(store, "begin", "62", data=b"damaged", reason="store: suspect final record")
        rejected(store, "recover", "61", key, reason="store: suspect final record")
        rejected(store, "finish", "61", key, "assistant", "0", data=b"late",
                 reason="store: suspect final record")
    for cut in (1, 4, 11, 16, len(started)//2, len(started)-1):
        path.write_bytes(started[:cut])
        tables(store, {name: base[name] for name in ("live_turns", "messages", "reply_turns", "threads")})
        rejected(store, "recover", "61", key, reason=STALE)
        accepted(run(store, "begin", "61", data=b"retry"))
        assert len(read(image(store)).transactions) == 1
    for cut in (1, 8, 12, 36, len(complete)-len(started)-1):
        path.write_bytes(complete[:len(started)+cut])
        tables(store, {name: active[name] for name in ("live_turns", "messages", "reply_turns", "threads")})
        accepted(run(store, "recover", "61", key))
        rejected(store, "finish", "61", key, "assistant", "3", data=b"late", reason=STALE)
        assert len(read(image(store)).transactions) == 2
    path.write_bytes(started)
    accepted(run(store, "recover", "61", key))
    compact(store)
    tables(store, {name: active[name] for name in ("messages", "prompts", "reply_turns")})
    assert accepted(run(store, "begin", "61", data=b"new"))[-1].count("survive") == 1


def watched(work):
    store, _ = prepare(work, "watch")
    changes = [Put("harness_modes", 1, (1, "claude", 1))]
    for i in range(35):
        changes.append(Put("messages", 1, (2000+i, 61, "assistant", str(i), None)))
    (store / "log.ktl").write_bytes(MAGIC + record(changes))
    for target in ("Codex", "claude", "Other"):
        rejected(store, "begin", "61", target, data=b"check")
    rejected(store, "begin", "61", "Claude", data=b"x"*131072,
             reason="store: watched request exceeds 131072 bytes with history")
    _, key, _, _, _, lean, request = accepted(run(store, "begin", "61", "Claude", data=b"check"))
    lines = "".join(f"assistant: {i}\n" for i in range(3, 35))
    assert lean == 1 and request == f"Conversation history for context:\n{lines}\nCurrent request:\ncheck"
    accepted(run(store, "recover", "61", key))
    assert accepted(run(store, "begin", "62", "Codex", data=b"/brainstorm"))[-2:] == (0, "/brainstorm")


def preview_binding(work):
    store, _ = prepare(work, "preview-binding")
    assert run(store, "save-layout", "61", "62").returncode == 0
    _, key, *_ = accepted(run(store, "begin", "61", data=b"first"))
    _, other, *_ = accepted(run(store, "begin", "62", data=b"second"))

    def check(thread, pane, value, current=False):
        before = image(store)
        result = run(store, "preview-current", str(thread), str(pane), data=value.encode())
        assert (result.returncode, result.stderr) == (0, b""), result
        assert result.stdout == (b"1\n" if current else b"0\n"), result
        assert image(store) == before

    check(61, 1, key, True)
    check(62, 2, other, True)
    for bad in (other, "", key[:-1], key+"x", "A"*32, "g"*32, "雪"*32):
        check(61, 1, bad)
    for pane in (-1, 0, 2, 3, 9223372036854775807):
        check(61, pane, key)
    assert run(store, "save-layout", "62", "61").returncode == 0
    check(61, 1, key)
    check(61, 2, key, True)
    compact(store)
    check(61, 2, key, True)
    accepted(run(store, "finish", "61", key, "assistant", "0", data=b"done"))
    check(61, 2, key)
    # Hold the writer lock and publish a cancellation while the read waits.
    with process(STORE, store, "preview-current", "62", "1") as child:
        with (store / "lock").open("a+b") as gate:
            fcntl.flock(gate, fcntl.LOCK_EX)
            child.stdin.write(other.encode())
            child.stdin.close()
            blocked(child)
            change = Put("live_turns", 1, (62, other, 0, 1))
            (store / "log.ktl").write_bytes(image(store) + record([change]))
        assert child.wait(timeout=10) == 0
        assert child.stdout.read() == b"0\n" and not child.stderr.read()
    for remote, stopping in ((1, 0), (0, 1)):
        changes = [Put("live_turns", 1, (62, other, remote, stopping))]
        (store / "log.ktl").write_bytes(image(store) + record(changes))
        check(62, 1, other)
    print("preview: saved pane, turn identity, compaction, finish and both stop flags passed")


def cleanup(work):
    for action in ("finish", "recover"):
        store, _ = prepare(work, f"cleanup-{action}")
        _, key, *_ = accepted(run(store, "begin", "61", data=b"first"))
        _, other, *_ = accepted(run(store, "begin", "62", data=b"second"))
        rows = [
            ("bs_permissions", ((61, "ticket", "action", None), (62, "other", "action", 0))),
            ("child_progress", ((1, key, 2, 0), (2, other, 3, 0))),
            ("github_creations", ((1, key, "a", "url", 0), (2, other, "b", "url", 0))),
        ]
        changes = [Put(name, 1, row) for name, values in rows for row in values]
        changes.append(Put("live_turns", 1, (61, key, 0, 1)))
        changes.append(Put("live_turns", 1, (62, other, 1, 0)))
        (store / "log.ktl").write_bytes(image(store) + record(changes))
        rejected(store, "finish", "61", key, "assistant", "0", data=b"late")
        args = ["stopped", "0"] if action == "finish" else []
        accepted(run(store, action, "61", key, *args, data=b""))
        compact(store)
        for name, values in rows:
            assert decode((store / f"{name}.ktb").read_bytes()).rows == values[1:]
        assert decode((store / "live_turns.ktb").read_bytes()).rows == ((62, other, 1, 0),)
        # Permission to request a stop does not itself request cancellation.
        accepted(run(store, "finish", "62", other, "assistant", "0", data=b"done"))


if __name__ == "__main__":
    with tempfile.TemporaryDirectory(dir=os.environ["STORE_TMP"]) as directory:
        work = Path(directory)
        calls(work, False)
        calls(work, True)
        invalid(work)
        delegated_context(work)
        context_edges(work)
        contention(work)
        interrupted(work)
        preview_binding(work)
        cleanup(work)
        watched(work)
    print("turns: 6 Rust turns, restart, refusals, stale replies, locks, races, torn commits and cleanup passed")
