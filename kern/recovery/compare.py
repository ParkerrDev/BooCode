"""Compare private session state across real process exits and failed saves."""
from contextlib import ExitStack, contextmanager
import fcntl
import os
from pathlib import Path
import resource
import select
import signal
import stat
import subprocess
import sys

sys.path.insert(0, os.environ["KERN_TREE"])
from forms.storage import decode, encode
from forms.table import Table

ROOT = Path(sys.argv[1])
EXE = ROOT / "session"
REF = Path(__file__).parent / "reference"
A = "0123456789abcdef" * 2
B = "0123456789abcdef" + "0" * 16
LIMIT = 16 << 20
COLUMNS = tuple("version workspace client window revision project thread parent pane anchor caret draft".split())


def args(path, workspace=A, client="desktop", slot=0):
    return [EXE, path, workspace, client, str(slot)]


def run(path, data=b"", *scope, **options):
    return subprocess.run(args(path, *scope), input=data, capture_output=True, timeout=15, **options)


def success(p, output):
    assert (p.returncode, p.stderr, p.stdout) == (0, b"", output), (
        p.args, p.returncode, p.stderr, p.stdout[:160], output[:160])


def failure(p, error, prefix=b""):
    assert p.returncode == 2 and p.stdout == prefix and error in p.stderr, (
        p.args, p.returncode, p.stderr, p.stdout[:160], error)


def frozen(name):
    return (REF / (name + ".in")).read_bytes(), (REF / (name + ".out")).read_bytes()


def read_exact(p, n):
    data = bytearray()
    while len(data) < n:
        readable = select.select([p.stdout, p.stderr], [], [], 5)[0]
        assert p.stdout in readable, (p.args, p.poll(), data[:80])
        block = os.read(p.stdout.fileno(), n - len(data))
        assert block, (p.args, p.poll(), data[:80])
        data.extend(block)
    return bytes(data)


@contextmanager
def window(path, *scope, tool=EXE, opening=False):
    command = [tool, *args(path, *scope)[1:]]
    if opening:
        command.append("panes")
    with subprocess.Popen(command, stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                          stderr=subprocess.PIPE, bufsize=0) as p:
        try:
            yield p
        finally:
            if p.poll() is None:
                p.kill()
            p.wait(timeout=10)


def exchange(p, request, reply):
    p.stdin.write(request)
    assert read_exact(p, len(reply)) == reply


def image(path, client="desktop", slot=1, workspace=A):
    return path / f"{workspace}.{client}.{slot}.ktb"


def verify(path, revision, count):
    data = path.read_bytes()
    table = decode(data)
    assert table.columns == COLUMNS and encode(table) == data
    assert len(table.rows) == count + 1
    assert table.rows[0] == (1, A, "desktop", 1, revision, 0, 0, 0, 0, 0, 0, "")
    assert all(row[:5] == table.rows[0][:5] for row in table.rows)
    return table


def histories():
    path = ROOT / "sessions"
    with window(path) as first:
        exchange(first, *frozen("a1"))
        assert stat.S_IMODE(path.stat().st_mode) == 0o700
        failure(run(path, b"", A, "desktop", 1), b"session in use")
        second, expected = frozen("a2")
        success(run(path, second), expected)
        terminal, expected = frozen("terminal")
        success(run(path, terminal, A, "terminal"), expected)
        other, expected = frozen("b1")
        success(run(path, other, B), expected)
        verify(image(path), 5, 5)
        for p in path.iterdir():
            assert stat.S_IMODE(p.stat().st_mode) == 0o600 and p.stat().st_nlink == 1
        assert len(list(path.glob("*.ktb"))) == 4
        # No final flush or normal quit. The acknowledged save must stand.
        first.kill()
        assert first.wait(timeout=5) == -signal.SIGKILL
    untouched = {p: p.read_bytes() for p in path.glob("*.ktb") if p != image(path)}
    for name in ("restart", "reset", "empty"):
        request, expected = frozen(name)
        success(run(path, request), expected)
    verify(image(path), 8, 0)
    assert all(p.read_bytes() == data for p, data in untouched.items())
    assert b"pending child" not in image(path).read_bytes()
    events, delays = frozen("timer")
    p = subprocess.run([EXE, "timer"], input=events, capture_output=True, timeout=10)
    success(p, delays)
    print("ok   seven Rust session histories, four private scopes and 37 save deadlines")


def slots():
    path = ROOT / "slots"
    path.mkdir(mode=0o700)
    for client, error in zip(("desktop", "terminal"), (REF / "full.out").read_bytes().splitlines(),
                             strict=True):
        with ExitStack() as stack:
            for slot in range(1, 17):
                lock = image(path, client, slot).with_suffix(".lock")
                lock.touch(mode=0o600)
                fd = stack.enter_context(lock.open("rb"))
                fcntl.flock(fd, fcntl.LOCK_EX)
            failure(run(path, b"", A, client), error)
            fcntl.flock(fd, fcntl.LOCK_UN)
            success(run(path, b"", A, client), b"ready 16 0 0\n")
        success(run(path, b"", A, client), b"ready 1 0 0\n")
    print("ok   both Rust slot exhaustion errors and lowest-free-slot reuse")


def opening():
    panes = (b"4\n1 4 0 1 0 0 0\n1 3 0 2 3 3 3\nnew"
             b"1 2 0 3 0 0 0\n1 1 7 4 0 0 0\n")
    body = (b"1 1 7 1 3 0 3\n" + "猫".encode() +
            b"1 2 0 2 0 3 3\nabc1 3 0 3 0 3 3\nold1 4 9 4 0 3 3\nxyz")
    rows = b"rows 1 2\n1 2 0 3 0 3 3\nabc1 1 7 4 3 0 3\n" + "猫".encode()
    reserved = b"reserved 1\n"
    for client in ("desktop", "terminal"):
        path = ROOT / ("open-" + client)
        scope = (A, client, 1)
        command = args(path, *scope) + ["panes"]

        def start(data):
            return subprocess.run(command, input=data, capture_output=True, timeout=5)

        success(start(b"open " + panes), reserved + b"rows 0 0\n")
        success(run(path, b"replace 0 4\n" + body, *scope), b"ready 1 0 0\nok 1 4\n")
        saved = image(path, client)
        original = saved.read_bytes()
        success(run(path, b"match 1 " + panes, *scope), b"ready 1 1 4\n" + rows)
        success(start(b"open " + panes + b"match 1 " + panes), reserved + rows * 2)
        if client == "terminal":
            success(start(b"open 0\nlist\n"), reserved + b"rows 1 0\nrows 1 4\n" + body)
        else:
            failure(start(b"open 0\n"), b"invalid pane batch", reserved)
        for wrong, error in ((b"", b"missing opening panes"),
                             (b"clear 1 1 2 0 2\n", b"open panes first"),
                             (b"open 5\n", b"invalid pane batch"),
                             (b"open 1\n", b"missing pane"),
                             (b"open 1\n1 4 0 2 0 0 0\n", b"invalid pane identity"),
                             (b"open 2\n1 4 0 1 0 0 0\n1 4 0 2 0 0 0\n", b"duplicate thread")):
            failure(start(wrong), error, reserved)
        failure(start(b"open " + panes + b"open 0\n"), b"unknown command", reserved + rows)
        assert saved.read_bytes() == original
        with window(path, *scope, opening=True) as p:
            assert read_exact(p, len(reserved)) == reserved
            failure(run(path, b"", *scope), b"session in use")
            failure(start(b"open " + panes), b"session in use")
            # Simulate replacement outside the cooperating slot lock.
            saved.write_bytes(original[:-1])
            p.stdin.write(b"open " + panes)
            p.stdin.close()
            assert p.wait(timeout=5) == 2 and b"checksum" in p.stderr.read() and not p.stdout.read()
        saved.write_bytes(original)
        success(start(b"open " + panes + b"clear 1 1 4 9 4\n"), reserved + rows + b"ok 2 3\n")
        current = saved.read_bytes()
        with window(path, *scope, opening=True) as p:
            assert read_exact(p, len(reserved)) == reserved
            saved.write_bytes(original)
            exchange(p, b"open " + panes, rows)
            saved.write_bytes(current)
            exchange(p, b"clear 1 1 1 7 1\n", b"conflict 2 3\n")
            assert saved.read_bytes() == current
    print("ok   both pane clients, opening locks, exact match, invalid batches and changed checkpoints")


def terminal_sources():
    path = ROOT / "source-lookup"
    scope = (A, "terminal", 1)
    reserved = b"reserved 1\n"
    full = b"1 10 0 4 131072 131069 131072\n" + b"x" * 131069 + "猫".encode()
    large = b"1 11 0 1 0 0 131073\n" + b"x" * 131073
    other = b"1 12 7 3 0 0 1\nx1 13 0 1 0 0 0\n2 14 0 1 0 0 1\ny"
    occupied = b"1 23 0 4 0 4 4\nmine1 24 0 3 0 0 0\n"
    body = full + large + other + occupied
    success(run(path, b"replace 0 7\n" + body, *scope), b"ready 1 0 0\nok 1 7\n")
    original = image(path, "terminal").read_bytes()
    panes = b"1 20 0 1 0 0 0\n1 21 0 2 0 0 0\n1 22 0 3 0 0 0\n1 23 0 4 0 0 0\n"
    first = b"open-sources 4 10 11 10 10\n" + panes
    with window(path, *scope, opening=True) as p:
        exchange(p, first, reserved + b"offers 1 5\nrows 1 1\n1 23 0 4 0 4 4\nmine")
        for n in (10, 11, 12, 13, 14, 99):
            key = f"1 1 {n} 20\n".encode()
            exchange(p, b"eligible " + key, b"offers 1 1\n" if n == 10 else b"offers 1 0\n")
            exchange(p, b"take-source " + key, b"rows 1 1\n" + full if n == 10 else b"rows 1 0\n")
        for dest in (23, 24):
            key = f"1 1 10 {dest}\n".encode()
            exchange(p, b"eligible " + key, b"offers 1 0\n")
            exchange(p, b"take-source " + key, b"rows 1 0\n")
        for n in (10, 11, 13, 20, 23, 24):
            exchange(p, f"occupied 1 1 {n}\n".encode(), b"occupied 1 0\n" if n == 20 else b"occupied 1 1\n")
        for wrong in (b"occupied 2 1 10\n", b"take-source 0 1 10 20\n", b"eligible 2 1 10 20\n"):
            exchange(p, wrong, b"conflict 1 7\n")
    for request, error in (
        (b"open-sources 0\n", b"invalid pane batch"),
        (b"open-sources 2 10\n", b"missing number"),
        (b"open-sources 1 10 11\n", b"unexpected arguments"),
        (b"open-sources 1 10\n1 10 0 1 0 0 0\n", b"invalid terminal handoff"),
        (b"open-sources 1 -1\n1 20 0 1 0 0 0\n", b"invalid terminal handoff"),
        (b"open-sources 1 10\n1 20 8 1 0 0 0\n", b"empty top-level pane"),
        (b"open-sources 1 10\n1 20 0 1 0 0 1\nx", b"empty top-level pane"),
    ):
        p = subprocess.run(args(path, *scope) + ["panes"], input=request, capture_output=True, timeout=5)
        failure(p, error, reserved)
    for cmd in (b"eligible 0 1 10 20\n", b"take-source 0 1 10 20\n", b"occupied 0 1 20\n"):
        failure(run(path, cmd), b"unknown command", b"ready 1 0 0\n")
    failure(subprocess.run(args(path) + ["panes"], input=first, capture_output=True, timeout=5),
            b"open panes first", reserved)
    assert image(path, "terminal").read_bytes() == original
    print("ok   terminal handoff masks, source sizes, parked destinations, conflicts and client isolation")


def terminal_clears():
    path = ROOT / "terminal-clears"
    scope = (A, "terminal", 1)
    body = b"1 10 0 1 0 3 3\nold1 11 0 2 0 3 3\nnew2 10 0 3 0 3 3\ntwo"
    ready = b"ready 1 1 3\n"
    success(run(path, b"replace 0 3\n" + body, *scope), b"ready 1 0 0\nok 1 3\n")
    table = image(path, "terminal")
    mark = table.with_suffix(".cleared.1.10.20")
    original = table.read_bytes()
    row = b"1 20 0 1 0 0 0\n"
    clear = b"checkpoint-clears 1 1 10\n" + row
    success(run(path, clear.replace(b" 1 1 10", b" 0 1 10"), *scope), ready + b"conflict 1 3\n")
    failure(run(path, clear), b"unknown command", b"ready 1 0 0\n")
    for frame, error in (
        (b"1 1 0\n" + row, b"missing handoff clear"),
        (b"1 1 -1\n" + row, b"invalid handoff clear"),
        (b"1 1 20\n" + row, b"invalid handoff clear"),
        (b"1 1 10\n1 20 7 1 0 0 0\n", b"invalid handoff clear"),
        (b"1 1 10\n1 20 0 1 0 0 1\nx", b"invalid handoff clear"),
        (b"1 2 10 21\n" + row + b"1 21 0 2 0 0 0\n", b"invalid handoff clear"),
        (b"1 2 10\n", b"missing number"),
    ):
        failure(run(path, b"checkpoint-clears " + frame, *scope), error, ready)
    assert not list(path.glob("*.cleared.*")) and table.read_bytes() == original
    # An unexpected file blocks the offer. No object can be followed
    # or overwritten, including when only a later pane is affected.
    later = table.with_suffix(".cleared.1.11.21")
    later.symlink_to(table)
    failure(run(path, b"checkpoint-clears 1 2 10 11\n" + row + b"1 21 0 2 0 0 0\n", *scope),
            b"regular session file", ready)
    assert not mark.exists() and later.is_symlink()
    success(run(path, b"eligible 1 1 11 21\n", *scope), ready + b"offers 1 0\n")
    later.unlink()
    mark.touch(mode=0o600)
    mark.write_bytes(b"preserve")
    failure(run(path, clear, *scope), b"invalid handoff clear", ready)
    assert mark.read_bytes() == b"preserve" and table.read_bytes() == original
    mark.unlink()
    success(run(path, clear, *scope), ready + b"ok 2 3\n")
    assert mark.read_bytes() == b"" and stat.S_IMODE(mark.stat().st_mode) == 0o600
    checks = (b"eligible 2 1 10 20\ntake-source 2 1 10 20\neligible 2 1 11 20\n"
              b"eligible 2 1 10 21\neligible 2 2 10 20\noccupied 2 1 20\n")
    expect = b"offers 2 0\nrows 2 0\noffers 2 1\noffers 2 1\noffers 2 1\noccupied 2 0\n"
    success(run(path, checks, *scope), b"ready 1 2 3\n" + expect)
    for workspace, slot in ((A, 2), (B, 1)):
        success(run(path, b"replace 0 3\n" + body + b"eligible 1 1 10 20\n", workspace, "terminal", slot),
                f"ready {slot} 0 0\nok 1 3\noffers 1 1\n".encode())
    # A marker must neither displace editors nor require a free slot.
    more = b"".join(f"1 {n} 0 1 1 0 1\nz".encode() for n in range(100, 165))
    success(run(path, b"replace 2 68\n" + body + more, *scope), b"ready 1 2 3\nok 3 68\n")
    many = b"checkpoint-clears 3 1 11\n" + row + b"list\n"
    success(run(path, many, *scope), b"ready 1 3 68\nok 4 68\nrows 4 68\n" + body + more)
    assert len(list(path.glob("*.cleared.*"))) == 2
    print("ok   scoped clear markers, stale and invalid requests, protected files and 68 parked drafts")


def edits():
    path = ROOT / "edits"
    text = "a👨‍👩‍👧‍👦\r\né\tשלום".encode()
    n = len(text)
    row = f"1 3 0 1 {n} 1 {n}\n".encode() + text
    read = b"get 1 3 0 4\n"
    wanted = b"rows 1 1\n" + row
    with window(path) as p:
        exchange(p, b"put 0 " + row + read, b"ready 1 0 0\nok 1 1\n" + wanted)
        before = image(path).read_bytes()
        for request in (b"put 0 " + row, b"clear 0 1 3 0 2\n", b"replace 0 1\n" + row):
            exchange(p, request + read, b"conflict 1 1\n" + wanted)
            assert image(path).read_bytes() == before
        exchange(p, b"clear 1 1 3 0 4\n" + read, b"ok 2 0\nrows 2 0\n")
    success(run(path, b"put 1 " + row + b"list\n"), b"ready 1 2 0\nconflict 2 0\nrows 2 0\n")
    verify(image(path), 2, 0)
    success(run(path, b"put 2 1 0 0 2 0 0 0\nlist\n"),
            b"ready 1 2 0\nok 3 1\nrows 3 1\n1 0 0 2 0 0 0\n")
    print("ok   reversed selections, stale edits, empty text and clear across restart")


def seed(path):
    success(run(path, b"put 0 1 9 0 1 0 3 3\nold"), b"ready 1 0 0\nok 1 1\n")
    return image(path).read_bytes()


def invalid():
    path = ROOT / "invalid"
    before = seed(path)
    one = b"1 9 0 1 0 3 3\nold"
    errors = [
        (b"put 1 1 3 0 1 1 0 2\n\xc3\xa9", b"selection"),
        (b"put 1 1 3 0 1 0 2 1\nx", b"selection"),
        (b"put 1 1 3 0 1 -1 0 1\nx", b"selection"),
        (b"put 1 1 3 0 1 0 0 2\n\xc0\x80", b"invalid text"),
        (b"put 1 1 3 0 1 0 0 1\n\0", b"invalid text"),
        (b"put 1 1 3 0 1 0 0 3\nx", b"incomplete text"),
        (b"put 1 1 3 0 1 0 0 16777217\n", b"16 MiB"),
        (b"replace 1 2\n" + one, b"missing editor"),
        (b"replace 1 2\n" + one + one.replace(b"0 1 ", b"0 2 "), b"duplicate editor"),
        (b"replace 1 69\n", b"editor count"),
        (b"clear 1 1 9 0 5\n", b"editor key"),
        (b"clear 1 0 9 0 1\n", b"editor key"),
        (b"clear 1 1 -1 0 1\n", b"editor key"),
        (b"clear -1 1 9 0 1\n", b"revision"),
        (b"clear 1 1 9 0 1 extra\n", b"unexpected arguments"),
        (b"clear 1 1 9 0 1", b"incomplete header"),
        (b"clear 9223372036854775808 1 9 0 1\n", b"invalid number"),
        (b"x" * 384, b"header too long"),
    ]
    for command, message in errors:
        failure(run(path, command), message, b"ready 1 1 1\n")
        assert image(path).read_bytes() == before
    for scope in ((A.upper(),), ("../bad",), (A, "other"), (A, "desktop", 17)):
        failure(run(path, b"", *scope), b"invalid")
    assert image(path).read_bytes() == before
    print(f"ok   {len(errors)} rejected commands and four invalid session identities")


def privacy():
    path = ROOT / "private"
    prior = seed(path)
    file = image(path)
    lock = file.with_suffix(".lock")
    pending = file.with_suffix(".pending")
    command = b"clear 1 1 9 0 1\n"
    for item, mode in ((path, 0o700), (file, 0o600), (lock, 0o600)):
        item.chmod(mode | 0o040)
        failure(run(path, command), b"private directory" if item == path else b"unsafe")
        item.chmod(mode)
        assert file.read_bytes() == prior
    link = ROOT / "linked"
    link.symlink_to(path)
    failure(run(link, command), b"private directory")
    for item in (file, lock):
        backup = item.with_suffix(".saved")
        item.rename(backup)
        item.symlink_to(backup)
        failure(run(path, command), b"regular session")
        item.unlink()
        os.link(backup, item)
        failure(run(path, command), b"unsafe")
        item.unlink()
        item.mkdir()
        failure(run(path, command), b"regular session")
        item.rmdir()
        backup.rename(item)
    pending.symlink_to(file)
    failure(run(path, command), b"regular session", b"ready 1 1 1\n")
    assert file.read_bytes() == prior and pending.is_symlink()
    pending.unlink()
    print("ok   private permissions, directory, symlink, hard link and staging refusals")


def corruption():
    path = ROOT / "damaged"
    prior = seed(path)
    file = image(path)
    table = verify(file, 1, 1)
    header, row = table.rows
    mutations = [
        prior[:-1], prior[:-1] + bytes([prior[-1] ^ 1]),
        encode(Table(COLUMNS[::-1], table.rows)),
        encode(Table(COLUMNS, (header, row, row))),
        encode(Table(COLUMNS, (header[:-1] + (b"",), row[:-1] + (b"bytes",)))),
    ]
    for i, value in ((0, 2), (1, B), (2, "terminal"), (3, 2), (4, 7),
                     (5, None), (8, 0), (9, -1), (10, 4)):
        mutations.append(encode(Table(COLUMNS, (header, row[:i] + (value,) + row[i + 1:]))))
    for data in mutations:
        file.write_bytes(data)
        p = run(path, b"replace 1 0\n")
        assert p.returncode == 2 and not p.stdout and p.stderr and file.read_bytes() == data
    ceiling = tuple(r[:4] + (2**63 - 1,) + r[5:] for r in table.rows)
    data = encode(Table(COLUMNS, ceiling))
    file.write_bytes(data)
    failure(run(path, b"replace 9223372036854775807 0\n"), b"exhausted",
            b"ready 1 9223372036854775807 1\n")
    assert file.read_bytes() == data
    file.write_bytes(prior)
    for scope in ((B, "desktop", 1), (A, "terminal", 1), (A, "desktop", 2)):
        other = image(path, scope[1], scope[2], scope[0])
        other.write_bytes(prior)
        other.chmod(0o600)
        failure(run(path, b"list\n", *scope), b"wrong version or session")
    print(f"ok   {len(mutations)} damaged snapshots, revision exhaustion and three swapped scopes")


def limits():
    path = ROOT / "limits"
    rows = [f"1 {i} 0 1 0 1 1\nx".encode() for i in range(1, 69)]
    success(run(path, b"replace 0 68\n" + b"".join(rows)), b"ready 1 0 0\nok 1 68\n")
    before = image(path).read_bytes()
    failure(run(path, b"put 1 1 69 0 2 0 0 1\ny"), b"too many editors", b"ready 1 1 68\n")
    assert image(path).read_bytes() == before
    success(run(path, b"put 1 1 1 0 2 0 1 1\ny"), b"ready 1 1 68\nok 2 68\n")
    verify(image(path), 2, 68)
    # Calibrate the exact binary size with the same wide varints.
    def proposal(rev, size):
        return f"replace {rev} 1\n1 1 0 1 0 1 {size}\n".encode() + b"x" * size

    size = LIMIT - 512
    success(run(path, proposal(2, size)), b"ready 1 2 68\nok 3 1\n")
    size += LIMIT - image(path).stat().st_size
    success(run(path, proposal(3, size)), b"ready 1 3 1\nok 4 1\n")
    assert image(path).stat().st_size == LIMIT
    before = image(path).read_bytes()
    failure(run(path, proposal(4, size + 1)), b"16 MiB", b"ready 1 4 1\n")
    assert image(path).read_bytes() == before
    success(run(path, b"get 1 1 0 4\n"), b"ready 1 4 1\nrows 4 1\n" +
            f"1 1 0 1 0 1 {size}\n".encode() + b"x" * size)
    with image(path).open("ab") as f:
        f.write(b"!")
    failure(run(path, b"list\n"), b"16 MiB")
    print("ok   68 editors, exact 16 MiB native image and first excess byte")


def write_failure():
    path = ROOT / "failure"
    before = seed(path)

    def limit_child():
        signal.signal(signal.SIGXFSZ, signal.SIG_IGN)
        resource.setrlimit(resource.RLIMIT_FSIZE, (45, 45))

    request = b"put 1 1 9 0 1 3 0 3\nnew"
    failed = run(path, request, preexec_fn=limit_child)
    failure(failed, b"recovery: cannot write save", b"ready 1 1 1\n")
    assert image(path).read_bytes() == before
    pending = image(path).with_suffix(".pending")
    assert pending.stat().st_size == 45 and stat.S_IMODE(pending.stat().st_mode) == 0o600
    success(run(path, b"list\n"), b"ready 1 1 1\nrows 1 1\n1 9 0 1 0 3 3\nold")
    success(run(path, request), b"ready 1 1 1\nok 2 1\n")
    assert not pending.exists()
    success(run(path, b"list\n"), b"ready 1 2 1\nrows 2 1\n1 9 0 1 3 0 3\nnew")
    print("ok   interrupted write preserves previous save, retry replaces staging file")


def interruption():
    # Pause a disposable build inside the real publication procedure.
    source = (REF.parent / "session.kn").read_text()
    start = source.index("  proc publish(")
    stop = source.index("  proc at(", start)
    part = source[start:stop].splitlines(keepends=True)
    events = ("try write(fd,", "try sync(fd)", "try close(fd)", "try rename(", "try sync(directory_fd)")
    pauses = [i for i, line in enumerate(part) if line.strip().startswith(events)]
    for i, event in zip(pauses, events, strict=True):
        assert part[i].strip().startswith(event)
        part[i] += '''    write(1,response,0,put(response,0,"."));
    if read(0,response,0,1)!=1 { fail("test acknowledgement missing"); }
'''
    staged = ROOT / "pause.kn"
    staged.write_text(source[:start] + "".join(part) + source[stop:])
    tool = ROOT / "pause"
    subprocess.run([os.environ["KERN"], "build", staged, "--io", "--files",
                    "--include", os.environ["KERN_TREE"], "-o", tool], check=True, timeout=60)
    for index in range(len(pauses)):
        path = ROOT / f"stop-{index}"
        old = seed(path)
        with window(path, tool=tool) as p:
            exchange(p, b"replace 1 2\n1 9 0 1 0 3 3\nnew1 11 0 2 1 0 1\ny",
                     b"ready 1 1 1\n.")
            for _ in range(index):
                exchange(p, b"+", b".")
            failure(run(path, b"", A, "desktop", 1), b"session in use")
            p.kill()
            assert p.wait(timeout=5) == -signal.SIGKILL
        if index < 3:
            assert image(path).read_bytes() == old
            success(run(path, b"list\n"), b"ready 1 1 1\nrows 1 1\n1 9 0 1 0 3 3\nold")
        else:
            success(run(path, b"list\n"),
                    b"ready 1 2 2\nrows 2 2\n1 9 0 1 0 3 3\nnew1 11 0 2 1 0 1\ny")
    print("ok   five process interruptions around file sync, rename and directory sync")
    scope = (A, "terminal", 1)
    both = b"1 10 0 1 0 3 3\nold1 20 0 2 1 0 1\nx"
    for index in range(len(pauses)):
        path = ROOT / f"stop-clear-{index}"
        success(run(path, b"replace 0 2\n" + both, *scope), b"ready 1 0 0\nok 1 2\n")
        with window(path, *scope, tool=tool) as p:
            exchange(p, b"checkpoint-clears 1 1 10\n1 20 0 1 0 0 0\n", b"ready 1 1 2\n.")
            for _ in range(index):
                exchange(p, b"+", b".")
            p.kill()
            assert p.wait(timeout=5) == -signal.SIGKILL
        assert image(path, "terminal").with_suffix(".cleared.1.10.20").read_bytes() == b""
        if index < 3:
            success(run(path, b"list\n", *scope), b"ready 1 1 2\nrows 1 2\n" + both)
        else:
            success(run(path, b"list\neligible 2 1 10 20\n", *scope),
                    b"ready 1 2 1\nrows 2 1\n1 10 0 1 0 3 3\noldoffers 2 0\n")
    print("ok   five interrupted terminal clears, complete old or new rows and no renewed offer")


if __name__ == "__main__":
    histories()
    opening()
    terminal_sources()
    terminal_clears()
    slots()
    edits()
    invalid()
    privacy()
    corruption()
    limits()
    write_failure()
    interruption()
