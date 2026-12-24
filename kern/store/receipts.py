"""Offline provider wire to native store, compared with Rust's committed rows."""
from datetime import datetime, timezone
from pathlib import Path
from struct import Struct
import os
import subprocess
import tempfile
import time

from activity_test import unpack
from compact import ORIGINAL, compact, verify_images
from recovery import instrument, pause, process
from replay import HERE, MAGIC, STORE, Put, apply, decode, encode, read, record, run
from turns import STALE, accepted, prepare, race, rejected
from writes import REF, image, tables

PROVIDER = HERE.parent / "provider"
FROZEN = PROVIDER / "reference"
REDUCER = Path(os.environ["STORE_TMP"]) / "receipt"
HEADER = Struct("<6IQi5I")
TOOL = Struct("<4I")
USAGE = Struct("<7q")
PROFILES = {"claude": "Claude", "codex": "Codex", "grok": "Grok", "opencode": "OpenCode"}
EFFECTS = ("messages", "threads", "live_turns", "reply_turns", "reply_context", "reply_usage",
           "activity", "tool_details", "turn_issues")
OK = b"confirmed 2:ok\nidle\n"


def reduce(events, harness="claude", lean=0, *, timed=False, invalid=False):
    end = bytes(events.splitlines()[-1])
    status = {b"idle": 0, b"stopped": 130, b"timeout": 124}.get(end, 1)
    args = [REDUCER, harness, "lean" if lean else "default", str(status)]
    if timed:
        args.append("timed")
    p = subprocess.run(args, input=events, capture_output=True, timeout=10)
    if invalid:
        assert p.returncode == 65 and not p.stdout, (events[:100], p)
        return
    assert p.returncode == 0 and not p.stderr, (events[:100], p)
    return p.stdout


def setup(work, name, harness="claude", lean=0):
    store, base = prepare(work, name)
    initial = {n: decode(ORIGINAL[n]) for n in (*EFFECTS, "harness_modes")} | base
    changes = [Put("threads", 1, (61, 3, None, "New thread", PROFILES[harness], "idle", None))]
    if lean:
        changes.append(Put("harness_modes", 1, (1, harness, 1)))
    initial = apply(initial, [changes], dict.fromkeys(initial, 1))
    for name in ("threads", "harness_modes"):
        (store / f"{name}.ktb").write_bytes(encode(initial[name]))
    return store, initial


def begin(store, harness="claude", lean=0):
    thread, key, prompt, profile, _, flag, _ = accepted(
        run(store, "begin", "61", PROFILES[harness], data=b"synthetic"))
    assert (thread, profile, flag) == (61, PROFILES[harness], lean)
    return ["finish-receipt", "61", key, "48", str(flag)], prompt


def state(store, initial):
    log = read(image(store))
    assert not log.torn
    return apply(initial, log.transactions, dict.fromkeys(initial, 1))


def finish(store, args, wire, before=None):
    if before is None:
        before = image(store)
    row = accepted(run(store, *args, data=wire))
    assert row[:2] == (61, args[2])
    after = image(store)
    assert after.startswith(before)
    log = read(MAGIC + after[len(before):])
    assert not log.torn and len(log.transactions) == 1
    assert {op.table for op in log.transactions[0]} <= set(EFFECTS)
    return row[2:]


def project(saved, key, prompt, reply, status, earliest):
    # Project the same columns as src/provider/kern_reference/receipt.rs.
    # Check the native-only IDs, source, timestamps and joins separately.
    assert not saved["live_turns"].rows
    assert saved["reply_turns"].rows == ((1, key, 61, prompt, reply, 48,
                                           len(saved["activity"].rows)),)
    thread, = [r for r in saved["threads"].rows if r[0] == 61]
    assert thread[5] == status
    msg, tid, role, body, source = saved["messages"].rows[-1]
    assert (msg, tid, source) == (reply, 61, None)
    issues = saved["turn_issues"].rows
    if issues:
        assert len(issues) == 1 and issues[0][:2] == (1, key) and issues[0][2] > 0
    context = saved["reply_context"].rows
    if context:
        assert len(context) == 1 and context[0][0] == reply
    head = (status, role, body, len(saved["activity"].rows), issues[0][2] if issues else 0,
            *(context[0][1:] if context else (None, None)))
    tools = []
    for event, info in zip(saved["activity"].rows, saved["tool_details"].rows, strict=True):
        activity, thread, source, kind, result, title, updated = event
        link, detail, elapsed, number = info
        assert (thread, link, elapsed, kind, source) == (61, activity, None, "tool_call",
                                                       f"local:{key}:{number-1}")
        assert len(updated) == 24 and updated.endswith("Z")
        stamp = datetime.strptime(updated, "%Y-%m-%dT%H:%M:%S.%fZ").replace(tzinfo=timezone.utc)
        assert earliest <= stamp.timestamp() <= time.time()+1
        tools.append((number, result, title, detail))
    rows = []
    for _, message, model, harness, at, *counts in saved["reply_usage"].rows:
        assert message == reply and earliest <= at <= time.time()+1
        rows.append((harness, model, *counts))
    return "".join("|".join("~" if v is None else str(v) for v in row) + "\n"
                   for row in [head, *tools, *sorted(rows)])


def transcript(harness, case, lean):
    if harness == "opencode":
        return (FROZEN / "opencode/streams" / f"{case}.out").read_bytes()
    # Replay the recorded streams. The paired and cancellation fixtures
    # only have frozen database rows, so feed equivalent synthetic events.
    if harness == "codex" and case == "paired":
        return (FROZEN / "codex-usage.out").read_bytes().replace(b"context 10", b"context 3" if lean else b"context 10")
    if case in ("paired", "stopmeta", "laterefusal"):
        start = f"context {0 if lean else 23}\ncontext 901\ntool 1 Running 4:Read 4:a.rs\n".encode()
        if case == "stopmeta":
            return start + b"preview 7:waiting\nstopped\n"
        usage = "usage 2\n1:a 1 0 0 2 0 0\n2:π 0 0 0 0 0 ?\n".encode()
        if case == "laterefusal":
            return start + usage + (FROZEN / "claude-refusal.out").read_bytes().removeprefix(b"usage 0\n")
        return start + usage + b"confirmed 5:final\nidle\n"
    return (FROZEN / f"{harness}-{case}.out").read_bytes()


def rust_receipts(work):
    files = sorted((FROZEN / "receipt").glob("*.out"))
    assert len(files) == 16
    files.extend(sorted((FROZEN / "opencode/turns").glob("*.out")))
    assert len(files) == 29
    for path in files:
        harness, case, mode = path.stem.split("-")
        lean = int(mode == "lean")
        store, initial = setup(work, path.stem, harness, lean)
        args, prompt = begin(store, harness, lean)
        if case == "paired":
            # A settings change between launch and commit cannot retag a measurement.
            change = Put("harness_modes", 1, (1, harness, 1-lean))
            (store / "log.ktl").write_bytes(image(store) + record([change]))
        active = state(store, initial)
        compact(store)
        verify_images(store, active)
        wire = reduce(transcript(harness, case, lean), harness, lean)
        earliest = int(time.time()) - 1
        reply, status = finish(store, args, wire)
        saved = state(store, active)
        text = project(saved, args[2], prompt, reply, status, earliest)
        assert text == path.read_text(), (path.name, text, path.read_text())
        tables(store, {name: saved[name] for name in EFFECTS})
        target = (61, reply, 0, 1)
        result = run(store, "reply-tools", *map(str, target))
        assert not result.returncode and not result.stderr
        summary = unpack(result.stdout, target)
        problems = saved["turn_issues"].rows
        expected = [[d[3], a[4].title(), d[2], a[5], d[1]]
                    for a, d in zip(saved["activity"].rows, saved["tool_details"].rows, strict=True)]
        assert summary == [args[2], 48, len(expected), problems[0][2] if problems else 0, expected[-64:]]
        rejected(store, *args, data=wire, reason=STALE)
        compact(store)
        verify_images(store, saved)
        assert run(store, "reply-tools", *map(str, target)).stdout == result.stdout
        rejected(store, *args, data=wire, reason=STALE)


def measured(work):
    store, initial = setup(work, "usage", lean=1)
    streams = [
        ("context 0\ncontext 9\nusage 1\n3:old ? 7\nusage 6\n2:π 0 0 0 0 0 0\n"
         "2:π 999 0 0 2 1 0\n5:large 1000000000001 0 0 17 0 0\n"
         "12:inconsistent 1 0 0 2 3 0\n? ? 1000000000000\n0: 2 0 0 1 1 0\n").encode(),
        b"usage 1\n3:old ? 8\nusage 0\n",
        b"context 18446744073709551615\nusage 1\n3:max 1000000000000 0 0 4 3 0\n",
    ]
    messages = {}
    for i, prefix in enumerate(streams, 1):
        lean = int(i == 1)
        if i == 2:
            change = Put("harness_modes", 1, (1, "claude", 0))
            (store / "log.ktl").write_bytes(image(store) + record([change]))
        args, _ = begin(store, lean=lean)
        reply, _ = finish(store, args, reduce(prefix + OK, lean=lean))
        messages[reply] = i
    saved = state(store, initial)
    compact(store)
    verify_images(store, saved)
    usage = tuple((idx, messages[msg], model, harness, 1800009000, *counts)
                  for idx, msg, model, harness, _, *counts in saved["reply_usage"].rows)
    context = tuple((messages[msg], *rest) for msg, *rest in saved["reply_context"].rows)
    for name, rows in (("reply_usage", usage), ("reply_context", context)):
        assert rows == decode((REF / "receipts" / f"{name}.ktb").read_bytes()).rows, (name, rows)


def packet(body=b"ok", *, tools=(), models=(), reported=-1, outcome=0, **changes):
    if not models and (outcome == 0 or reported == 0):
        models = [(b"", (-1,)*6)]
    header = dict(version=1, harness=1, lean=0, code=outcome, size=len(body), measured=0,
                  context=0, report=reported, rows=len(models), calls=len(tools), issues=0,
                  failures=0, retained=len(tools))
    header.update(changes)
    calls = b"".join(TOOL.pack(i, kind, len(name), len(detail)) + name + detail
                     for i, kind, name, detail in tools)
    usage = b"".join(USAGE.pack(len(model), *counts) + model for model, counts in models)
    return HEADER.pack(*header.values()) + body + calls + usage


def invalid(work):
    store, initial = setup(work, "invalid")
    args, prompt = begin(store)
    wire = reduce(transcript("claude", "paired", 0))
    # Exercise every premature EOF through header, body, labels and models.
    for size in range(len(wire)):
        rejected(store, *args, data=wire[:size])
    wrong = [
        wire + b"x", wire + wire, packet(version=2), packet(harness=0), packet(harness=4),
        packet(harness=2), packet(harness=4, reported=1), packet(lean=1), packet(lean=2),
        packet(context=1), packet(measured=2),
        packet(report=-2), packet(report=9), packet(rows=0), packet(report=1, rows=2),
        packet(report=0, rows=0), packet(outcome=1, rows=1), packet(outcome=64),
        packet(outcome=130), packet(outcome=124), packet(b"bad\nreason", outcome=1),
        packet(b"e"*4097, outcome=1), packet(b""), packet(b" "), packet(b"\xff"), packet(b"x\0"),
        packet(size=2097153), packet(calls=1), packet(issues=1), packet(failures=1),
        packet(calls=4097, retained=1024), packet(calls=1025, retained=1025),
        packet(models=[(b"", (0,)*6)]), packet(models=[(b"x", (-1,)*6)], report=0),
        packet(reported=2, models=[(b"a", (0,)*6), (b"a", (-1,)*6)]),
    ]
    for row in [(2, 2, b"a", b""), (1, 1, b"a", b""), (1, 6, b"a", b""),
                (1, 2, b"x"*257, b""), (1, 2, b"\xff", b""), (1, 2, b"a", b"d\x00"),
                (1, 2, b" a", b"b"), (1, 2, b"x", b"\t"), (1, 2, b"a", "x\u2069".encode()),
                (1, 3, b"Read", b""), (1, 5, b"Read", b"")]:
        wrong.append(packet(tools=[row]))
    wrong += [packet(tools=[(1, 2, b"x", b"")], issues=1),
              packet(tools=[(1, 4, b"x", b"")], issues=1, failures=0)]
    for n in (-1, 201):
        wrong.append(packet(reported=1, rows=1)[:58] + USAGE.pack(n, *(-1,)*6))
    for model in (b"a"*201, b"\x00", b"\xff"):
        wrong.append(packet(reported=1, models=[(model, (0,)*6)]))
    for counts in ((0, 0, 0, 0, -1, 0), (-1, -1, -1, -1, -1, -2),
                   (0, 0, 0, 1, 2, 3), (10**12+1, 0, 0, 0, 0, 0), (0, 0, 0, 0, 0, 10**12+1)):
        wrong.append(packet(reported=1, models=[(b"x", counts)]))
    for bad in wrong:
        rejected(store, *args, data=bad)
    for i, value in [(1, "62"), (2, "00"*16), (2, "../"), (3, "-1"), (4, "1"), (4, "2")]:
        changed = args.copy()
        changed[i] = value
        rejected(store, *changed, data=wire)
    before = image(store)
    key = args[2]
    for change in [
        Put("activity", 1, (1, 61, f"local:{key}:0", "tool_call", "failed", "x", "")),
        Put("tool_details", 1, (1, "", None, 1)),
        Put("turn_issues", 1, (1, key, 1)),
        Put("reply_context", 1, (prompt+1, 0, 0)),
        Put("reply_usage", 1, (1, prompt+1, "", "claude", 0, *([None]*6))),
        Put("reply_turns", 1, (1, key, 61, prompt, prompt+1, 48, 0)),
        Put("message_versions", 1, (prompt, 1)),
        Put("live_turns", 1, (61, key, 0, 1)),
    ]:
        (store / "log.ktl").write_bytes(before + record([change]))
        rejected(store, *args, data=wire)
    (store / "log.ktl").write_bytes(before)
    assert finish(store, args, wire)[1] == "idle"
    compacted = state(store, initial)
    compact(store)
    verify_images(store, compacted)
    print(f"receipts: {len(wire)} truncated prefixes, {len(wrong)} malformed packets, identity and conflict checks passed")


def opencode_invalid(work):
    store, _ = setup(work, "opencode-invalid", "opencode")
    args, _ = begin(store, "opencode")
    wire = reduce(transcript("opencode", "usage", 0), "opencode")
    for bad in (
        wire[:-1], wire + b"x", packet(), packet(harness=5, reported=1),
        packet(harness=4), packet(harness=4, reported=0),
        packet(harness=4, reported=2, models=[(b"", (0,)*6)]),
        packet(harness=4, reported=1, measured=1), packet(harness=4, reported=1, context=9),
        packet(harness=4, reported=0, outcome=1),
    ):
        rejected(store, *args, data=bad)
    rejected(store, *args[:-1], "1", data=packet(harness=4, reported=1, lean=1))
    before = image(store)
    changed = Put("threads", 1, (61, 3, None, "synthetic", "Claude", "running", None))
    (store / "log.ktl").write_bytes(before + record([changed]))
    rejected(store, *args, data=wire, reason=STALE)
    (store / "log.ktl").write_bytes(before)
    assert finish(store, args, wire)[1] == "idle"
    rejected(store, *args, data=wire, reason=STALE)


def outcomes(work):
    store, initial = setup(work, "outcomes")
    for i, (events, expected, rows) in enumerate([
        (b"context 0\ntimeout\n", "Agent timed out", 0),
        (b"usage 0\nfailed no reply\n", "no reply", 1),
        (b"usage 1\n? ? 5\nconfirmed 2:ok\nstopped\n", "Stopped", 2),
    ], 1):
        args, _ = begin(store)
        reply, status = finish(store, args, reduce(events))
        saved = state(store, initial)
        assert saved["messages"].rows[-1] == (reply, 61, "error", expected, None)
        assert len(saved["reply_usage"].rows) == rows and len(saved["reply_context"].rows) == 1
        assert status == ("stopped" if i == 3 else "failed")
    assert saved["reply_usage"].rows[-1][-1] == 5
    codex, _ = setup(work, "codex-blank", "codex")
    args, _ = begin(codex, "codex")
    assert finish(codex, args, reduce(b"confirmed 1: \nidle\n", "codex"))[1] == "idle"


def durations(work):
    store, initial = setup(work, "timed")
    args, _ = begin(store)
    rows = (b"tool 1 Running 4:Read 0:\ntool 2 Completed 4:Edit 0:\n"
            b"tool 3 Running 4:Test 0:\ntool 1 Completed 4:Read 0:\n")
    stamps = b"duration 1 0\nduration 3 37\n"
    assert reduce(OK, timed=True) == reduce(OK)
    reduce(rows + stamps + OK, invalid=True)
    for bad in (b"", b"duration 1 0\n", stamps * 2, stamps + b"tool 4 Running 0: 0:\n",
                b"duration 3 1\nduration 1 2\n", b"duration 1 0\nduration 2 5\n",
                b"duration 1 0\nduration 4 1\n", b"duration 1 0\nduration 3 4294967296\n",
                b"duration 1 00\nduration 3 1\n", b"duration 1 -1\nduration 3 1\n"):
        reduce(rows + bad + OK, timed=True, invalid=True)
    wire = reduce(rows + stamps + b"stopped\n", timed=True)
    assert HEADER.unpack_from(wire)[0] == 2 and wire[-24:] == Struct("<3q").pack(0, -1, 37)
    for n in range(1, 25):
        rejected(store, *args, data=wire[:-n])
    for bad in (-2, 2**32):
        rejected(store, *args, data=wire[:-8] + Struct("<q").pack(bad))
    rejected(store, *args, data=wire + b"x")
    finish(store, args, wire)
    saved = state(store, initial)
    assert [r[2] for r in saved["tool_details"].rows] == [0, None, 37]
    assert saved["activity"].rows[-1][4] == "interrupted"
    compact(store)
    verify_images(store, saved)


def limits(work):
    store, initial = setup(work, "limits")
    args, _ = begin(store)
    # The reducer retains 1024 of 4096 tools. Keep an early issue outside
    # that window and a late completion inside it. Exercise all wire bounds.
    label = "🦀".encode()*256
    events = bytearray(b"tool 1 Failed 1:X 0:\n")
    for i in range(2, 3073):
        events += f"tool {i} Completed 1:x 0:\n".encode()
    for i in range(3073, 4097):
        events += f"tool {i} Running 1024:".encode() + label + b" 1024:" + label + b"\n"
    events += b"tool 3073 Completed 1:x 0:\ntool 3073 Failed 1:x 0:\nusage 8\n"
    for i in range(8):
        events += b"200:" + b"m"*199 + str(i).encode() + b" 1 2 3 4 3 ?\n"
    events += b"confirmed 2097152:" + b"z"*2097152 + b"\nidle\n"
    wire = reduce(events)
    assert len(wire) == 4212792
    extra = b"".join(f"duration {i} {i}\n".encode() for i in range(3073, 4097))
    measured_wire = reduce(events.replace(b"confirmed ", extra + b"confirmed "), timed=True)
    assert len(measured_wire) == 4220984
    second, base = setup(work, "largest-timed")
    second_args, _ = begin(second)
    finish(second, second_args, measured_wire)
    assert [row[2] for row in state(second, base)["tool_details"].rows] == list(range(3073, 4097))
    rejected(store, *args, data=wire+b"x")
    finish(store, args, wire)
    saved = state(store, initial)
    assert saved["reply_turns"].rows[0][-1] == 4096
    assert saved["turn_issues"].rows == ((1, args[2], 1024),)
    assert len(saved["reply_usage"].rows) == 8
    tools = saved["activity"].rows
    assert len(tools) == 1024 and tools[0][2] == f"local:{args[2]}:3072"
    assert tools[0][4:6] == ("completed", label.decode()) and tools[-1][4] == "interrupted"
    assert saved["tool_details"].rows[-1] == (1024, label.decode(), None, 4096)
    compact(store)
    verify_images(store, saved)


def interrupted(work):
    store, initial = setup(work, "interrupted")
    args, _ = begin(store)
    wire = reduce(transcript("claude", "paired", 0))
    before = image(store)
    active = state(store, initial)
    path = store / "log.ktl"
    with process(STORE, store, *args) as p:
        p.stdin.write(wire[:-1])
        p.kill()
        p.wait(timeout=5)
    assert image(store) == before
    finish(store, args, wire)
    complete = image(store)
    tail = complete[len(before):]
    for cut in (1, 8, 12, 16, len(tail)//2, len(tail)-1):
        path.write_bytes(before+tail[:cut])
        tables(store, {name: active[name] for name in EFFECTS})
        finish(store, args, wire, before)
    bad = bytearray(complete)
    bad[-1] ^= 1
    path.write_bytes(bad)
    rejected(store, *args, data=wire, reason="store: suspect final record")
    path.write_bytes(complete)
    saved = state(store, initial)
    tool = instrument(work)
    count = len({op.table for tx in read(complete).transactions for op in tx})
    # Kill after an activity image has landed, before the final log replacement.
    with process(tool, store, "compact") as child:
        pause(child, 4*count-2)
        child.kill()
        child.wait(timeout=10)
    assert image(store) == complete
    tables(store, {name: saved[name] for name in EFFECTS})
    rejected(store, *args, data=wire, reason=STALE)
    compact(store)
    verify_images(store, saved)


def contention(work):
    store, initial = setup(work, "race")
    args, _ = begin(store)
    data = reduce(transcript("claude", "paired", 0))
    assert race(store, [(args, data)]*4)[-1] == "idle"
    assert len(read(image(store)).transactions) == 2
    current, _ = begin(store)
    rejected(store, *args, data=data, reason=STALE)
    race(store, [(current, data), (["recover", "61", current[2]], b"")])
    rejected(store, *current, data=data, reason=STALE)
    assert len(read(image(store)).transactions) == 4
    saved = state(store, initial)
    assert not saved["live_turns"].rows
    completed = sum(r[4] is not None for r in saved["reply_turns"].rows)
    assert len(saved["activity"].rows) == len(saved["reply_context"].rows) == completed
    assert len(saved["reply_usage"].rows) == completed*2
    compact(store)
    verify_images(store, saved)


if __name__ == "__main__":
    assert (PROVIDER / "receipt_wire.kn").read_text() in (HERE / "store.kn").read_text()
    with tempfile.TemporaryDirectory(dir=os.environ["STORE_TMP"]) as directory:
        work = Path(directory)
        rust_receipts(work)
        measured(work)
        invalid(work)
        opencode_invalid(work)
        outcomes(work)
        durations(work)
        limits(work)
        interrupted(work)
        contention(work)
    print("receipts: 29 Rust finishes including 13 OpenCode, usage and context, outcomes, limits, races and interruptions passed")
