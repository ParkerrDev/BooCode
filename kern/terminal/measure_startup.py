"""Compare real terminal launches through a saved first edit on Linux."""
from contextlib import closing
from hashlib import sha256
import platform
import os
from pathlib import Path
import pty
from resource import RUSAGE_CHILDREN, getrusage
from select import select
from statistics import median
import subprocess
import sys
from tempfile import TemporaryDirectory
import termios
from time import monotonic_ns, sleep

from compare import QUIT, TAB, synthetic
from editor_test import saved
from forms.source import parse
from forms.table import Table, encode
from measure_opening import frontend
from pty_test import ENTER, LEAVE

sys.path.insert(0, str(Path(__file__).resolve().parents[2] / "bin"))
from terminal_resources import family

KEY = "λ".encode()
CARET = "▏".encode()
COLUMNS = ("open_ns", "key_ns", "usable_ns", "step_ns", "cpu_us", "rss_kib", "pss_kib", "tasks")


def observe(master, marker):
    data = bytearray()
    deadline = monotonic_ns()+5_000_000_000
    while len(data) < 4194304:
        left = deadline-monotonic_ns()
        if left <= 0 or not select([master], [], [], left/1e9)[0]:
            break
        data.extend(os.read(master, 65536))
        if marker in data:
            return monotonic_ns(), data
    raise RuntimeError((marker, data[-200:]))


def cpu():
    usage = getrusage(RUSAGE_CHILDREN)
    return round((usage.ru_utime+usage.ru_stime)*1e6)


def idle(pid):
    before = family(pid)
    begin = monotonic_ns()
    sleep(1)
    after = family(pid)
    duration = monotonic_ns()-begin
    assert before.keys() == after.keys()
    return duration, sum(after[k][0]-before[k][0] for k in before), os.sysconf("SC_CLK_TCK")


def interact(child, master, slave, started, drafts, measure_idle):
    opened, screen = observe(master, b"^Q quit")
    assert screen.startswith(ENTER) and b"Slot 1" in screen and CARET in screen
    assert not termios.tcgetattr(slave)[3] & (termios.ICANON | termios.ECHO)
    typed = monotonic_ns()
    assert os.write(master, KEY) == len(KEY)
    echoed, _ = observe(master, list(drafts.values())[-1]+KEY+CARET)
    step = None
    if len(drafts) == 4:
        switched = monotonic_ns()
        assert os.write(master, TAB) == 1
        visible, _ = observe(master, drafts[2]+CARET)
        step = visible-switched
    members = family(child.pid)
    assert len(members) == 3
    waiting = idle(child.pid) if measure_idle else None
    assert os.write(master, QUIT) == 1
    observe(master, LEAVE)
    assert child.wait(timeout=4) == 0 and not child.stderr.read()
    return (opened-started, echoed-typed, echoed-started, step), members, waiting


def trial(build, db, private, drafts, measure_idle):
    viewer = build / ".build/viewer"
    launcher = [viewer] if viewer.is_file() else [sys.executable, "-I", "-B", build/"terminal.py"]
    command = [*launcher, "--edit", private, "--slot", "1", db, *map(str, drafts)]
    master, slave = pty.openpty()
    with closing(os.fdopen(master, "rb", buffering=0)), closing(os.fdopen(slave, "rb", buffering=0)):
        termios.tcsetwinsize(slave, (38, 132))
        original = termios.tcgetattr(slave)
        before = cpu()
        start = monotonic_ns()
        with subprocess.Popen(command, stdin=slave, stdout=slave, stderr=subprocess.PIPE,
                              start_new_session=True, cwd=build) as child:
            try:
                times, members, waiting = interact(child, master, slave, start, drafts, measure_idle)
            finally:
                if child.poll() is None:
                    child.kill()
        total = cpu()-before
        assert termios.tcgetattr(slave) == original
    expected = drafts.copy()
    expected[list(drafts)[-1]] += KEY
    assert {key: row[-1].encode() for key, row in saved(private, db).items()} == expected
    memory = [sum(item[i] for item in members.values()) for i in (2, 1)]
    return (*times, total, *memory, len(members)), waiting


def prefill(module, db, private, drafts):
    module.write = lambda data: None
    with module.launch(private, "1", [db, *map(str, drafts)]) as task:
        for key in drafts:
            module.exchange(task, (132, 38), TAB+drafts[key])
        module.exchange(task, (132, 38), QUIT)
        assert task.wait(timeout=5) == 0
    assert {key: row[-1].encode() for key, row in saved(private, db).items()} == drafts


def samples(pair, modules, count):
    drafts = {2: b""} if count == 1 else {n: f"pane {n}".encode() for n in range(2, 6)}
    for i in range(36):
        for which in (i%2, 1-i%2):
            with TemporaryDirectory() as folder:
                root = Path(folder)
                db = synthetic(root, "store")
                private = root / "private"
                if count == 4:
                    prefill(modules[which], db, private, drafts)
                result, waiting = trial(pair[which], db, private, drafts, 4 <= i < 7)
                if i >= 4:
                    yield (i-3, which, *result), waiting


PROGRAMS = (".build/terminal", ".build/session", ".build/store")
STAMP = ("candidate", "program", "sha256", "architecture", "kernel", "python")
KEYS = ("sample", "candidate")
IDLE = ("elapsed_ns", "ticks", "ticks_per_second")
MODES = (("first", 1), ("resume", 4))


def executables(builds):
    for index, root in enumerate(builds):
        launcher = ".build/viewer" if (root / ".build/viewer").is_file() else "terminal.py"
        for name in (launcher, *PROGRAMS):
            digest = sha256((root/name).read_bytes()).hexdigest()
            yield index, name, digest, platform.machine(), platform.release(), platform.python_version()


def table(name, fields, rows):
    body = encode(Table(fields, tuple(rows)))
    return f"table {name} {{\n{body}\n}}\n"


def capture(builds):
    hashes = list(executables(builds))
    evidence = [table("executables", STAMP, hashes)]
    modules = [frontend(path) for path in builds]
    for name, panes in MODES:
        results = list(samples(builds, modules, panes))
        evidence.append(table(name, KEYS+COLUMNS, [row for row, _ in results]))
        evidence.append(table(name+"_idle", KEYS+IDLE,
                              [row[:2]+extra for row, extra in results if extra]))
    if list(executables(builds)) != hashes:
        raise ValueError("terminal changed during benchmark")
    return "\n".join(evidence)


def checked(records, columns, count):
    order = [(i, index) for i in range(1, count+1) for index in ((i-1)%2, i%2)]
    if records.columns != KEYS+columns or [r[:2] for r in records.rows] != order:
        raise ValueError("missing or misordered trials")
    return records.rows


def summarize(text):
    assets, rest = parse(text)
    programs = assets["executables"].value
    inventory = []
    for n in (0, 1):
        launchers = [name for index, name, *_ in programs.rows
                     if index == n and name in ("terminal.py", ".build/viewer")]
        if len(launchers) != 1:
            raise ValueError("expected one terminal launcher")
        inventory.extend((n, p) for p in (*launchers, *PROGRAMS))
    if (rest.strip() or programs.columns != STAMP or
            [r[:2] for r in programs.rows] != inventory or
            len({r[3:] for r in programs.rows}) != 1 or
            any(len(r[2]) != 64 or int(r[2], 16) < 1 for r in programs.rows)):
        raise ValueError("missing program or unmatched environment")
    for name, count in MODES:
        rows = checked(assets[name].value, COLUMNS, 32)
        intervals = checked(assets[name+"_idle"].value, IDLE, 3)
        for n in (0, 1):
            for col, field in enumerate(COLUMNS, 2):
                values = [r[col] for r in rows if r[1] == n]
                if field == "step_ns" and count == 1:
                    if any(v is not None for v in values):
                        raise ValueError("unexpected pane switch")
                    continue
                if not all(type(v) is int and v > 0 for v in values):
                    raise ValueError("invalid measurement")
                if field == "tasks" and set(values) != {3}:
                    raise ValueError("unexpected process count")
                middle = median(values)
                mad = median(abs(t-middle) for t in values)
                yield name, n, field, middle, sorted(values)[30], mad
            for sample, candidate, duration, ticks, hz in intervals:
                if duration < 1_000_000_000 or ticks < 0 or hz <= 0:
                    raise ValueError("invalid idle interval")
                if n == candidate:
                    yield name, n, "idle_percent", sample, 100e9*ticks/(hz*duration)


def main(argv):
    if len(argv) != 2 or not __debug__:
        raise SystemExit("use measure_startup.py BEFORE AFTER or measure_startup.py --read FILE")
    report = argv[0] == "--read"
    text = Path(argv[1]).read_text() if report else capture([Path(p).resolve() for p in argv])
    rows = list(summarize(text))
    if not report:
        print(text, end="")
    for row in rows:
        print(*row, file=sys.stdout if report else sys.stderr)


if __name__ == "__main__":
    main(sys.argv[1:])
