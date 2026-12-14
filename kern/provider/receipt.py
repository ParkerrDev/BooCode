"""Decode the native records as a store client and compare Rust's committed rows."""
from pathlib import Path
from selectors import DefaultSelector, EVENT_READ
from struct import Struct, pack
from tempfile import TemporaryFile
import fcntl
import subprocess
import sys
import time

HERE = Path(__file__).resolve().parent
RUN, RECEIPT = map(Path, sys.argv[1:])
BASE = RUN.parent
REFERENCE = HERE / "reference"
HEADER = Struct("<6IQi5I")
TOOL = Struct("<4I")
USAGE = Struct("<7q")
HARNESSES = ("claude", "codex", "grok", "opencode")
STATES = {2: "completed", 3: "failed", 4: "declined", 5: "interrupted"}
OK = b"confirmed 2:ok\nidle\n"


def reduce(data, status=0, provider="claude", mode="default", error=0):
    p = subprocess.run([RECEIPT, provider, mode, str(status)], input=data, cwd=BASE,
                       env={}, capture_output=True, timeout=5)
    assert (p.returncode, p.stderr) == (error, b""), (p, data[:200])
    if error:
        assert not p.stdout
        return
    raw = p.stdout
    assert len(raw) <= 4212792
    (version, harness, lean, result, size, measured, context, reported, models,
     count, issues, failures, retained) = HEADER.unpack_from(raw)
    assert (version, harness, lean, result) == (1, HARNESSES.index(provider)+1, mode == "lean", status)
    assert measured in (0, 1) and (measured or context == 0)
    assert 0 <= failures <= issues <= count <= 4096 and retained == min(1024, count)
    assert -1 <= reported <= 8 and models <= max(1, reported)
    pos = HEADER.size
    body = raw[pos:pos+size].decode()
    pos += size
    assert body and size <= 2097152
    state = {0: "idle", 130: "stopped", 124: "failed", 1: "failed"}[result]
    head = (state, "error" if result else "assistant", body, count, issues,
            min(100000000, context) if measured else "~", lean if measured else "~")
    tools = []
    for i in range(count-retained+1, count+1):
        number, kind, a, b = TOOL.unpack_from(raw, pos)
        pos += TOOL.size
        assert number == i and a <= 1024 and b <= 1024
        tools.append((i, STATES[kind], raw[pos:pos+a].decode(), raw[pos+a:pos+a+b].decode()))
        pos += a+b
    usage = []
    for _ in range(models):
        n, *values = USAGE.unpack_from(raw, pos)
        pos += USAGE.size
        assert 0 <= n <= 200 and all(-1 <= v <= 10**12 for v in values)
        assert all(v == -1 for v in values[:5]) or min(values[:5]) >= 0
        usage.append((provider, raw[pos:pos+n].decode(), *("~" if v < 0 else v for v in values)))
        pos += n
    assert pos == len(raw)
    return head, tools, usage, reported, failures, context


def launch(provider, case, mode, *, timed=False):
    prompt = (case + ' "π"\n').encode()
    child = HERE / "fixture.py"
    cwd = BASE
    if provider == "grok":
        child = HERE / "grok_fixture.py"
        cwd = BASE / ("timed-grok" if timed else "receipt-grok") / case
        cwd.mkdir(parents=True)
    model = b""
    if provider == "opencode":
        child = HERE / "opencode_fixture.py"
        cwd = BASE / ("timed-opencode" if timed else "receipt-opencode") / case
        cwd.mkdir(parents=True)
        if case == "model":
            model = b"team/unit"
    root = bytes(cwd)
    launch = pack("<IIqIIIIII", 1, mode == "lean", 1, 1, 0, len(model), 0, 0, len(prompt))
    packet = launch + model + prompt + pack("<I", len(root)) + root
    args = [RUN, provider, child, "5000"]
    if timed:
        args.append("--activity")
    with subprocess.Popen(args, cwd=BASE, env={}, stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                          stderr=subprocess.PIPE, bufsize=0) as proc:
        prefix = b""
        if case == "stopmeta":
            proc.stdin.write(packet)
            with DefaultSelector() as poll:
                poll.register(proc.stdout, EVENT_READ)
                for _ in range(256):
                    assert poll.select(3)
                    part = proc.stdout.read(256)
                    assert part
                    prefix += part
                    if prefix.endswith(b"preview 7:waiting\n"):
                        break
                else:
                    raise AssertionError(prefix)
            packet = b"!"
        output, err = proc.communicate(packet, timeout=8)
        if timed:
            return prefix + output, err, proc.returncode
        assert not err
        data = prefix + output
        if provider == "opencode":
            expected = (REFERENCE / "opencode/streams" / f"{case}.out").read_bytes()
            code = {b"idle": 0, b"stopped": 130}.get(expected.splitlines()[-1], 1)
            assert (data, proc.returncode) == (expected, code), (case, data[:500], proc.returncode, expected[:500])
            if case == "stopmeta":
                with (cwd / "live-group").open("rb") as lock:
                    for _ in range(100):
                        try:
                            fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
                            break
                        except BlockingIOError:
                            time.sleep(.01)
                    else:
                        raise AssertionError("cancelled process group still holds the lock")
        return reduce(data, proc.returncode, provider, mode)


def timed_rows():
    states = ("", "Running", "Completed", "Failed", "Declined", "Interrupted")
    for provider, case in (("claude", "tools"), ("codex", "tools"), ("grok", "complete"),
                           ("grok", "failed"), ("opencode", "tools"), ("claude", "stopmeta")):
        data, side, status = launch(provider, case, "default", timed=True)
        plain = b"".join(line for line in data.splitlines(True) if not line.startswith(b"duration "))
        if case != "stopmeta":
            path = (REFERENCE / "opencode/streams/tools.out" if provider == "opencode"
                    else REFERENCE / f"{provider}-{case}.out")
            assert plain == path.read_bytes(), (provider, data)
        else:
            assert status == 130 and plain.endswith(b"stopped\n")
        expected = [s for s in plain.splitlines() if s.startswith(b"tool ")]
        observed, starts, elapsed = [], set(), {}
        while side:
            kind, width = Struct("<II").unpack_from(side)
            frame, side = side[8:8+width], side[8+width:]
            assert len(frame) == width
            if kind < 65536:
                continue
            i, state, ms, a, b = Struct("<IIqII").unpack_from(frame)
            assert kind == 65536 and 24 + a + b == width <= 2072
            if state == 1:
                starts.add(i)
            if state != 1 and i in starts:
                assert ms >= 0
                elapsed[i] = ms
            else:
                assert ms == -1
            observed.append(f"tool {i} {states[state]} {a}:".encode() + frame[24:24+a]
                            + f" {b}:".encode() + frame[24+a:])
        assert observed == expected and starts, (provider, observed, expected)
        wire = subprocess.check_output([RECEIPT, provider, "default", str(status), "timed"],
                                       input=data, env={}, timeout=5)
        count = HEADER.unpack_from(wire)[-1]
        assert HEADER.unpack_from(wire)[0] == 2
        times = Struct(f"<{count}q").unpack_from(wire, len(wire) - 8 * count)
        for i, ms in enumerate(times, 1):
            assert (ms >= 0) == (i in starts) and ms == elapsed.get(i, ms)
    print("ok   tool preview and durations (four harnesses, reversed results, failures, stop)")


def opencode_rows():
    streams = sorted((REFERENCE / "opencode/streams").glob("*.out"))
    turns = set((REFERENCE / "opencode/turns").glob("*.out"))
    assert len(streams) == 27 and len(turns) == 13
    for stream in streams:
        case = stream.stem
        head, tools, usage, _, _, _ = launch("opencode", case, "default")
        assert head[-2:] == ("~", "~")
        path = REFERENCE / "opencode/turns" / f"opencode-{case}-default.out"
        if path in turns:
            actual = "".join("|".join(map(str, row)) + "\n" for row in [head, *tools, *usage])
            assert actual == path.read_text(), (case, actual, path.read_text())
            turns.remove(path)
    assert not turns
    print("ok   OpenCode (27 Rust streams, 13 Rust turn measurements)")


def rust_rows():
    files = sorted((REFERENCE / "receipt").glob("*.out"))
    assert len(files) == 16
    for path in files:
        provider, case, mode = path.stem.split("-")
        head, tools, usage, _, _, _ = launch(provider, case, mode)
        actual = "".join("|".join(map(str, row)) + "\n" for row in [head, *tools, *sorted(usage)])
        expected = path.read_text()
        assert actual == expected, (path.name, actual, expected)
    for line in (REFERENCE / "cases.txt").read_text().splitlines():
        provider, case = line.split()
        data = (REFERENCE / f"{provider}-{case}.out").read_bytes()
        code = {b"idle": 0, b"timeout": 124, b"stopped": 130}.get(data.splitlines()[-1], 1)
        reduce(data, code, provider)


def replacements():
    data = (b"context 0\ncontext 42\nusage 1\n3:old 1 2 3 4 1 200\nconfirmed 2:ok\n"
            b"context 98\nusage 3\n1:x ? 0\n1:x 0 0 0 0 0 3\n? 0 0 0 0 0 ?\nidle\n")
    head, _, usage, reported, _, _ = reduce(data, mode="lean")
    assert head == ("idle", "assistant", "ok", 0, 0, 0, 1) and reported == 3
    assert usage == [("claude", "x", "~", "~", "~", "~", "~", 0),
                     ("claude", "", 0, 0, 0, 0, 0, "~")]
    unknown = [("claude", "", "~", "~", "~", "~", "~", "~")]
    assert reduce(OK)[2:4] == (unknown, -1)
    assert reduce(b"usage 1\n1:x ? 2\nusage 0\n" + OK)[2:4] == (unknown, 0)
    assert reduce(b"failed no report\n", 1)[2:4] == ([], -1)
    assert reduce(b"usage 0\nfailed empty report\n", 1)[2:4] == (unknown, 0)
    stop = reduce(b"usage 1\n? ? 5\nconfirmed 2:ok\nstopped\n", 130)
    assert stop[0][:3] == ("stopped", "error", "Stopped") and stop[2][0][-1] == 5
    assert reduce(b"context 9\ntimeout\n", 124)[0] == ("failed", "error", "Agent timed out", 0, 0, 9, 0)
    assert reduce(b"preview 5:idle\n\nconfirmed 5:a\nb:c\nidle\n")[0][2] == "a\nb:c"
    maximum = b"18446744073709551615"
    head, _, usage, _, _, raw = reduce(b"context " + maximum + b"\nusage 2\n? " + maximum +
                                      b" 1 0 0 0 4\n1:a 3 2 1 0 1 ?\n" + OK)
    assert raw == 2**64-1 and head[-2] == 100000000
    assert usage == [("claude", "", "~", "~", "~", "~", "~", 4),
                     ("claude", "a", "~", "~", "~", "~", "~", "~")]
    row = b"200:" + b"x"*199
    report = b"usage 8\n" + b"".join(row + str(i).encode() + b" 1000000000000 1 1 1 1 1000000000000\n"
                                      for i in range(8))
    assert len(reduce(report + OK)[2]) == 8
    assert reduce(b"confirmed 1: \nidle\n", provider="codex")[0][2] == " "
    body = b"x"*2097152
    assert reduce(b"confirmed 2097152:" + body + b"\nidle\n")[0][2].encode() == body


def activity():
    stream = (b"tool 1 Running 4:Read 4:a.rs\ntool 1 Running 4:Read 0:\n"
              b"tool 2 Running 4:Edit 0:\ntool 3 Declined 4:Tool 0:\n"
              b"tool 1 Completed 4:Tool 0:\ntool 1 Failed 4:Tool 0:\n"
              b"tool 2 Failed 4:Edit 4:b.rs\ntool 4 Running 4:Tool 0:\n")
    head, tools, _, _, failures, _ = reduce(stream + b"stopped\n", 130)
    assert (head[3:5], failures) == ((4, 3), 2)
    assert tools == [(1, "completed", "Read", "a.rs"), (2, "failed", "Edit", "b.rs"),
                     (3, "declined", "Tool", ""), (4, "interrupted", "Tool", "")]
    window = b"tool 1 Running 1:a 0:\n" + b"".join(
        f"tool {i} Completed 1:b 0:\n".encode() for i in range(2, 4097))
    late = b"tool 1 Completed 1:a 0:\ntool 1 Failed 1:a 0:\n"
    head, tools, _, _, failures, _ = reduce(window + late + OK)
    assert (head[3:5], failures) == ((4096, 0), 0)
    assert len(tools) == 1024 and tools[0][0] == 3073 and tools[-1][0] == 4096
    assert reduce(window + b"tool 1 Failed 1:a 0:\n" + OK)[4] == 1
    reduce(window + b"tool 4097 Completed 1:b 0:\n" + OK, error=65)


def invalid():
    prefixes = [
        b"context -1\n", b"context +1\n", b"context 18446744073709551616\n",
        b"context 00\n", b"usage 9\n", b"usage 1\n? 0 2 3 1 5\n",
        b"usage 1\n? ? 1000000000001\n", b"usage 1\n? ? -1\n", b"usage 1\n? ? ?x\n",
        b"usage 1\n201:" + b"x"*201 + b" ? ?\n", b"usage 1\n1:\xff ? 1\n",
        b"tool 2 Running 1:x 0:\n", b"tool 0 Failed 1:x 0:\n", b"tool 1 Done 1:x 0:\n",
        b"tool 1 Failed 1:x 1:\t\n", b"tool 1 Running 257:" + b"a"*257 + b" 0:\n",
        b"preview 3:a\n", b"preview 1:\x00\n", b"preview 1:\xff\n", b"progress 4:bad\n",
        b"confirmed 1:x\n", b"unknown\n", b"failed error\n", b"stopped\n", OK,
        b"confirmed 2097153:" + b"a"*2097153 + b"\n",
    ]
    for prefix in prefixes:
        reduce(prefix + OK, error=65)
    for bad in (b"", b"idle\n", OK[:-1], OK+b"context 4\n", b"preview 2:ok\nidle\n",
                b"confirmed 0:\nidle\n", b"confirmed 1: \nidle\n", b"usage 1\n? ? ?\n"):
        reduce(bad, error=65)
    for status in (1, 124, 130):
        reduce(OK, status, error=65)
    reduce(b"failed a\nidle\n", 1, error=65)
    reduce(b"failed \n", 1, error=65)
    reduce(b"tool 1 Running 1:x 0:\n" + OK, provider="grok", error=65)
    reduce(OK, "-0", error=64)
    reduce(OK, 127, error=64)
    reduce(OK, provider="other", error=64)
    reduce(OK, mode="guess", error=64)
    reduce(OK, provider="grok", mode="lean", error=64)
    request = b"permission " + b"a"*32 + b" 3:ask\n"
    for prefix in (request, request + b"permission-clear " + b"b"*32 + b"\n"):
        reduce(prefix + OK, provider="grok", error=65)


def limits():
    # The event cap includes confirmation and the terminal marker.
    prefix = b"context 1\n" * (524288-2)
    assert reduce(prefix + OK)[-1] == 1
    reduce(prefix + b"context 2\n" + OK, error=65)
    # Both lengths are structurally valid. Reuse the first 63 MiB on disk.
    with TemporaryFile(dir=BASE) as source:
        preview = b"preview 1048576:" + b"x"*1048576 + b"\n"
        for _ in range(63):
            source.write(preview)
        at = source.tell()
        remaining = 64*1024*1024 - at - len(b"preview 0000000:\n") - len(OK)
        for extra, status in ((0, 0), (1, 65)):
            source.seek(at)
            n = remaining + extra
            source.write(f"preview {n}:".encode() + b"x"*n + b"\n" + OK)
            assert source.tell() == 64*1024*1024 + extra
            source.seek(0)
            p = subprocess.run([RECEIPT, "codex", "default", "0"], stdin=source, cwd=BASE,
                               env={}, capture_output=True, timeout=5)
            assert (p.returncode, p.stderr, bool(p.stdout)) == (status, b"", not extra)


rust_rows()
timed_rows()
opencode_rows()
limits()
replacements()
activity()
invalid()
print("ok   receipt (16 Rust store cases, 79 streams, replacement, bounds and malformed inputs)")
