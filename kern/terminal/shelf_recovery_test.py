"""Interrupted edits must survive privately, never silently become shared rows."""
from pathlib import Path
from statistics import median
from struct import pack, unpack
import os
import resource
import runpy
import signal
import subprocess
import sys
from time import perf_counter_ns

from shelf_test import (ALL, CLEAR, COPY, DRAFTS, EDIT, ENTER, ESC, LIMIT, SAVE, SHIFT_LEFT,
                        accepted, change, d, editor, has, identity, image, live, no_tickets,
                        saved, terminal)
from forms.log import Put, read, record as transaction
from forms.storage import decode, encode
from forms.table import Table

BASE = "original π"
LOCAL = "private e\u0301🌱"
SECRET = "private local replacement"
RECOVER = "Recovered private edit"


def record(private, store, thread=62, slot=1):
    return private / f"{identity(store)}.terminal.{slot}.project.3.{thread}.ktb"


def recovered(data):
    if data.startswith(b"KTB1"):
        row, = decode(data).rows
        return row
    log = read(data)
    assert log.valid == len(data) and not log.torn
    assert data == b"KTL1" + b"".join(map(transaction, log.transactions))
    (base,), *edits = log.transactions
    assert isinstance(base, Put) and (base.table, base.key) == ("edit", 1)
    row = list(base.row)
    source = row[11].encode()[:row[8]]
    text = row[11].encode()[row[8]:]
    proof = transaction([base])
    for step, (op,) in enumerate(edits, 1):
        assert isinstance(op, Put) and (op.table, op.key) == ("splice", 1)
        number, prev, start, cut, a, b, change = op.row
        assert number == step and prev == unpack("<I", proof[4:8])[0]
        assert 0 <= start <= start+cut <= len(text)
        text = text[:start] + change.encode() + text[start+cut:]
        assert 0 <= min(a, b) <= max(a, b) <= len(text) <= LIMIT
        text[:a].decode()
        text[:b].decode()
        row[9:] = a, b, (source+text).decode()
        proof = transaction([op])
    return tuple(row)


def seed(root, name, original=BASE):
    store, private = d.fixture(root, name)
    change(store, "save", text=original)
    with editor(private, store) as send:
        send(b"composer")
    return store, private, record(private, store)


def kill_editor(store, private, keys):
    # Close the native task with no further input or graceful shutdown.
    with terminal.launch(private, "1", [store]) as task:
        for key in (DRAFTS, EDIT, *keys):
            task.stdin.write(pack("<III", 110, 20, len(key)) + key)
            task.stdin.flush()
            n, _ = unpack("<II", task.stdout.read(8))
            assert 0 < n <= 4194304 and len(task.stdout.read(n)) == n
        task.kill()
        assert task.wait(timeout=5) == -9


def discard(send):
    send(ESC, selected=None)
    has(send(None), "Discard unsaved")
    has(send(ENTER), "Project drafts")


def interrupted(root):
    store, private, path = seed(root, "kill")
    before = image(private, store).read_bytes()
    shared = (store/"log.ktl").read_bytes()
    key, = live(store)
    kill_editor(store, private, [ALL + LOCAL.encode(), SHIFT_LEFT, SAVE])
    assert path.stat().st_mode & 0o777 == 0o600
    raw = path.read_bytes()
    row = recovered(raw)
    assert row[:8] == (1, identity(store), key, 1, 3, 62, 0, 1)
    assert row[8:] == (len(BASE.encode()), len(LOCAL.encode()), len(LOCAL.encode())-4, BASE+LOCAL)
    assert shared == (store/"log.ktl").read_bytes() and before == image(private, store).read_bytes()
    for i in range(19):
        change(store, "save", text=f"newer {i}")
    d.command(store, "compact")
    with editor(private, store, 62, 61) as send:
        assert RECOVER not in has(send(DRAFTS), "Project drafts")
    with editor(private, store, 61, 62) as send:
        has(send(DRAFTS, selected=("🌱",)), RECOVER)
        stamp = path.stat()
        send(b"", 80, 15, selected=("🌱",))
        assert path.read_bytes() == raw and path.stat().st_ino == stamp.st_ino
        send("é".encode())
        updated = LOCAL[:-1] + "é"
        assert recovered(path.read_bytes())[-1] == BASE+updated
        accepted(send, SAVE, "Replace this", "Draft updated")
        assert not path.exists()
    assert key not in live(store) and updated in live(store).values()
    assert saved(private, store)[62][-1] == "composer"
    with editor(private, store) as send:
        assert RECOVER not in has(send(DRAFTS), "Project drafts")
    no_tickets(store)
    print("edit recovery: killed during review, reversed selection, reordered panes, paged original and compaction")


def park(root):
    store, private, path = seed(root, "keep")
    shared = (store/"log.ktl").read_bytes()
    keep = b"\x17"
    with editor(private, store) as send:
        send(DRAFTS)
        send(EDIT)
        has(send(keep), "Draft unchanged")
        has(send(ALL + SECRET.encode() + keep), "^W keep private")
        has(send(keep, 56, 9), "Edit draft")
        current = has(send(keep, 56, 9), "Edit kept privately")
        assert SECRET not in current and "composer" in current
        send(b" newer")
    assert path.exists() and saved(private, store)[62][-1] == "composer newer"
    with editor(private, store) as send:
        has(send(DRAFTS), SECRET)
        has(send(keep), "Edit kept privately")
        has(send(DRAFTS), SECRET)
        discard(send)
    assert not path.exists() and (store/"log.ktl").read_bytes() == shared
    no_tickets(store)
    print("edit recovery: explicit keep, resize, restart, return to newer typing and discard")


def conflicts(root):
    store, private, path = seed(root, "other")
    with editor(private, store) as first:
        first(DRAFTS)
        first(EDIT)
        first(ALL + SECRET.encode())
        with editor(private, store) as second:
            assert RECOVER not in has(second(DRAFTS), "Project drafts")
            second(EDIT)
            second(ALL + b"second")
            other = record(private, store, slot=2)
            assert other.is_file() and path.is_file() and SECRET.encode() not in other.read_bytes()
            accepted(second, SAVE, "Replace this", "Draft updated")
            assert not other.exists()
    log = (store/"log.ktl").read_bytes()
    with editor(private, store) as send:
        has(send(DRAFTS), RECOVER)
        accepted(send, SAVE, "Replace this", "Save unconfirmed")
        assert path.is_file() and (store/"log.ktl").read_bytes() == log
        accepted(send, COPY, "Save a copy", "Saved to project")
    assert not path.exists() and set(live(store).values()) == {"second", SECRET}
    kill_editor(store, private, [ALL + b"local alternative"])
    key = next(k for k, v in live(store).items() if v == SECRET)
    change(store, "remove", key)
    with editor(private, store) as send:
        has(send(DRAFTS), RECOVER)
        accepted(send, SAVE, "Replace this", "Save unconfirmed")
        discard(send)
    assert not path.exists() and list(live(store).values()) == ["second"]
    no_tickets(store)
    print("edit recovery: overlapping windows, stale replacement, copy, removal and explicit discard")


def protected(root):
    store, private, path = seed(root, "protected")
    kill_editor(store, private, [ALL + SECRET.encode(), b"\x17"])
    raw = path.read_bytes()
    assert raw.startswith(b"KTB1")
    image_ = decode(raw)
    values, = image_.rows
    log = (store/"log.ktl").read_bytes()

    def denied():
        with editor(private, store) as send:
            for key in (DRAFTS, EDIT, SAVE, ENTER):
                has(send(key), "Private edit changed or unreadable")
        assert log == (store/"log.ktl").read_bytes()

    def changed(field, value):
        row = list(values)
        row[field] = value
        return encode(Table(image_.columns, (tuple(row),)))

    for bad in [b"", raw[:-1], raw[:-1]+bytes([raw[-1]^1]), raw+b"x", bytes(263169),
                changed(0, 2), changed(1, "f"*32), changed(2, "z"*32), changed(3, 2),
                changed(4, 1), changed(5, 61), changed(6, 2), changed(7, 0),
                changed(8, 0), changed(9, -1), changed(10, 9000)]:
        path.write_bytes(bad)
        denied()
        assert path.read_bytes() == bad
    path.write_bytes(raw)
    path.chmod(0o644)
    denied()
    path.chmod(0o600)
    other = private/"foreign"
    path.rename(other)
    path.symlink_to(other)
    denied()
    path.unlink()
    os.link(other, path)
    denied()
    other.unlink()
    assert path.read_bytes() == raw
    # A valid table from a different subsystem must never be decoded as this edit.
    foreign = ("other", *image_.columns[1:])
    path.write_bytes(encode(Table(foreign, (values,))))
    denied()
    path.write_bytes(raw)
    replacement = changed(11, BASE+"third window".ljust(len(SECRET)))
    with editor(private, store) as send:
        has(send(DRAFTS), RECOVER)
        send(SAVE)
        path.write_bytes(replacement)
        has(send(ENTER), "Private edit changed or unreadable")
        send(b"new")
        assert path.read_bytes() == replacement
    assert log == (store/"log.ktl").read_bytes()
    with editor(private, store) as send:
        has(send(DRAFTS), "third window")
        send(ESC)
        send(None)
        path.write_bytes(raw)
        has(send(ENTER), "Private edit changed or unreadable")
    assert path.read_bytes() == raw and (store/"log.ktl").read_bytes() == log
    no_tickets(store)
    print("edit recovery: 16 malformed images, wrong schema, permissions, links and conflicts before save and discard")


def bounds(root):
    original = "x"*LIMIT
    store, private, path = seed(root, "bounds", original)
    kill_editor(store, private, [CLEAR])
    with editor(private, store) as send:
        has(send(DRAFTS), RECOVER)
        assert recovered(path.read_bytes())[-1] == original
        for _ in range(32):
            send(b"y"*4096)
        has(send(b"z"), "Over 128 KiB")
    assert recovered(path.read_bytes())[-1] == original+"y"*LIMIT
    with editor(private, store) as send:
        has(send(DRAFTS), RECOVER)
        send(CLEAR)
        for _ in range(32):
            send(b"x"*4096)
        assert not path.exists()
        send(ESC)
        has(send(None), "Project drafts")
    assert list(live(store).values()) == [original]
    print("edit recovery: empty replacement, both 128 KiB limits and reverting to the original")


def interrupted_reply(root, swapped):
    name = "replaced" if swapped else "lost"
    store, private, path = seed(root, name)
    tools = root/(name+"-tools")
    tools.mkdir()
    for name in ("terminal", "session", "store"):
        (tools/name).symlink_to(d.BIN/name)
    wrapper = tools/"rewind"
    wrapper.write_text(f"""#!/usr/bin/python3 -I
import subprocess, sys
from pathlib import Path
argv = sys.argv[1:]
p = subprocess.run([{str(d.BIN / 'rewind')!r}, *argv], stdout=subprocess.PIPE, check=True)
if argv[5] == "2":
    if not {swapped!r}:
        sys.exit(71)
    Path({str(path)!r}).write_bytes(Path(__file__).with_name("foreign").read_bytes())
sys.stdout.buffer.write(p.stdout)
""")
    wrapper.chmod(0o700)
    terminal.TASK = tools/"terminal"
    try:
        with editor(private, store) as send:
            send(DRAFTS)
            send(EDIT)
            if swapped:
                send(ALL + b"other copy")
                foreign = path.read_bytes()
                (tools/"foreign").write_bytes(foreign)
            send(ALL + SECRET.encode())
            outcome = "Saved. Private file changed" if swapped else "Save unconfirmed"
            accepted(send, SAVE, "Replace this", outcome)
    finally:
        terminal.TASK = d.BIN/"terminal"
    before = (store/"log.ktl").read_bytes()
    assert path.exists() and list(live(store).values()) == [SECRET]
    if swapped:
        assert path.read_bytes() == foreign
        with editor(private, store) as send:
            has(send(DRAFTS), "other copy")
            discard(send)
        assert not path.exists() and before == (store/"log.ktl").read_bytes()
        no_tickets(store)
        print("edit recovery: private replacement survived an acknowledged shared save")
        return
    with editor(private, store) as send:
        has(send(DRAFTS), RECOVER)
        accepted(send, SAVE, "Replace this", "Save unconfirmed")
        accepted(send, COPY, "Save a copy", "Saved to project")
    assert before == (store/"log.ktl").read_bytes() and not path.exists()
    no_tickets(store)
    print("edit recovery: lost store acknowledgement, no automatic replay, no duplicate after explicit copy")


def publication(root):
    # Pause a disposable session worker immediately after each publication step.
    code = runpy.run_path(str(Path(__file__).with_name("build.py")))["session_task"]()
    start = code.index("  proc publish(")
    stop = code.index("  proc at(", start)
    lines = code[start:stop].splitlines(keepends=True)
    steps = ("try write(fd,", "try sync(fd)", "try close(fd)", "try rename(", "try sync(directory_fd)")
    pauses = [i for i, line in enumerate(lines) if line.strip().startswith(steps)]
    for i, step in zip(pauses, steps, strict=True):
        assert lines[i].strip().startswith(step)
        lines[i] += ('    write(1,response,0,put(response,0,"."));\n'
                     '    if read(0,response,0,1)!=1 { fail("Interrupted test."); }\n')
    source = root/"stopped.kn"
    source.write_text(code[:start] + "".join(lines) + code[stop:])
    tool = root/"stopped"
    subprocess.run([os.environ["KERN"], "build", source, "--io", "--files", "--include",
                    os.environ["KERN_TREE"], "-o", tool], check=True, timeout=50)

    def limit_child():
        signal.signal(signal.SIGXFSZ, signal.SIG_IGN)
        resource.setrlimit(resource.RLIMIT_FSIZE, (47, 47))

    for step in range(6):
        store, private, path = seed(root, f"stage-{step}")
        kill_editor(store, private, [ALL + b"first"])
        prev = path.read_bytes()
        other = image(private, store).read_bytes()
        public = (store/"log.ktl").read_bytes()
        key, = live(store)
        args = [private, identity(store), "terminal", "1"]
        opening = b"edit-open 3 62 0\n"
        initial = b"recover 1 11 5 5 5\n" + key.encode() + BASE.encode() + b"first"
        command = b"edit-stage 1 11 6 6 6\n" + key.encode() + BASE.encode() + b"second"
        pending = path.with_suffix(".pending")
        if step == 5:
            failed = subprocess.run([d.BIN/"session", *args], input=opening+command, capture_output=True,
                                    timeout=5, preexec_fn=limit_child)
            assert failed.returncode == 2 and b"cannot write save" in failed.stderr, failed
            assert pending.stat().st_size == 47 and pending.stat().st_mode & 0o777 == 0o600
        else:
            with subprocess.Popen([tool, *args], stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                                  stderr=subprocess.PIPE) as worker:
                try:
                    assert worker.stdout.readline().startswith(b"ready 1 ")
                    worker.stdin.write(opening+command)
                    worker.stdin.flush()
                    assert worker.stdout.read(len(initial)) == initial
                    for i in range(step+1):
                        if i:
                            worker.stdin.write(b"+")
                            worker.stdin.flush()
                        assert worker.stdout.read(1) == b"."
                    other_slot = subprocess.run([d.BIN/"session", *args], input=opening, capture_output=True,
                                                timeout=5)
                    assert other_slot.returncode == 2 and b"session in use" in other_slot.stderr
                finally:
                    worker.kill()
                    assert worker.wait(timeout=5) == -signal.SIGKILL
        expected = "second" if step in (3, 4) else "first"
        assert (path.read_bytes() == prev) == (expected == "first")
        with editor(private, store) as send:
            has(send(DRAFTS), expected)
            assert recovered(path.read_bytes())[-1] == BASE+expected
            assert not pending.exists()
            discard(send)
        assert not path.exists() and (store/"log.ktl").read_bytes() == public
        assert image(private, store).read_bytes() == other
    print("edit recovery: five killed publication stages, exclusive slot, short write and staging cleanup")


def measure(root):
    for n in (40, 4096, LIMIT):
        store, private, _ = seed(root, "timing-" + str(n), "a"*n)
        samples = []
        with editor(private, store) as send:
            send(DRAFTS)
            send(EDIT)
            send(CLEAR)
            for i in range(0, n-1, 4096):
                send(b"x"*min(4096, n-1-i))
            for _ in range(17):
                start = perf_counter_ns()
                send(b"z", 96, 24)
                saved_at = perf_counter_ns()
                send(b"\x7f", 96, 24)
                samples.append(((saved_at-start)/1e6, (perf_counter_ns()-saved_at)/1e6))
        print(n, "insert and backspace ms", *(round(median(m), 5) for m in zip(*samples[2:])))


def main(work):
    d.BIN = work/".build"
    terminal.TASK = d.BIN/"terminal"
    root = work/"shelf-recovery"
    root.mkdir()
    if sys.argv[2:] == ["--measure"]:
        return measure(root)
    for test in (interrupted, park, conflicts, protected, bounds, publication):
        test(root)
    for swapped in (False, True):
        interrupted_reply(root, swapped)


if __name__ == "__main__":
    main(Path(sys.argv[1]).absolute())
