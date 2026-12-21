"""Compare the compiled terminal against Rust rows and on-disk session bytes."""
from contextlib import contextmanager
from pathlib import Path
import re
import select
import signal
from statistics import median
import tempfile
from time import perf_counter_ns
from struct import pack, unpack
import subprocess
import sys
import test_host

from compare import MAGIC, Put, record, B, DOWN, LEFT, ORACLE, PINK, QUIT, RIGHT, TAB, UP, frame, synthetic
from forms.storage import decode
from pty_test import window
from test_host import terminal

BEGIN, END = b"\x1b[200~", b"\x1b[201~"
ALL, CLEAR, CLOSE, OPEN, RELOAD = b"\x01", b"\x15", b"\x17", b"\x0f", b"\x12"
DELETE, BACK = b"\x1b[3~", b"\x7f"
SHIFT_LEFT, SHIFT_RIGHT = b"\x1b[1;2D", b"\x1b[1;2C"
START, FINISH = b"\x1b[1;5H", b"\x1b[1;5F"
HIGHLIGHT = re.compile(rb"\x1b\[7m([^\x1b]*)\x1b\[27m")


def identity(store):
    return (store / "sync-id").read_bytes().hex()


def image(private, store, slot=1):
    return private / f"{identity(store)}.terminal.{slot}.ktb"


def saved(private, store, slot=1):
    rows = decode(image(private, store, slot).read_bytes()).rows
    assert rows[0][:4] == (1, identity(store), "terminal", slot)
    assert len({row[:5] for row in rows}) == 1
    return {row[6]: row[5:] for row in rows[1:]}


@contextmanager
def editor(private, store, *threads):
    with terminal.launch(private, "0", [store, *map(str, threads)]) as task:
        def send(data=b"", w=120, h=22, selected=()):
            assert data is None or len(data) <= 4096
            packet = pack("<III", w, h, 4097 if data is None else len(data)) + (data or b"")
            task.stdin.write(packet)
            task.stdin.flush()
            n, pending = unpack("<II", task.stdout.read(8))
            assert 0 < n <= 4194304 and pending <= 2
            body = task.stdout.read(n)
            assert len(body) == n
            if selected is not None:
                assert HIGHLIGHT.findall(body) == [part.encode() for part in selected], body[-350:]
            return frame(HIGHLIGHT.sub(rb"\1", body))
        yield send
        task.stdin.close()
        assert task.wait(timeout=5) == 0


def owned_slot(root):
    store = synthetic(root, "owned-store")
    private = root / "owned-private"
    tools = terminal.TASK.parent
    command = [tools / "terminal", store, "--edit", "--local", "16", tools / "session",
               "--rewind", tools / "rewind", private, "2"]
    env = {"PATH": ""}
    text = "native 猫".encode()
    packet = pack("<III", 120, 22, len(text)) + text
    with subprocess.Popen(command, stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                          stderr=subprocess.PIPE, env=env) as task:
        try:
            task.stdin.write(packet)
            task.stdin.flush()
            assert select.select([task.stdout], [], [], 5)[0]
            greeting = task.stdout.read(33)
            assert greeting == identity(store).encode() + b"\n"
            size, flags = unpack("<II", task.stdout.read(8))
            assert not flags and 0 < size <= 4194304
            body = task.stdout.read(size)
            assert text in body and b"Slot 16" in body
            children = Path(f"/proc/{task.pid}/task").glob("*/children")
            worker, = [int(pid) for path in children for pid in path.read_text().split()]
            occupied = subprocess.run(command, input=b"", env=env, capture_output=True, timeout=6)
            assert occupied.returncode == 2 and occupied.stdout == greeting
            assert b"private session" in occupied.stderr
            task.stdin.close()
            assert task.wait(timeout=5) == 0 and not task.stderr.read()
            assert not Path(f"/proc/{worker}").exists()
        finally:
            if task.poll() is None:
                task.kill()
    assert saved(private, store, 16)[2][-1] == text.decode()
    reopened = subprocess.run(command, input=pack("<III", 120, 22, 0), env=env,
                              capture_output=True, check=True, timeout=6)
    assert reopened.stdout == greeting + pack("<II", size, flags) + body
    fake = root / "incorrect-slot"
    fake.write_text("#!/bin/sh\necho $$ > \"$1/test-pid\"\necho 'reserved 15'\nexec /bin/sleep 20\n")
    fake.chmod(0o700)
    refused = subprocess.run([*command[:5], fake, *command[6:]], input=b"", env=env,
                             capture_output=True, timeout=6)
    assert refused.returncode == 2 and b"private session" in refused.stderr
    pid = int((private / "test-pid").read_text())
    assert not Path(f"/proc/{pid}").exists()
    print("native editor: empty PATH, slot 16, contention, identical reopen and wrong-slot cleanup")


def snapshots(root):
    store = synthetic(root, "rows")
    ops = {"start": b"", "resize": b"", "type": "墨😀é".encode(), "back": BACK, "tab": TAB,
           "paste": BEGIN + " 😀\twide\nline 2\nthree\nfour\nfive 321 café  ".encode() + END,
           "zoom": b"\x1a", "lf": b"\r", "split": B+LEFT, "clear": CLEAR}
    cases = (ORACLE / "editor.out").read_text().split("@ ")[1:]
    with editor(root / "row-saves", store) as send:
        backspaces = 0
        for case in cases:
            header, *lines = case.splitlines()
            op, w, h = header.split()
            # Rust pops first the accent and then its base. One terminal
            # grapheme edit must reach exactly the second Rust snapshot.
            if op == "back":
                backspaces += 1
                if backspaces == 1:
                    assert lines == ["0 20 |> |", "60 20 |> 墨😀e▏|"]
                    continue
            rows = send(ops[op], int(w), int(h))
            expected = {}
            for line in lines:
                x, y, body = line.split(" ", 2)
                expected[int(x), int(y)] = body[1:-1]
            actual = {key: text for key, (_, text) in rows.items() if text.startswith(("> ", "│ ", "… "))}
            assert actual == expected, (header, actual, expected)
            for key, text in expected.items():
                assert (rows[key][0] == PINK) == any(
                    x == key[0] and "▏" in s and y >= key[1] and
                    all((x, i) in expected for i in range(key[1], y+1))
                    for (x, y), s in expected.items())
    assert backspaces == 2
    print(f"terminal editor: {len(cases)-1} screens from {len(cases)} Rust snapshots for typing, pasted lines, zoom, resize and focus")


def selections(root):
    store = synthetic(root, "edits")
    private = root / "selections"
    text = "a猫é😀"
    with editor(private, store, 21) as send:
        for b in text.encode():
            send(bytes([b]))
        assert send(LEFT)[0, 20][1] == "> a猫é▏😀"
        assert send(SHIFT_LEFT*2, selected=["猫é"])[0, 20][1] == "> a▏猫é😀"
        assert saved(private, store)[21] == (2, 21, 2, 1, 7, 1, text)
    with editor(private, store, 2, 21) as send:
        send(selected=["猫é"])
        assert send("界".encode())[60, 20][1] == "> a界▏😀"
        assert send(DELETE + LEFT + BACK)[60, 20][1] == "> ▏界"
        assert send(SHIFT_RIGHT, selected=["界"])[60, 20][1] == "> 界▏"
        send(b"\x1b", selected=["界"])
        assert send(None)[60, 20][1] == "> 界▏"
        assert send(START + SHIFT_RIGHT + LEFT)[60, 20][1] == "> ▏界"
        assert send(SHIFT_RIGHT + RIGHT)[60, 20][1] == "> 界▏"
        send(b"\rABcd" + LEFT*2)
        assert send(UP)[60, 19][1] == "│ 界▏"
        assert send(DOWN)[60, 20][1] == "> AB▏cd"
        send(b"\x1b[1;2H", selected=["界", "AB"])
        assert send(DELETE + FINISH)[60, 20][1] == "> cd▏"
        send(ALL + BACK)
        assert not saved(private, store)
        send(b"one"+TAB+b"two"+TAB+RELOAD)
        assert saved(private, store) == {21: (2, 21, 2, 2, 3, 3, "one"), 2: (1, 2, 0, 1, 3, 3, "two")}
        send(b"\x03")
        assert set(saved(private, store)) == {2}
    print("terminal editor: split UTF-8, grapheme motion, directional selections, delete, clear and restart")


def paste(root):
    store = synthetic(root, "controls")
    private = root / "literal"
    raw = "λ\x1b]52;c;hi\x07\x11\x03\x15\x17\t\r\n\x1b[20X\x1b\x1b[2J\x9b\u202e😃"
    with editor(private, store, 2, 11) as send:
        send(b"kept")
        old = image(private, store).read_bytes()
        send(BEGIN[:1])
        send(None)
        send(BEGIN[1:4])
        send(None)
        send(BEGIN[4:])
        for b in raw.encode()+END[:-1]:
            send(bytes([b]))
        assert image(private, store).read_bytes() == old
        rows = send(END[-1:])
        assert rows[60, 19][1] == "│ keptλ]52;c;hi"
        assert rows[60, 20][1] == "> [20X[2J😃▏"
        assert saved(private, store)[11][-1] == "kept"+raw
        for invalid in (b"\0", b"\xc0\x80", b"\xed\xa0\x80", b"\xf0\x90"):
            assert "Paste ignored" in send(BEGIN+invalid+END)[0, 21][1]
        selection = ["keptλ]52;c;hi", "[20X[2J😃"]
        send(ALL+BEGIN, selected=selection)
        for _ in range(32):
            send(b"x"*4096, selected=selection)
        send(END)
        assert saved(private, store)[11][-1] == "x"*131072
        assert "limit" in send(b"x")[0, 21][1]
        send(CLEAR+b"safe"+BEGIN)
        for _ in range(32):
            send(b"y"*4096)
        assert "limit" in send(QUIT+END)[0, 21][1]
        send(b"\x1b[20")
        send(BEGIN+CLEAR+b"paste"+END)
        assert saved(private, store)[11][-1] == "safe\x15paste"
        send(ALL+b"safe")
        send(BEGIN+b"discarded"+QUIT)
    assert saved(private, store)[11][-1] == "safe"
    print("terminal editor: inert fragmented paste, controls, invalid text, 128 KiB limit and incomplete EOF")



def workspace_files(store):
    return {p.name: p.read_bytes() for p in store.iterdir() if p.name not in ("sync-id", "lock")}


def windows(root):
    store = synthetic(root, "pty-store")
    private = root / "local"
    before = workspace_files(store)
    with window(root, store, "2") as view:
        initial = view.screen()
        assert view.screen(b"text\r"+BEGIN+QUIT+END) == initial
        view.finish(0, QUIT)
    assert not private.exists() and not (store / "sync-id").exists()
    args = "--edit", private
    with window(root, *args, store, "2", "11", "21") as first:
        assert "Slot 1" in first.screen()[0, 21][1]
        first.screen(b"parent"+TAB+b"first"+TAB+b"other")
        with window(root, *args, "--slot", "1", store) as busy:
            busy.finish(2)
        with window(root, *args, store, "2") as second:
            rows = second.screen()
            assert "Slot 2" in rows[0, 21][1] and rows[0, 20][1] == "> ▏"
            second.screen(b"second")
            second.finish(128+signal.SIGTERM, sig=signal.SIGTERM)
        rows = first.screen(b"!"+CLOSE)
        assert rows[0, 20][1] == "> first▏" and rows[60, 20][1] == "> parent"
        assert first.screen(OPEN+b" /  11  \r")[0, 20][1] == "> other!▏"
        first.screen(TAB + " 猫".encode() + b"\rrest")
        rows = first.screen(resize=(16, 80))
        assert rows[0, 3][1] == "│ first 猫" and rows[0, 4][1] == "> rest▏"
        first.finish(0, b"!"+QUIT)
    assert {k: v[-1] for k, v in saved(private, store).items()} == {
        2: "first 猫\nrest!", 11: "other!", 21: "parent"}
    assert saved(private, store, 2)[2][-1] == "second"
    assert private.stat().st_mode & 0o777 == 0o700
    assert all(p.stat().st_mode & 0o777 == 0o600 for p in private.iterdir())
    with window(root, *args, "--slot", "2", store, "2") as w:
        assert w.screen()[0, 20][1] == "> second▏"
        w.finish(0, CLEAR+CLOSE)
    assert saved(private, store, 2) == {}
    with window(root, *args, store, "2") as w:
        assert w.screen()[0, 20][1] == "> rest!▏"
        w.screen(BEGIN+QUIT+CLEAR)
        w.finish(128+signal.SIGHUP, sig=signal.SIGHUP)
    other = synthetic(root, "elsewhere")
    with window(root, *args, other, "2") as w:
        assert w.screen()[0, 20][1] == "> ▏"
        w.finish(0, b"different"+QUIT)
    assert saved(private, other)[2][-1] == "different"
    assert saved(private, store)[2][-1] == "first 猫\nrest!"
    assert before == workspace_files(store)
    print("terminal PTY: viewer isolation, close and reopen, changed order, competing slots and workspace isolation")


def refusal(root):
    store = synthetic(root, "failure")
    private = root / "private"
    linked = root / "store-alias"
    linked.symlink_to(store)
    for folder in (store / "wrong", root / "unsafe", root / "alias",
                   root / "missing-parent" / "drafts", linked / "drafts"):
        if folder.name == "unsafe":
            folder.mkdir()
            folder.chmod(0o755)
        if folder.name == "alias":
            folder.symlink_to(root)
        with window(root, "--edit", folder, store) as w:
            assert w.child.wait(timeout=5) == 2
            assert w.child.stderr.read().startswith(b"Cannot edit.")
            assert not select.select([w.master], [], [], 0)[0]
        assert not (store / "sync-id").exists() and not (store / "lock").exists()
    assert not (store / "wrong").exists() and not (store / "drafts").exists()
    args = "--edit", private, store, "21"
    with window(root, *args) as w:
        w.screen()
        w.screen(b"saved")
        path = image(private, store)
        first = path.read_bytes()
        w.screen(b" later")
        path.write_bytes(first)
        rows = w.screen(b" visible"+QUIT, marker=b"Save unconfirmed")
        assert rows[0, 20][1] == "> saved later visible▏"
        assert w.screen(CLOSE+RELOAD+CLEAR+b"ignored", marker=b"Save unconfirmed") == rows
        w.finish(0, QUIT)
        assert path.read_bytes() == first
    with window(root, *args) as w:
        assert w.screen()[0, 20][1] == "> saved▏"
        path.write_bytes(b"broken")
        assert w.screen(b" local", marker=b"Save unconfirmed")[0, 20][1] == "> saved local▏"
        w.finish(0, QUIT)
    with window(root, *args) as w:
        w.finish(2)
    assert path.read_bytes() == b"broken"
    path.write_bytes(first)
    with window(root, *args) as w:
        w.screen()
        (store / "log.ktl").write_bytes(MAGIC + record([
            Put("threads", 1, (21, 2, None, "changed parent", "Claude", "idle", None))]))
        w.finish(2, RELOAD)
    with window(root, *args) as w:
        assert w.screen()[0, 20][1] == "> ▏"
        w.screen(b"separate")
        (store / "sync-id").write_bytes(bytes(16))
        w.finish(2, RELOAD)
    assert {r[7]: r[-1] for r in decode(path.read_bytes()).rows[1:]} == {2: "saved", 0: "separate"}
    print("terminal PTY: unsafe paths, stale save, interrupted worker, corruption, changed parent and sync id")


def session_io(worker):
    io = Path(f"/proc/{worker.pid}/io")
    counts = dict(line.split(": ") for line in io.read_text().splitlines())
    return int(counts["rchar"]), int(counts["wchar"])


def emulator_reads(session):
    # The kernel counts QEMU and its launcher in the same process. Measure
    # the same executable in timer mode, which never opens a snapshot.
    if not session.with_suffix(".arm").is_file():
        return 0
    request = b"0 0\n"
    with subprocess.Popen([session, "timer"], stdin=subprocess.PIPE, stdout=subprocess.PIPE) as worker:
        worker.stdin.write(request)
        worker.stdin.flush()
        assert worker.stdout.readline() == b"-1\n"
        worker.stdin.close()
        # Wait for the final write to be accounted before sampling /proc.
        assert worker.stdout.read(1) == b""
        reads, writes = session_io(worker)
        rc = worker.wait(timeout=5)
        assert rc == 0 and reads >= len(request) and writes == 3, (session, rc, reads, writes)
        return reads - len(request)


def first_frame(private, store, threads, batch, *, helpers=None):
    """Measure the private session and first frame with the requested pane order."""
    task_path = helpers / "terminal" if helpers else terminal.TASK
    overhead = emulator_reads(task_path.with_name("session"))
    started = perf_counter_ns()
    command = [task_path.with_name("session"), private, identity(store), "terminal", "1"]
    if batch:
        command.append("panes")
    with subprocess.Popen(command, stdin=subprocess.PIPE, stdout=subprocess.PIPE) as worker:
        pipes = worker.stdin.fileno(), worker.stdout.fileno()
        args = [task_path, store, "--edit", *map(str, pipes), identity(store)]
        if helpers:
            args.extend(["--rewind", helpers / "rewind", private])
        args.extend(map(str, threads))
        with subprocess.Popen(args, stdin=subprocess.PIPE, stdout=subprocess.PIPE, pass_fds=pipes,
                              restore_signals=False) as task:
            try:
                task.stdin.write(pack("<III", 168, 46, 0))
                task.stdin.flush()
                size, pending = unpack("<II", task.stdout.read(8))
                assert 0 < size <= 4194304 and not pending
                body = task.stdout.read(size)
                elapsed = (perf_counter_ns() - started) / 1e6
                assert len(body) == size
                reads, writes = session_io(worker)
                task.stdin.close()
                assert task.wait(timeout=5) == 0
                return body, elapsed, reads - overhead, writes
            finally:
                if task.poll() is None:
                    task.kill()
                worker.stdin.close()


def opening_store(root, parked):
    store = synthetic(root, f"open-{parked}")
    private = root / f"opening-{parked}"
    with editor(private, store, 11, 20, 15, 2) as send:
        send("first 漢".encode())
        send(SHIFT_LEFT, selected=["漢"])
        send(TAB + b"second", selected=None)
        send(TAB + b"third", selected=None)
        send(TAB + b"fourth", selected=None)
    if parked:
        command = [terminal.TASK.with_name("session"), private, identity(store), "terminal", "1"]
        data = image(private, store).read_bytes()
        rev = decode(data).rows[0][4]
        record = f"put {rev} 1 1001 0 1 0 0 {parked}\n".encode() + b"x" * parked
        result = subprocess.run(command, input=record, capture_output=True, check=True, timeout=5)
        assert result.stdout.endswith(f"ok {rev + 1} 5\n".encode())
    return store, private


def opening_frames(root, measure=False):
    for parked in ((0, 262144, 1048576) if measure else (262144,)):
        store, private = opening_store(root, parked)
        original = image(private, store).read_bytes()
        for panes in ((2,), (2, 11), (2, 11, 15, 20)):
            samples = {True: [], False: []}
            for pair in range(23 if measure else 1):
                bodies = []
                for batch in ((False, True) if pair % 2 else (True, False)):
                    body, elapsed, count, _ = first_frame(private, store, panes, batch)
                    bodies.append(body)
                    if pair >= 3 or not measure:
                        samples[batch].append((elapsed, count))
                assert bodies[0] == bodies[1] and b"first " in bodies[0]
                assert HIGHLIGHT.findall(bodies[0]) == ["漢".encode()]
                if len(panes) == 4:
                    assert all(label in bodies[0] for label in (b"second", b"third", b"fourth"))
            separate, batch = [tuple(round(median(v), 3) for v in zip(*samples[mode])) for mode in (False, True)]
            assert separate[1] - batch[1] >= len(original) * len(panes) - 64
            if measure:
                print(len(original), "bytes", len(panes), "panes, median (ms, bytes read)", separate, batch)
        assert image(private, store).read_bytes() == original
    print("terminal opening: same first frames and directed selection in 1, 2 and 4 panes with one snapshot read")


def wrong_opening(root):
    store = synthetic(root, "wrong-opening")
    with editor(root / "first-private", store) as send:
        send()
    ready = b"reserved 1\n"
    first = b"1 2 0 1 1 0 1\nx"
    second = b"1 11 0 2 1 0 1\ny"
    invalid = [b"reserved 0\n", b"reserved 17\n", ready, ready + b"rows 0 1\n" + first,
               ready + b"rows 1 3\n", ready + b"rows 1 2\n" + first * 2,
               ready + b"rows 1 2\n" + second + first]
    for row in (b"2 2 0 1 0 0 1\nx", b"1 11 0 1 0 0 1\nx", b"1 2 7 1 0 0 1\nx",
                b"1 2 0 3 0 0 1\nx", b"1 2 0 1 0 0 0\n", b"1 2 0 1 0 0 2\nx",
                b"1 2 0 1 0 2 1\nx", b"1 2 0 1 0 0 1\n\0", b"1 2 0 1 0 0 131073\n"):
        invalid.append(ready + b"rows 1 1\n" + row)
    for data in invalid:
        with tempfile.TemporaryFile() as tx, tempfile.TemporaryFile() as rx:
            rx.write(data)
            rx.seek(0)
            fds = tx.fileno(), rx.fileno()
            args = [terminal.TASK, store, "--edit", *map(str, fds), identity(store), "2", "11"]
            p = subprocess.run(args, input=pack("<III", 120, 22, 0), capture_output=True, pass_fds=fds, timeout=5)
            assert p.returncode == 2 and not p.stdout and b"terminal:" in p.stderr, (p, data)
    print("terminal opening:", len(invalid), "wrong slots, editor keys, counts, offsets and lengths rejected")


def worker_exit(root):
    store = synthetic(root, "lost-worker")
    private = root / "lost-worker-session"
    with editor(private, store, 2) as send:
        send(b"original")
    before = image(private, store).read_bytes()
    cmd = [root / ".build/session", private, identity(store), "terminal", "1"]
    with subprocess.Popen(cmd, stdin=subprocess.PIPE, stdout=subprocess.PIPE) as worker:
        pipes = worker.stdin.fileno(), worker.stdout.fileno()
        task_args = [terminal.TASK, store, "--edit", *map(str, pipes), identity(store), "2"]
        with subprocess.Popen(task_args, pass_fds=pipes, restore_signals=False,
                              stdin=subprocess.PIPE, stdout=subprocess.PIPE) as task:
            def exchange(data):
                task.stdin.write(pack("<III", 120, 22, len(data))+data)
                task.stdin.flush()
                size, _ = unpack("<II", task.stdout.read(8))
                return frame(task.stdout.read(size))
            try:
                assert exchange(b"")[0, 20][1] == "> original▏"
                worker.kill()
                worker.wait(timeout=3)
                rows = exchange(b" interrupted")
                assert rows[0, 20][1] == "> original interrupted▏"
                assert "Save unconfirmed" in rows[0, 21][1]
                task.stdin.close()
                assert task.wait(timeout=3) == 0
            finally:
                if task.poll() is None:
                    task.kill()
                if worker.poll() is None:
                    worker.kill()
    assert before == image(private, store).read_bytes()
    print("terminal editor: broken recovery pipe preserves in-memory and last acknowledged drafts")


def oversized(root):
    store = synthetic(root, "large-draft")
    private = root / "large-session"
    with editor(private, store, 2) as send:
        send()
    result = subprocess.run([root / ".build/session", private, identity(store), "terminal", "1"],
                            input=b"put 0 1 2 0 1 -1 -1 131073\n"+b"x"*131073,
                            capture_output=True, check=True, timeout=5)
    assert b"ok 1 1" in result.stdout
    path = image(private, store)
    previous = path.read_bytes()
    with window(root, "--edit", private, store, "2") as w:
        w.finish(2)
    assert path.read_bytes() == previous
    print("terminal PTY: oversized preexisting private draft refused without truncation")


if __name__ == "__main__":
    root = Path(sys.argv[1])
    terminal.TASK = root / ".build/terminal"
    if sys.argv[2:] == ["--measure-opens"]:
        opening_frames(root, measure=True)
        sys.exit(0)
    opening_frames(root)
    wrong_opening(root)
    owned_slot(root)
    snapshots(root)
    selections(root)
    paste(root)
    test_host.fixture(root, delivery=False)
    windows(root)
    refusal(root)
    worker_exit(root)
    oversized(root)
