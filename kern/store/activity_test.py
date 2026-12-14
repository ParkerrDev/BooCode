"""Compare the saved reply summary and on-demand tool list with the Rust store."""
import fcntl
import json
import os
from pathlib import Path
import shutil
from struct import Struct
import subprocess
import sys
import tempfile

sys.path.insert(0, os.environ["KERN_TREE"])
from forms.log import MAGIC, Put, record
from forms.storage import decode, encode
from forms.table import Table, parse

HERE = Path(__file__).resolve().parent
TURN = "aB09" * 8
OTHER = "c04d" * 8
HEAD = Struct("<4q4I32s")
CALL = Struct("<IIqII")
STATES = {2: "Completed", 3: "Failed", 4: "Declined", 5: "Interrupted"}
ARGS = ("reply-tools", 1, 12, 2, 8)
MAX = 2**32 - 1


def replace(directory, name, rows):
    path = directory / f"{name}.ktb"
    path.write_bytes(encode(Table(decode(path.read_bytes()).columns, tuple(rows))))


def sample(count, ms=2012, issues=0):
    events = []
    for i in range(1, count + 1):
        status = ("completed", "declined", "failed", "unknown", "running")[i % 5]
        duration = (0, None, 1, 999, 1000, 59999, 60000, 3600000, MAX)[i % 9]
        details = (f"item-{i}.rs", duration, i) if i % 11 else None
        events.append((i, 1, f"local:{TURN}:{i}", "tool_call", status, "Read", details))
    for offset, (owner, key, kind) in enumerate(((2, TURN, "tool_call"), (1, OTHER, "tool_call"),
                                                 (1, TURN, "answer"), (1, TURN+"0", "tool_call")), 1):
        events.append((count+offset, owner, f"local:{key}:extra{offset}", kind,
                       "completed", "unrelated", None))
    return TURN, ms, count, issues, events


def setup(directory, case):
    key, ms, count, issues, events = case
    replace(directory, "threads", [(i, 1, None, f"Panel {i}", "Codex", "idle", None) for i in (1, 2)])
    replace(directory, "panes", [(0, 1), (1, 2)])
    replace(directory, "messages", [(11, 1, "user", "question", None), (12, 1, "assistant", "answer", None),
                                    (21, 2, "user", "more", None), (22, 2, "error", "cancelled", None)])
    replace(directory, "message_versions", [(12, 2)])
    replace(directory, "reply_turns", [(6, OTHER, 2, 21, 22, 61002, 1), (8, key, 1, 11, 12, ms, count)])
    replace(directory, "turn_issues", [(4, OTHER, 1)] + ([(77, key, issues)] if issues else []))
    replace(directory, "activity", [(*e[:6], "") for e in events])
    replace(directory, "tool_details", [(e[0], *e[6]) for e in events if e[6]])


def unpack(data, args):
    thread, message, version, row, ms, tools, issues, count, turn = HEAD.unpack_from(data)
    assert (thread, message, version, row) == args and count <= 64
    calls = []
    at = HEAD.size
    for _ in range(count):
        number, status, duration, name, detail = CALL.unpack_from(data, at)
        at += CALL.size
        assert name <= 1024 and detail <= 1024 and -1 <= duration <= MAX
        calls.append([number, STATES[status], None if duration == -1 else duration,
                      data[at:at+name].decode(), data[at+name:at+name+detail].decode()])
        at += name + detail
    assert at == len(data)
    return [turn.decode(), ms, tools, issues, calls]


def check(binary, directory, rust):
    def run(*args, reject=False):
        p = subprocess.run([binary, directory, *map(str, args)], capture_output=True, timeout=5)
        if reject:
            assert p.returncode and p.stderr and not p.stdout, p
        else:
            assert p.returncode == 0 and not p.stderr, (args, p.stderr)
        return p.stdout

    labels = sample(3, 2000, 2)
    for i, value in enumerate(("\u2003x\x1b\nλ\u202e\u2066 y\x85 ", "xy\x7fz", "🍉" * 260)):
        event = labels[-1][i]
        labels[-1][i] = (*event[:5], value, (value, MAX, MAX))
    huge = sample(64, MAX, 1)
    for i, event in enumerate(huge[-1][:64]):
        huge[-1][i] = (*event[:5], "🌍"*256, ("🐈"*256, None, i))
    cases = [sample(0, 0), sample(0, 1999), sample(0, 2000), sample(1, 0), sample(2, 32, 1),
             sample(11), sample(63), sample(64), sample(65, 10, 4), sample(1024, 61000, 123), labels, huge]
    for case in cases:
        key, ms, count, issues, _ = case
        setup(directory, case)
        view = run("desktop-view").decode()
        assert "item-" not in view and "unrelated" not in view
        summary = parse(view.split("table saved_work {", 1)[1].split("}", 1)[0].strip()).rows
        first = ((12, 8, ms, count, issues, key),) if count or ms >= 2000 else ()
        assert summary == first + ((22, 6, 61002, 1, 1, OTHER),), summary
        raw = run(*ARGS)
        result = unpack(raw, ARGS[1:])
        assert result[:4] == [key, ms, count, issues] and len(result[4]) == min(64, count)
        assert b"unrelated" not in raw
        if case is huge:
            assert len(raw) == 132688
        elif case is labels:
            assert result[4][0][-2:] == ["x  λ   y"] * 2
            assert result[4][1][-2:] == ["xy z", "xy z"]
            assert result[4][2][-2:] == ["🍉"*256] * 2
        elif count:
            assert [call[0] for call in result[4]] == [i if i % 11 else 0
                    for i in range(max(1, count-63), count+1)]
        if rust:
            oracle = subprocess.run([rust], input=json.dumps(case, ensure_ascii=False).encode(),
                                    capture_output=True, timeout=10, check=True)
            assert result == json.loads(oracle.stdout), (count, result[4][:2], oracle.stdout[:160])

    # A guessed offset can be inside the array and still refer to the
    # wrong row. Out-of-order turns and missing replies must not leak
    # across this gap. Preserve ordinary body escaping for both views.
    tricky = 'a"b\n\\漢字'
    large = 2**63 - 1
    replace(directory, "messages", [(10, 1, "user", "hello", None), (12, 1, "assistant", tricky, None),
                                    (13, 1, "error", "stopped", None), (large, 1, "assistant", "end", None)])
    replace(directory, "reply_turns", [(1, OTHER, 1, 10, large, 5000, 1),
                                       (2, "b"*32, 1, 10, 11, 5000, 1), (8, TURN, 1, 10, 12, 2012, 64)])
    replace(directory, "reply_context", [(11, 33, 1), (12, 90, 0), (large, 100, 1)])
    view = run("desktop-view").decode()
    assert json.dumps(tricky, ensure_ascii=False) in view and b"saved_work" not in run("workspace")
    summary = parse(view.split("table saved_work {", 1)[1].split("}", 1)[0].strip()).rows
    assert summary == ((12, 8, 2012, 64, 1, TURN), (large, 1, 5000, 1, 1, OTHER))
    firsts = parse(view.split("table firsts {", 1)[1].split("}", 1)[0].strip()).rows
    assert [(row[1], row[3]) for row in firsts] == [(12, 90), (large, 100)]
    replace(directory, "messages", [(10, 1, 'user"', "malformed role", None)])
    run("desktop-view", reject=True)
    run("workspace", reject=True)
    setup(directory, sample(2))
    replace(directory, "reply_context", [])
    for args in ((2, 12, 2, 8), (1, 12, 1, 8), (1, 12, 2, 6), (1, 11, 0, 8), (1, 12, 2, 0)):
        run("reply-tools", *args, reject=True)
    with (directory / "lock").open("a") as lock:
        fcntl.flock(lock, fcntl.LOCK_EX)
        with subprocess.Popen([binary, directory, *map(str, ARGS)], stdout=subprocess.PIPE,
                              stderr=subprocess.PIPE) as waiting:
            try:
                waiting.communicate(timeout=0.1)
                raise AssertionError("read passed a held writer lock")
            except subprocess.TimeoutExpired:
                setup(directory, sample(2))
            finally:
                fcntl.flock(lock, fcntl.LOCK_UN)
            raw, error = waiting.communicate(timeout=5)
            assert waiting.returncode == 0 and not error and unpack(raw, ARGS[1:])[2] == 2
    log = directory / "log.ktl"
    new = record([Put("message_versions", 1, (12, 3))])
    log.write_bytes(MAGIC + new[:-1])
    assert unpack(run(*ARGS), ARGS[1:])[2] == 2 and log.read_bytes() == MAGIC + new[:-1]
    log.write_bytes(MAGIC + new)
    run(*ARGS, reject=True)
    run("reply-tools", 1, 12, 3, 8)
    replace(directory, "turn_issues", [(2, TURN, 1), (3, TURN, 0)])
    run("desktop-view", reject=True)
    replace(directory, "turn_issues", [(2, TURN, 3)])
    run("reply-tools", 1, 12, 3, 8, reject=True)
    replace(directory, "reply_turns", [(8, "invalid", 1, 11, 12, 5000, 2)])
    assert b"saved_work" not in run("desktop-view")
    run("reply-tools", 1, 12, 3, 8, reject=True)
    print(f"saved activity: {len(cases)} views, latest 64, stale/locked/torn, max packet, Rust={bool(rust)}")


if __name__ == "__main__":
    rust = None
    if sys.argv[2:] == ["--rust"]:
        subprocess.run(["cargo", "build", "--locked", "--offline", "--example", "store_reference_activity"],
                       cwd=HERE.parents[1], check=True)
        rust = (HERE.parents[1] / os.environ.get("CARGO_TARGET_DIR", "target") /
                "debug/examples/store_reference_activity")
    with tempfile.TemporaryDirectory() as root:
        check(sys.argv[1], shutil.copytree(HERE / "reference/store", Path(root) / "store"), rust)
