"""Drive one native watcher per disposable turn with the real provider tasks."""
from dataclasses import replace
import fcntl
import json
import os
from pathlib import Path
import re
from selectors import DefaultSelector, EVENT_READ
from struct import pack
import subprocess
import sys
import tempfile
import time

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent / "store"))
from receipts import FROZEN, PROFILES, PROVIDER, project, setup, state
from replay import STORE, Put, apply, encode, read, record, run
from turns import accepted, rejected, STALE
from writes import image
from compact import compact
from forms.table import parse

BIN = Path(STORE).parent


def command(data, harness="claude", limit=6000, executable=None):
    child = PROVIDER / (f"{harness}_fixture.py" if harness in ("grok", "opencode") else "fixture.py")
    return [BIN / "watch", BIN, data, "61", PROFILES[harness], executable or child, str(limit)]


def frame(case):
    prompt = (case + ' "π"\n').encode()
    if case == "pressure":
        prompt += b"x" * 96000
    return pack("<I", len(prompt)) + prompt


def invoke(data, case, harness="claude", **options):
    result = subprocess.run(command(data, harness, **options), input=frame(case),
                            timeout=12, capture_output=True)
    assert result.returncode == 0 and not result.stderr, (result, result.stderr)
    return result.stdout


def header(prefix):
    match = re.fullmatch(rb"started 61 ([0-9a-f]{32}) ([01])\n", prefix)
    assert match, prefix
    return match[1].decode(), int(match[2])


def terminal(data):
    first, sep, answer = data.partition(b"\n")
    key, mode = header(first + sep)
    row, = parse(answer.decode()).rows
    assert row[:2] == (61, key)
    return key, mode, row[2], row[3]


def sample(work, case, harness, lean, name):
    data, initial = setup(work, name, harness, lean)
    if harness == "grok":
        root = work / case
        root.mkdir()
        stat = root.stat()
        ops = [Put("projects", 1, (3, "Turn fixture", json.dumps([str(root)]), None)),
               Put("folder_identities", 1, (2, 3, str(root), f"{stat.st_dev}:{stat.st_ino}"))]
        initial = apply(initial, [ops], dict.fromkeys(initial, 1))
        for op in ops:
            (data / f"{op.table}.ktb").write_bytes(encode(initial[op.table]))
    return data, initial


def started(task):
    with DefaultSelector() as selector:
        selector.register(task.stdout, EVENT_READ)
        assert selector.select(4), "no start confirmation"
    prefix = task.stdout.readline()
    header(prefix)
    return prefix


def cancel(data, case, harness="claude"):
    with subprocess.Popen(command(data, harness), stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                          stderr=subprocess.PIPE) as task:
        task.stdin.write(frame(case))
        task.stdin.flush()
        prefix = started(task)
        key, _ = header(prefix)
        rejected(data, "recover", "61", key, reason="Thread already has a running agent")
        before = image(data)
        other = subprocess.run(command(data, harness), input=frame("paired"), timeout=3, capture_output=True)
        assert other.returncode == 2 and b"already" in other.stderr and image(data) == before
        # The fake client needs time to emit its tool before cancellation.
        time.sleep(.25)
        out, err = task.communicate(b"!", timeout=6)
        assert (task.returncode, err) == (0, b""), (out, err)
    return prefix + out


def references(work):
    paths = sorted((FROZEN / "receipt").glob("*.out"))
    assert len(paths) == 16
    # A model override is covered by store/receipts.py, outside the stock launch.
    paths.extend(p for p in sorted((FROZEN / "opencode/turns").glob("*.out"))
                 if p.name != "opencode-model-default.out")
    assert len(paths) == 28
    for path in paths:
        harness, case, mode = path.stem.split("-")
        lean = int(mode == "lean")
        data, initial = sample(work, case, harness, lean, path.stem)
        earliest = int(time.time()) - 1
        start = time.monotonic_ns()
        result = cancel(data, case, harness) if case == "stopmeta" else invoke(data, case, harness)
        key, flags, reply, status = terminal(result)
        saved = state(data, initial)
        assert len(read(image(data)).transactions) == 2
        assert flags == lean and not saved["live_turns"].rows
        row, = saved["reply_turns"].rows
        elapsed = row[5]
        assert 0 <= elapsed <= (time.monotonic_ns()-start)//1000000 + 1
        assert row[1] == key and row[4] == reply
        if case == "stopmeta":
            assert elapsed >= 200
        # The independent store projection uses 48 as its fixed test duration.
        normal = replace(saved["reply_turns"], rows=((*row[:5], 48, row[6]),))
        view = project(saved | {"reply_turns": normal}, key, row[3], reply, status, earliest)
        assert view == path.read_text(), (path.name, view, path.read_text())
        compact(data)
        rejected(data, "finish", "61", key, "assistant", "1", data=b"late", reason=STALE)
        assert accepted(run(data, "table", "reply_turns", "1")) == row


def opencode_faults(work):
    for case, reason in (("malformed", "Invalid structured provider response"),
                         ("restart", "Provider ended without a complete reply"),
                         ("refusal", "The agent stopped early:")):
        data, initial = setup(work, "error-" + case, "opencode")
        assert terminal(invoke(data, case, "opencode"))[3] == "failed"
        saved = state(data, initial)
        row = saved["messages"].rows[-1]
        assert row[2] == "error" and row[3].startswith(reason), row
        assert not saved["live_turns"].rows and not saved["reply_context"].rows

    # A corrupt launch after store acceptance must never reach the runner.
    fake = work / "bad-launch"
    fake.mkdir()
    data, _ = setup(work, "bad-header", "opencode")
    (data / "thread-61.lock").touch(mode=0o600)
    cmd = command(data, "opencode")
    cmd[1] = fake
    (fake / "store").write_text("""#!/usr/bin/python3 -I
import pathlib, sys
assert sys.argv[2:] == ["watch-start", "61", "OpenCode"]
pathlib.Path(__file__).with_name("seen").write_bytes(sys.stdin.buffer.read())
sys.stdout.buffer.write(pathlib.Path(__file__).with_name("packet").read_bytes())
""")
    (fake / "store").chmod(0o700)
    root = bytes(work / "project")
    for mode, roots, key in ((1, 1, b"a"*32), (0, 2, b"a"*32), (0, 1, b"g"*32),
                              (0, 1, b"a"*31 + b"\0")):
        packet = key + pack("<IIq6I", 1, mode, 61, roots, 0, 0, 0, 0, 1) + b"x"
        (fake / "packet").write_bytes(packet + (pack("<I", len(root)) + root)*roots)
        p = subprocess.run(cmd, input=frame("split"), capture_output=True, timeout=5)
        assert p.returncode == 2 and not p.stdout and b"start not confirmed" in p.stderr, p
        assert (fake / "seen").read_bytes() == frame("split")[4:]
        (fake / "seen").unlink()


def workspace_image(data):
    return {p.name: (s.st_ino, s.st_size, s.st_ctime_ns, s.st_mtime_ns)
            for p in data.iterdir() for s in (p.lstat(),)}


def faults(work):
    data, _ = setup(work, "incompatible")
    (data / "reply_usage.ktb").write_bytes(b"KTB2")
    for existing in (False, True):
        if existing:
            (data / "thread-61.lock").touch(mode=0o600)
            (data / "lock").touch(mode=0o600)
        before = workspace_image(data)
        result = subprocess.run(command(data), input=frame("paired"), timeout=5, capture_output=True)
        assert result.returncode == 2 and not result.stdout, result
        assert result.stderr == b"This workspace uses a newer format. Update P3 Code before opening it.\n", result
        assert workspace_image(data) == before
    data, _ = setup(work, "invalid")
    before = image(data)
    for raw in (b"", b"1", pack("<I", 0), pack("<I", 131073), pack("<I", 2)+b"x",
                pack("<I", 1)+b" ", pack("<I", 1)+b"\xff"):
        result = subprocess.run(command(data), input=raw, timeout=5, capture_output=True)
        assert result.returncode and not result.stdout and image(data) == before
    for args in (command(data, "codex"), command(data, limit=0),
                 command(data) + ["preview"], command(data) + ["bound", "review"],
                 command(data) + ["bound", "review", "1000"],
                 command(data, "grok") + ["bound", "review", "0"],
                 command(data, "grok") + ["bound", "preview", "review", "120001"]):
        result = subprocess.run(args, input=frame("paired"), timeout=5, capture_output=True)
        assert result.returncode and not result.stdout and image(data) == before
    data, initial = setup(work, "broken")
    key, _, _, status = terminal(invoke(data, "paired", executable=work / "missing"))
    assert status == "failed"
    saved = state(data, initial)
    assert not saved["live_turns"].rows and saved["reply_turns"].rows[0][1] == key
    assert saved["messages"].rows[-1][2:4] == ("error", "Provider exited without a valid reply receipt")
    data, initial = setup(work, "deadline")
    assert terminal(invoke(data, "timeout", limit=450))[3] == "failed"
    assert state(data, initial)["messages"].rows[-1][3] == "Agent timed out"
    data, initial = setup(work, "pressure")
    assert terminal(invoke(data, "pressure"))[3] == "idle"
    assert state(data, initial)["messages"].rows[-2][3].encode() == frame("pressure")[4:]
    data, initial = setup(work, "cancel")
    assert terminal(cancel(data, "cancel"))[3] == "stopped"
    with (work / "project/live-group").open("rb") as lock:
        fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
    assert state(data, initial)["messages"].rows[-1][3] == "Stopped"


def superseded(work):
    data, initial = setup(work, "late")
    with subprocess.Popen(command(data), stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                          stderr=subprocess.PIPE) as task:
        task.stdin.write(frame("stopmeta"))
        task.stdin.flush()
        key, _ = header(started(task))
        # Another owner commits and moves on before the first callback.
        accepted(run(data, "finish", "61", key, "stopped", "1", data=b""))
        thread, other, *_ = accepted(run(data, "begin", "61", "Claude", data=b"replacement"))
        before = image(data)
        out, err = task.communicate(b"!", timeout=6)
        assert task.returncode == 2 and not out and STALE.encode() in err
        assert image(data) == before and thread == 61 and key != other
        assert state(data, initial)["live_turns"].rows[-1][1] == other
    accepted(run(data, "recover", "61", other))


def launched_mode(work):
    data, initial = setup(work, "change mode")
    with subprocess.Popen(command(data), stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                          stderr=subprocess.PIPE) as task:
        task.stdin.write(frame("stopmeta"))
        task.stdin.flush()
        prefix = started(task)
        assert header(prefix)[1] == 0
        change = Put("harness_modes", 1, (1, "claude", 1))
        (data / "log.ktl").write_bytes(image(data) + record([change]))
        time.sleep(.25)
        out, err = task.communicate(b"!", timeout=6)
        assert task.returncode == 0 and not err
        _, _, reply, status = terminal(prefix + out)
        assert status == "stopped"
        assert state(data, initial)["reply_context"].rows == ((reply, 23, 0),)


def invalid_completions(work):
    # Corrupt only the store's acknowledgement after the actual commit.
    tools = work / "finish-tools"
    tools.mkdir()
    for name in ("provider", "receipt"):
        (tools / name).symlink_to(BIN / name)
    proxy = tools / "store"
    proxy.write_text("""#!/usr/bin/python3 -I
from pathlib import Path
import os, subprocess, sys
store = %r
if sys.argv[2] != "finish-receipt":
    os.execv(store, [store, *sys.argv[1:]])
row = subprocess.check_output([store, *sys.argv[1:]])
header, body = row.splitlines()
thread, turn, reply, status = body.split()
wrong = b'"' + (b'0' if turn[1:2] != b'0' else b'1') + turn[2:]
cases = [row[:-1], row + row, row.replace(header, b'unknown'),
         row.replace(b'61 ', b'62 ', 1), row.replace(turn, wrong),
         row.replace(status, b'"other"')]
for bad in (b'0', b'01', b'-1', b'+1', b'9223372036854775808', b'~'):
    cases.append(row.replace(b' ' + reply + b' ', b' ' + bad + b' '))
sys.stdout.buffer.write(cases[int(Path(sys.argv[1]).name.split('-')[-1])])
""" % str(BIN / "store"))
    proxy.chmod(0o700)
    for i in range(12):
        data, initial = setup(work, f"invalid-completion-{i}")
        args = command(data)
        args[1] = tools
        result = subprocess.run(args, input=frame("paired"), capture_output=True, timeout=12)
        assert result.returncode == 2 and b"finish not confirmed" in result.stderr, (i, result)
        turn, _ = header(result.stdout)
        saved = state(data, initial)
        assert not saved["live_turns"].rows and saved["reply_turns"].rows[-1][1] == turn
    print("watch: 12 malformed completion rows refused after verified commits")


def closed_reader(work):
    data, initial = setup(work, "lost")
    with subprocess.Popen(command(data), stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                          stderr=subprocess.PIPE) as task:
        task.stdout.close()
        task.stdin.write(frame("paired"))
        task.stdin.close()
        assert task.wait(timeout=6) != 0
    saved = state(data, initial)
    assert not saved["live_turns"].rows
    assert saved["messages"].rows[-1][2:4] == ("error", "Stopped")
    assert not saved["reply_context"].rows


with tempfile.TemporaryDirectory(dir=os.environ["STORE_TMP"]) as root:
    references(Path(root))
    opencode_faults(Path(root))
    faults(Path(root))
    superseded(Path(root))
    launched_mode(Path(root))
    closed_reader(Path(root))
    invalid_completions(Path(root))
print("watch: 28 Rust outcomes including 12 stock OpenCode turns, child streams, receipts and reopened stores passed")
print("watch: invalid starts, thread exclusion, stale completion, cancellation, timeout and pressure passed")
