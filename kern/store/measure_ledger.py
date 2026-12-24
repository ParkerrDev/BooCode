"""Measure process time, child CPU and optional sync call intervals on disposable histories."""
from hashlib import sha256
import os
from pathlib import Path
import resource
import shutil
from struct import Struct
import subprocess
import sys
from tempfile import TemporaryDirectory
from time import monotonic_ns

from measure_format import REF, contents, order

sys.path.insert(0, os.environ["SLOP_TREE"])
from forms.log import MAGIC, Put, record
from forms.storage import decode, encode
from forms.table import Table
from schema_cases import OPTIONAL

TIMES = Struct("<QQQ")
PROBE = """
  buf probe_times[24];
  var probe_ns;
  var probe_count;
  proc probe_clock() {
    try let value=monotonic() else { fail("probe clock unavailable"); }
    return value;
  }

  proc probe_sync(descriptor) {
    let start=probe_clock();
    try sync(descriptor) else { fail("probe sync failed"); }
    probe_ns=probe_ns+probe_clock()-start;
    probe_count=probe_count+1;
    return 0;
  }
"""


def instrument(source):
    start = source.index("  proc publish_frame(start,n) {")
    end = source.index("  proc log_append(", start)
    frame = source[start:end]
    assert frame.count("try sync(") == 4 and frame.count("return 0;") == 1
    lines = []
    for line in frame.splitlines():
        if "try sync(" in line:
            descriptor = line.split("sync(")[1].split(")")[0]
            assert descriptor in ("fd", "directory")
            line = f"    probe_sync({descriptor});"
        lines.append(line)
    frame = "\n".join(lines).replace("    let gn=", "    let began=probe_clock();\n    let gn=")
    frame = frame.replace("    return 0;", """    store64(probe_times,0,u64(probe_clock()-began));
    store64(probe_times,8,u64(probe_ns));
    store64(probe_times,16,u64(probe_count));
    write(2,probe_times,0,24);
    return 0;""")
    fields, procs = PROBE.split("  proc ", 1)
    marker = "  var dir_n;"
    assert source[:start].count(marker) == 1
    prefix = source[:start].replace(marker, marker + fields)
    return prefix + "  proc " + procs + frame + "\n" + source[end:]


def build(work, path, side, timed):
    code = Path(path).read_text()
    task = work/f"store{side}.kn"
    task.write_text(instrument(code) if timed else code)
    exe = task.with_suffix("")
    subprocess.run([os.environ["SLOP"], "build", task, "--opt", "--files", "--io",
                    "--include", os.environ["SLOP_TREE"], "-o", exe], check=True, timeout=60)
    data = exe.read_bytes()
    print(side, f'"{sha256(data).hexdigest()}"', len(data))
    return exe


def digest(label, i):
    return sha256(f"{label}/{i}".encode()).hexdigest()[:32]


def history(n):
    # These rows exercise relational integrity. Identity and proof strings
    # are synthetic. Only the separate watcher tests dispatch real packets.
    m = decode((REF/"store/messages.ktb").read_bytes())
    messages, turns, issues, tickets = [], [], [], []
    for i in range(1, n+1):
        key = digest("turn", i)
        prompt = f"task {i}"
        j = len(m.rows) + len(messages) + 1
        messages.extend([(j, 1, "user", prompt, None), (j+1, 1, "assistant", "saved", None)])
        turns.append((i, key, 1, j, j+1, 22, 1))
        issues.append((i, key, 0))
        tickets.append((i, digest("ticket", i), "d"*32, 1, 1, 1, i, "a"*64, "b"*64,
                        "c"*64, j, prompt, key))
    return {"messages": messages, "reply_turns": turns, "turn_issues": issues, "send_tickets": tickets}


def fixture(work, label, n, replay):
    root = shutil.copytree(REF/"store", work/label)
    (root/"lock").touch(mode=0o600)
    tables = history(n)
    stamp = sha256()
    for name, rows in tables.items():
        path = root/f"{name}.ktb"
        base = decode(path.read_bytes()) if path.exists() else Table(tuple(OPTIONAL[name].split()), ())
        count = len(rows)//2 if replay else len(rows)
        data = encode(Table(base.columns, base.rows + tuple(rows[:count])))
        path.write_bytes(data)
        stamp.update(data)
    log = MAGIC
    if replay:
        frames = []
        for i in range(n//2, n, 128):
            ops = []
            for name, rows in tables.items():
                stride = 2 if name == "messages" else 1
                ops.extend(Put(name, 1, row) for row in rows[i*stride:(i+128)*stride])
            frames.append(record(ops))
        log += b"".join(frames)
    stamp.update(log)
    (root/"log.ktl").write_bytes(log)
    print(label, n, len(log), f'"{stamp.hexdigest()}"')
    return root, log


def observe(exe, root, edit, timed):
    args = ("edit", "1") if edit else ("check-links",)
    before = resource.getrusage(resource.RUSAGE_CHILDREN)
    start = monotonic_ns()
    result = subprocess.run([exe, root, *args], input=b"Revised text" if edit else b"",
                            env={}, capture_output=True, timeout=15, check=True)
    elapsed = monotonic_ns()-start
    after = resource.getrusage(resource.RUSAGE_CHILDREN)
    user = round((after.ru_utime-before.ru_utime)*1e9)
    system = round((after.ru_stime-before.ru_stime)*1e9)
    assert result.stdout == (b"" if edit else b"ok\n")
    if timed and edit:
        publish, sync, calls = TIMES.unpack(result.stderr)
        assert calls in (1, 2) and 0 < sync <= publish <= elapsed
        return elapsed, user, system, publish, sync, calls
    assert not result.stderr
    return elapsed, user, system, None, None, None


def compare(root, log, programs, edit, timed, starts):
    path = root/"log.ktl"
    original = contents(root)
    expected = None
    for i, first in enumerate(starts):
        results = {}
        for side in (first, 1-first):
            results[side] = observe(programs[side], root, edit, timed)
            saved = path.read_bytes()
            if edit:
                assert saved.startswith(log) and len(saved) > len(log)
                if expected is None:
                    expected = saved
                assert expected == saved
                if timed:
                    assert results[side][-1] == (2 if len(log) == 4 else 1)
                # Publishing an edit must not damage any input image. The
                # candidate checks each committed history outside the timer.
                check = subprocess.run([programs[1], root, "check-links"], input=b"", env={},
                                       capture_output=True, timeout=15, check=True)
                assert check.stdout == b"ok\n" and not check.stderr
                with path.open("r+b") as f:
                    f.truncate(len(log))
                    os.fsync(f.fileno())
            else:
                assert saved == log
        if i >= 4:
            print(i-3, first, *("~" if v is None else v for v in (*results[0], *results[1])))
    assert contents(root) == original


def main():
    if len(sys.argv) not in (4, 5) or sys.argv[4:] not in ([], ["--probe"]):
        raise SystemExit("usage: measure_ledger.py TEMP_DIR EARLIER_SOURCE CURRENT_SOURCE [--probe]")
    timed = bool(sys.argv[4:])
    with TemporaryDirectory(dir=sys.argv[1]) as tmp:
        work = Path(tmp)
        print("table executables {\nbuild sha256 bytes")
        programs = [build(work, path, i, timed) for i, path in enumerate(sys.argv[2:4])]
        print("}\ntable histories {\nlayout tickets log_bytes inputs_sha256")
        cases = [("short", 32, False), ("large", 16384, False), ("replay", 8192, True)]
        inputs = {key: fixture(work, key, size, replay) for key, size, replay in cases}
        print("}")
        starts = order(True)
        for label, (root, log) in inputs.items():
            for edit in (False, True):
                name = "edit" if edit else "audit"
                print(f"table {name}_{label} {{")
                print("sample first_side", *(f"{s}_{k}" for s in ("earlier", "current")
                      for k in ("wall_ns", "user_ns", "system_ns", "publish_ns", "sync_ns", "calls")))
                compare(root, log, programs, edit, timed, starts)
                print("}", flush=True)


if __name__ == "__main__":
    main()
