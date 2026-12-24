"""Exercise the native private edit log against the independent Slop forms reader."""
from hashlib import sha256
from pathlib import Path
from struct import pack
from time import perf_counter_ns
import os
import random
import resource
import runpy
import signal
import subprocess
import sys

from shelf_recovery_test import (ALL, BASE, DRAFTS, EDIT, LIMIT, LOCAL, RECOVER, SHIFT_LEFT,
                                 d, discard, editor, has, identity, kill_editor, live, no_tickets,
                                 recovered, saved, seed, terminal)
from shelf_test import END, ENTER, ESC
from forms.log import Put, read, record
from forms.storage import decode, encode
from forms.table import Table

OPEN = b"edit-open 3 62 0\n"
PARK = b"\x17"
COLUMNS = tuple("format workspace draft_id window project thread parent sequence original_bytes anchor caret text".split())


def args(private, store):
    return [private, identity(store), "terminal", "1"]


def worker(session, more=b"", *, limit=None):
    def restrict():
        signal.signal(signal.SIGXFSZ, signal.SIG_IGN)
        resource.setrlimit(resource.RLIMIT_FSIZE, (limit, limit))

    result = subprocess.run([d.BIN/"session", *session], capture_output=True, input=OPEN+more,
                            timeout=4, preexec_fn=restrict if limit is not None else None)
    if limit is not None:
        assert result.returncode == 2 and b"cannot append edit" in result.stderr, result
    else:
        assert result.returncode == 0 and not result.stderr, result
    ready, data = result.stdout.split(b"\n", 1)
    assert ready.startswith(b"ready 1 ")
    return data


def reply(row):
    _, _, key, _, _, _, _, seq, split, anchor, caret, body = row
    n = len(body.encode()) - split
    return f"recover {seq} {split} {anchor} {caret} {n}\n{key}{body}".encode()


def prior_version(root, old):
    store, private, path = seed(root, "earlier")
    original = next(iter(live(store)))
    expected = (1, identity(store), original, 1, 3, 62, 0, 1, len(BASE.encode()), 4, 4, BASE+"kept")
    if old:
        terminal.TASK = old
        try:
            kill_editor(store, private, [ALL+b"kept"])
        finally:
            terminal.TASK = d.BIN/"terminal"
    else:
        path.write_bytes(encode(Table(COLUMNS, (expected,))))
        path.chmod(0o600)
    raw = path.read_bytes()
    assert decode(raw).rows == (expected,)
    with editor(private, store) as send:
        has(send(DRAFTS), RECOVER)
        assert path.read_bytes() == raw
        send(b"!")
        assert path.read_bytes().startswith(b"KTL1")
        send(b"?")
    journal = path.read_bytes()
    assert recovered(journal)[-1] == BASE+"kept!?"
    if old:
        terminal.TASK = old
        try:
            with editor(private, store) as send:
                has(send(DRAFTS), "Private edit changed or unreadable")
            assert path.read_bytes() == journal
        finally:
            terminal.TASK = d.BIN/"terminal"
    with editor(private, store) as send:
        has(send(DRAFTS), "kept!?")
        send(ALL + LOCAL.encode())
        send(SHIFT_LEFT, selected=("🌱",))
        has(send(PARK), "Edit kept privately")
    parked = path.read_bytes()
    assert b"kept" not in parked and decode(parked).rows[0][-1] == BASE+LOCAL
    terminal.TASK = old or d.BIN/"terminal"
    try:
        with editor(private, store) as send:
            has(send(DRAFTS, selected=("🌱",)), RECOVER)
            send("甲".encode())
            discard(send)
    finally:
        terminal.TASK = d.BIN/"terminal"
    assert not path.exists()
    print("edit log: previous snapshot, migration, private park and reverse selection", "with previous binary" if old else "")


def crash(root):
    store, private, path = seed(root, "short")
    kill_editor(store, private, [ALL + b"abc", "🌱".encode()])
    before = path.read_bytes()
    assert len(read(before).transactions) == 2
    session = args(private, store)
    expected = reply(recovered(before))
    cmd = b"edit-splice 3 4 6 6 3\n" + "甲".encode()
    assert worker(session, cmd) == expected + b"stored\n"
    whole = path.read_bytes()
    assert whole.startswith(before) and recovered(whole)[-1] == BASE+"abc甲"
    extra = len(whole)-len(before)
    for cut in range(extra):
        path.write_bytes(whole[:len(before)+cut])
        assert worker(session) == expected, cut
        assert path.read_bytes() == whole[:len(before)+cut]
    for n in (1, 10, 12, extra-1):
        path.write_bytes(before)
        assert worker(session, cmd, limit=len(before)+n) == expected
        partial = path.read_bytes()
        assert partial == whole[:len(before)+n]
        assert worker(session) == expected and path.read_bytes() == partial
        assert worker(session, cmd) == expected + b"stored\n"
        assert recovered(path.read_bytes()) == recovered(whole)
        assert len(read(path.read_bytes()).transactions) == 1

    # Interrupt before the append, after each syscall and before the response.
    source = runpy.run_path(str(Path(__file__).with_name("build.py")))["session_task"]()
    start = source.index("  proc edit_append(")
    stop = source.index("  proc edit_splice()", start)
    lines = source[start:stop].splitlines(keepends=True)
    stages = ("    try write(fd,", "    try sync(fd)", "    try close(fd)")
    pause = ('    write(1,response,0,put(response,0,"."));\n'
             '    if read(0,response,0,1)!=1 { fail("Interrupted test."); }\n')
    for marker in stages:
        i, = (i for i, line in enumerate(lines) if line.startswith(marker))
        if marker == stages[0]:
            lines[i] = pause + lines[i]
        lines[i] += pause
    script = root/"append.kn"
    script.write_text(source[:start]+"".join(lines)+source[stop:])
    tool = root/"append"
    subprocess.run([os.environ["KERN"], "build", script, "--io", "--files", "--include",
                    os.environ["KERN_TREE"], "-o", tool], check=True, timeout=45)
    for stage in range(4):
        path.write_bytes(before)
        with subprocess.Popen([tool, *session], stdin=subprocess.PIPE, stdout=subprocess.PIPE) as proc:
            try:
                assert proc.stdout.readline().startswith(b"ready 1 ")
                proc.stdin.write(OPEN+cmd)
                proc.stdin.flush()
                assert proc.stdout.read(len(expected)) == expected
                for i in range(stage+1):
                    if i:
                        proc.stdin.write(b"+")
                        proc.stdin.flush()
                    assert proc.stdout.read(1) == b"."
            finally:
                proc.kill()
                assert proc.wait(timeout=3) == -signal.SIGKILL
        final = whole if stage else before
        assert path.read_bytes() == final
        assert worker(session) == reply(recovered(final))
    print(f"edit log: {extra} torn prefixes, four real short writes and four interrupted append stages")

def malformed(root):
    store, private, path = seed(root, "invalid")
    kill_editor(store, private, [ALL + "a甲b".encode(), b"!", b"z"])
    session = args(private, store)
    raw = path.read_bytes()
    base, first, second = [record(tx) for tx in read(raw).transactions]
    head = b"KTL1"+base
    op, = read(raw).transactions[1]
    previous = op.row[1]
    public = (store/"log.ktl").read_bytes()
    bad = [b"KTL1"+base[:-1], raw[:-1]+bytes([raw[-1]^1]), head+second, head+first+first,
           head+first[:9]+b"abc"+first[12:], head+first[:7]+b"q"+first[8:],
           head+record([op, op]), head+record([Put("splice", 2, op.row)]),
           head+record([Put("edit", 1, op.row)]), head+record([Put("splice", 1, op.row[:-1])])]
    for i, val in [(0, 2), (1, previous^1), (2, -1), (2, 2), (2, 6), (3, -1), (3, 2),
                   (4, 2), (5, 100), (6, b"text"), (6, "n"*4097), (0, "1"), (4, None)]:
        row = list(op.row)
        row[i] = val
        bad.append(head+record([Put("splice", 1, tuple(row))]))
    # A short payload cannot hide a complete frame later in the same log.
    wide = record([Put("splice", 1, (*op.row[:-1], "z"*128))])
    bad.append(head+wide[:14]+first)
    for case, data in enumerate(bad):
        path.write_bytes(data)
        assert worker(session) == b"changed\n", case
        assert path.read_bytes() == data
    path.write_bytes(raw)
    expected = reply(recovered(raw))
    invalid = (b"2 0 1 1 0\n", b"1 1 0 0 0\n", b"1 0 2 2 0\n", b"9 0 0 0 0\n",
               b"1 0 0 0 1\n\0", b"1 0 0 0 2\n\xc0\x80", b"7 0 9 8 1\nx")
    for packet in invalid:
        assert worker(session, b"edit-splice "+packet+b"edit-clear\n") == expected+b"changed\n"*2
        assert path.read_bytes() == raw
    assert public == (store/"log.ktl").read_bytes()
    print(f"edit log: {len(bad)} damaged files and {len(invalid)} invalid changes refused")


def competing(root):
    store, private, path = seed(root, "conflict")
    kill_editor(store, private, [ALL + b"one"])
    raw = path.read_bytes()
    row, = read(raw).transactions[0]
    replacement = b"KTL1"+record([Put("edit", 1, (*row.row[:-1], BASE+"two"))])
    assert len(replacement) == len(raw)
    assert recovered(replacement)[-1] == BASE+"two"
    # An unrelated file can have exactly the same length and a valid checksum.
    peer = private/"peer"
    peer.write_bytes(replacement)
    peer.chmod(0o600)
    for action in (b"x", PARK, SHIFT_LEFT):
        for kind in ("different", "unlinked", "symlink", "linked", "mode"):
            path.write_bytes(raw)
            with editor(private, store) as send:
                has(send(DRAFTS), RECOVER)
                if kind == "different":
                    path.write_bytes(replacement)
                elif kind == "mode":
                    path.chmod(0o644)
                else:
                    path.unlink()
                    if kind == "symlink":
                        path.symlink_to(peer)
                    if kind == "linked":
                        os.link(peer, path)
                has(send(action, selected=None), "Private edit changed or unreadable")
                if kind == "unlinked":
                    assert not path.exists()
                else:
                    assert path.read_bytes() == (raw if kind == "mode" else replacement)
                    assert peer.read_bytes() == replacement
                    path.unlink()
            path.touch(mode=0o600)
    no_tickets(store)
    print("edit log: replaced, missing, linked and public files protected on insert, park and selection")


def sustained(root):
    store, private, path = seed(root, "continuous")
    session = args(private, store)
    original = (store/"log.ktl").read_bytes()
    with editor(private, store) as send:
        send(DRAFTS)
        send(EDIT)
        send(ALL+b"start")
        initial = path.stat().st_ino
        for _ in range(128):
            send(b"x")
        data = path.read_bytes()
        assert len(read(data).transactions) == 129 and path.stat().st_ino == initial
        assert recovered(data)[-1] == BASE+"start"+"x"*128
    assert worker(session) == reply(recovered(data))
    with editor(private, store) as send:
        has(send(DRAFTS), RECOVER)
        send(b"!")
        assert path.stat().st_ino != initial
        compact = path.read_bytes()
        assert len(read(compact).transactions) == 1
        assert recovered(compact)[-1] == BASE+"start"+"x"*128+"!"
        send(ALL+b"a"*4095)
        for _ in range(6):
            send(b"t"*4096)
        # Replacing a large selection should drop the old private bytes.
        for _ in range(4):
            send(b"\x01"+b"a"*4095)
        assert b"tttt" not in path.read_bytes()
        assert recovered(path.read_bytes())[-1] == BASE+"a"*4095
        send(ESC)
        has(send(None), "Discard unsaved")
        send(END)
        has(send(ENTER), "Project drafts")
    assert original == (store/"log.ktl").read_bytes()
    assert saved(private, store)[62][-1] == "composer"
    no_tickets(store)
    print("edit log: 128 changes, compaction and large replacements")


def trace(root, name):
    # Compare the directed byte offsets and text after every input packet.
    store, private, path = seed(root, name)
    session = args(private, store)
    states = []
    rng = random.Random(34235)
    keys = (b"x", b"z", b"\x7f", b"\x1b[D", b"\x1b[C", SHIFT_LEFT, "甲".encode(),
            "a\u0301".encode(), "👩‍💻".encode(), b"\n", b"\x1b[3~", b"\x7f\x7f", b"foo\x7f!")
    for i in range(8):
        with editor(private, store) as send:
            if i:
                has(send(DRAFTS, selected=None), RECOVER)
            else:
                send(DRAFTS)
                send(EDIT)
                send(ALL+b"start")
            for _ in range(40):
                send(rng.choice(keys), selected=None)
                row = recovered(path.read_bytes())
                a, b, text = row[9:]
                body = text.encode()
                states.append(pack("<III", a, b, len(body)) + body)
        assert worker(session) == reply(row)
    return states


def compare(root, old):
    actual = trace(root, "current")
    if old:
        terminal.TASK = old
        try:
            expected = trace(root, "old")
        finally:
            terminal.TASK = d.BIN/"terminal"
        for i, (left, right) in enumerate(zip(expected, actual, strict=True)):
            assert left == right, (i, left, right)
    digest = sha256(b"".join(actual)).hexdigest()
    # Captured from the full-snapshot terminal at 72740ef.
    assert digest == "741bda6392e380f8b8234496d55fc3fc7c227344a35231179b1c9a8ba8a33a1d", digest
    print("edit log: 320 previous input states over eight opens")


def measure(root):
    # Alternate one-byte insertion and Backspace. Keep the same changed
    # text for both workers and stop at the first scheduled compaction.
    for size in (40, 4096, LIMIT):
        store, private, path = seed(root, f"bench-{size}", "a"*size)
        with editor(private, store) as send:
            send(DRAFTS)
            send(EDIT)
            send(ALL+b"x"*min(size-1, 4095))
            for start in range(4095, size-1, 4096):
                send(b"x"*min(4096, size-1-start))
            send(PARK)
            send(DRAFTS)
            # Start a fresh log with size-1 bytes on the new worker.
            send(b"z")
            before = path.read_bytes()
            assert recovered(before)[-1] == "a"*size+"x"*(size-1)+"z"
            times = []
            total = 0
            for i in range(129):
                packet = b"z" if i%2 else b"\x7f"
                start = perf_counter_ns()
                send(packet, 96, 24)
                times.append(perf_counter_ns()-start)
                data = path.read_bytes()
                if i < 128:
                    total += len(data) - (len(before) if data.startswith(before) else 0)
                if i == 127:
                    # Include the real terminal reopening the longest journal.
                    longest = data
                before = data
            assert recovered(data)[-1] == "a"*size+"x"*(size-1)
        assert recovered(longest)[-1] == "a"*size+"x"*(size-1)+"z"
        path.write_bytes(longest)
        with editor(private, store) as send:
            send(b"", 96, 24)
            start = perf_counter_ns()
            view = send(DRAFTS, 96, 24)
            elapsed = perf_counter_ns()-start
            has(view, RECOVER)
        events = sorted(times[:128])
        print(size, total, (events[63]+events[64])/2e6, events[121]/1e6, times[128]/1e6, elapsed/1e6)


def main(work, old=None):
    d.BIN = work/".build"
    terminal.TASK = d.BIN/"terminal"
    root = work/"edit-log"
    root.mkdir()
    if old == "--measure":
        return measure(root)
    prior_version(root, old)
    crash(root)
    malformed(root)
    competing(root)
    sustained(root)
    compare(root, old)


if __name__ == "__main__":
    extra = sys.argv[2:]
    if extra and extra != ["--measure"]:
        extra = [Path(extra[0]).absolute()]
    main(Path(sys.argv[1]).absolute(), *extra)
