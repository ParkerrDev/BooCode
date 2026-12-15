"""Interrupt both sides of a terminal retry. No real homes, programs or accounts."""
from pathlib import Path
from statistics import median
from struct import pack
from time import perf_counter_ns
import os
import select
import subprocess
import sys

import delivery_test as d
from catalog_test import visible
from compare import END as LAST, HERE, QUIT, TAB
from editor_test import BEGIN, CLEAR, END, editor, image, saved, terminal
from fork_test import ENTER, RETRY, TEXT, choose, fixture
from forms.storage import decode, encode
from forms.table import Table
from launch_test import replace
from providers_test import competing_writer, no_tickets, setup_cli
from pty_test import window

KEEP, DROP = b"\x0b", b"\x04"
PROMPT = "  unsent π 🐈\nsecond line\twith controls\x1b[2J\n".encode()
HELD = "Private retry kept separately"


def read_exact(task, n):
    result = bytearray()
    while len(result) < n:
        assert select.select([task.stdout], [], [], 4)[0], (n, len(result))
        part = os.read(task.stdout.fileno(), n-len(result))
        assert part, (n, len(result), task.poll())
        result.extend(part)
    return bytes(result)


def session(private, wid, data, binary=None, *, ok=True, slot="1"):
    cmd = [binary or d.BIN / "session", private, wid, "terminal", slot, "panes"]
    p = subprocess.run(cmd, input=b"open 0\n" + data, capture_output=True, timeout=8)
    assert (p.returncode == 0) == ok, (p.returncode, p.stderr[:120], p.stdout[:60])
    return p.stdout


def stage(token, text=PROMPT, rev=0):
    n = len(text)
    return (f"stage-retry {rev} 62 205 1\n3 63 0 3 {n} {n} {n}\n".encode() + text + token)


def pending(private, store):
    return image(private, store).with_suffix(".retry.ktb")


def prepare(store, private, *, publish=True, text=PROMPT, retain=True, files=b""):
    # Pause an actual confirm helper after it holds the exclusive lock.
    # The window checkpoint and branch writer use different directories.
    private.mkdir(exist_ok=True, mode=0o700)
    wid = d.command(store, "workspace-id").decode().strip()
    old = TEXT[205].encode()
    packet = pack("<12Q", 3, 1, 205, 1, len(old), 6, len(text), 2, 61, 62, 0, 0)
    packet += text + old + b"Claude" + text + files
    args = [d.BIN / "rewind", store, "fork-view", "2", "205", "1", "5" if files else "3", str(len(text)),
            "61", "62", private, wid]
    preview = subprocess.run(args, input=packet, capture_output=True, check=True, timeout=7).stdout
    args[2] = "fork-confirm"
    with subprocess.Popen(args, stdin=subprocess.PIPE, stdout=subprocess.PIPE, bufsize=0) as task:
        try:
            assert task.stdin.write(packet + preview[-64:]) == len(packet)+64
            assert read_exact(task, len(preview)) == preview
            receipt = read_exact(task, 32)
            if retain:
                result = session(private, wid, stage(receipt, text))
                assert result.endswith(b"ok 0 0\n")
                record = pending(private, store)
                assert (record.stat().st_mode & 0o777) == 0o600
                row, = decode(record.read_bytes()).rows
                assert row == (1, wid, receipt.decode(), 1, 0, 3, 63, 62, 3, 205, 1, text.decode())
            competing_writer(store, True)
            if publish:
                task.stdin.write(b"\1")
                assert read_exact(task, 1) == b"\1"
                assert task.wait(timeout=5) == 0
        finally:
            if task.poll() is None:
                task.kill()
            task.wait(timeout=5)
    competing_writer(store, False)
    assert all(text not in p.read_bytes() for p in store.iterdir() if p.is_file())
    return wid, receipt


def restart(root):
    for case in ("empty", "compact", "hidden", "maximum"):
        store, private = fixture(root, case)
        text = ("é"*65536).encode() if case == "maximum" else PROMPT
        wid, _ = prepare(store, private, text=text)
        record = pending(private, store)
        pre = record.read_bytes()
        if case == "compact":
            d.command(store, "compact")
        initial = (store / "log.ktl").read_bytes()
        other = session(private, wid, b"list\n", slot="2")
        assert other == b"reserved 2\nrows 0 0\nrows 0 0\n"
        ids = [61] if case == "hidden" else []
        with editor(private, store, *ids) as send:
            page = visible(send())
            assert "Recovered retry draft in thread 63" in page, page[-140:]
            if case == "hidden":
                assert "unsent" not in page
                send(b"\x0f63")
                assert "unsent" in visible(send(ENTER))
        assert not record.exists()
        assert saved(private, store)[63][-1] == text.decode()
        saved_bytes = image(private, store).read_bytes()
        # Crash after the new image became visible but before unlink.
        record.touch(mode=0o600)
        record.write_bytes(pre)
        with editor(private, store) as send:
            assert "Recovered retry" in visible(send())
        assert not record.exists() and image(private, store).read_bytes() == saved_bytes
        with editor(private, store) as send:
            assert "Recovered retry" not in visible(send())
            send(CLEAR)
        assert not saved(private, store)
        assert initial == (store / "log.ktl").read_bytes()
        no_tickets(store)
    print("retry recovery: compacted, hidden and full-size drafts, other slot and interrupted cleanup")


def disputed(root):
    for case in ("absent", "reuse", "edit", "provider", "tip", "private", "other", "wrong"):
        store, private = fixture(root, "hold-" + case)
        wid, receipt = prepare(store, private, publish=case not in ("absent", "reuse"))
        record = pending(private, store)
        if case == "reuse":
            _, other = prepare(store, root / "another-window", retain=False)
            assert receipt != other
            assert d.rows(store, "retry_receipts")[0][-1] == other.decode()
        if case == "edit":
            d.command(store, "edit", 207, 0, data=b"other context")
        if case == "tip":
            d.command(store, "message", 63, "new", "user", data=b"newer")
        if case in ("provider", "wrong"):
            d.command(store, "compact")
            if case == "provider":
                replace(store, "threads", [(*r[:4], "Codex", *r[5:]) if r[0]==63 else r
                                            for r in d.rows(store, "threads")])
            else:
                replace(store, "retry_receipts", [(63, "Claude", 210, "f"*32)])
        if case in ("private", "other"):
            thread = 63 if case == "private" else 62
            data = f"checkpoint 0 1\n3 {thread} 0 1 4 4 4\nmine".encode()
            assert session(private, wid, data).endswith(b"ok 1 1\n")
        before = record.read_bytes()
        log = (store / "log.ktl").read_bytes()
        with editor(private, store) as send:
            page = visible(send())
            assert HELD in page and "unsent" in page and r"\u{1b}" in page, (case, page[-210:])
            for key in (RETRY, KEEP+ENTER, DROP+ENTER, BEGIN+DROP+ENTER+END, ENTER):
                assert HELD in visible(send(key))
            assert "Enter discard" in visible(send(DROP))
            assert HELD in visible(send(ENTER, w=112))
            assert HELD in visible(send(ENTER))
        assert record.read_bytes() == before
        existing = record.with_suffix(".1.txt")
        existing.write_bytes(b"do not replace")
        with editor(private, store) as send:
            send()
            if case == "reuse":
                assert "Enter save private file" in visible(send(KEEP))
                assert "retry.2.txt" in visible(send(ENTER))
                copy = record.with_suffix(".2.txt")
                assert copy.read_bytes() == PROMPT and copy.stat().st_mode & 0o777 == 0o600
            else:
                assert "Enter discard" in visible(send(DROP))
                assert "Private retry discarded" in visible(send(ENTER))
                assert not record.with_suffix(".2.txt").exists()
        assert existing.read_bytes() == b"do not replace" and not record.exists()
        if case in ("private", "other"):
            assert saved(private, store)[thread][-1] == "mine"
        else:
            assert not image(private, store).exists()
        assert log == (store / "log.ktl").read_bytes()
        no_tickets(store)
    print("retry recovery: absent, reused ID, wrong receipt, provider, tip, edit, private conflicts and copy")


def pauses(root):
    source = (HERE.parent / "recovery/session.kn").read_text()
    start = source.index("  proc publish(")
    end = source.index("  proc at(", start)
    lines = source[start:end].splitlines(keepends=True)
    names = ("try write(fd,", "try sync(fd)", "try close(fd)", "try rename(", "try sync(directory_fd)")
    stop = """    write(1,response,0,put(response,0,"."));
    if read(0,response,0,1)!=1 { fail("Missing test input."); }
"""
    seen = 0
    for i, line in enumerate(lines):
        if line.strip().startswith(names):
            lines[i] += stop
            seen += 1
    assert seen == 5
    source = source[:start] + "".join(lines) + source[end:]
    marker = '    try sync(directory_fd) else { fail("Cannot sync private retry removal."); }'
    assert source.count(marker) == 1
    altered = root / "pause.kn"
    altered.write_text(source.replace(marker, stop + marker))
    tool = root / "pause"
    subprocess.run([os.environ["KERN"], "build", altered, "--include", os.environ["KERN_TREE"],
                    "--io", "--files", "-o", tool], check=True, timeout=60)
    return tool


def interruptions(root):
    tool = pauses(root)
    for accepted in (False, True):
        for step in range(5+int(accepted)):
            store, private = fixture(root, f"stop-{accepted}-{step}")
            if accepted:
                wid, receipt = prepare(store, private)
                request = b"retry-status 0\naccept-retry 0\n"
                answer = (b"reserved-retry 1\nrows 0 0\nretry 1 0 3 63 62 3 205 1 "
                          + str(len(PROMPT)).encode() + b"\n" + receipt + PROMPT)
            else:
                wid = d.command(store, "workspace-id").decode().strip()
                request = stage(b"a"*32)
                answer = b"reserved 1\nrows 0 0\n"
            cmd = [tool, private, wid, "terminal", "1", "panes"]
            with subprocess.Popen(cmd, stdin=subprocess.PIPE, stdout=subprocess.PIPE, bufsize=0) as p:
                try:
                    p.stdin.write(b"open 0\n" + request)
                    assert read_exact(p, len(answer)+1) == answer + b"."
                    for _ in range(step):
                        p.stdin.write(b"+")
                        assert read_exact(p, 1) == b"."
                    session(private, wid, b"", ok=False)
                finally:
                    p.kill()
                    p.wait(timeout=5)
            assert image(private, store).exists() == (accepted and step >= 3)
            assert pending(private, store).exists() == (step < 5 if accepted else step >= 3)
            with editor(private, store) as send:
                page = visible(send())
                if accepted:
                    assert "unsent" in page and HELD not in page
                else:
                    assert (HELD in page) == (step >= 3)
                    assert not d.rows(store, "conversation_branches")
            if accepted:
                assert saved(private, store)[63][-1] == PROMPT.decode()
                assert not pending(private, store).exists()
                assert len(d.rows(store, "conversation_branches")) == 1
            else:
                assert not image(private, store).exists()
            no_tickets(store)
    print("retry recovery: eleven forced stops during staging, checkpoint and private cleanup")


def refusal(root):
    store, private = fixture(root, "damaged")
    wid, receipt = prepare(store, private)
    record = pending(private, store)
    raw = record.read_bytes()
    table = decode(raw)
    row, = table.rows
    candidates = [b"", raw[:-1], raw[:16], raw[:-1]+bytes([raw[-1]^1])]
    for col, value in ((0, 0), (1, "0"*32), (2, "h"*32), (3, 3), (4, -1), (5, 0),
                       (6, 62), (7, 63), (8, 5), (9, 0), (10, -1), (11, ""), (11, "x"*131073)):
        candidates.append(encode(Table(table.columns, ((*row[:col], value, *row[col+1:]),))))
    for damaged in candidates:
        record.write_bytes(damaged)
        session(private, wid, b"retry-status 0\n", ok=False)
        assert not image(private, store).exists()
    record.write_bytes(raw)
    record.chmod(0o644)
    session(private, wid, b"", ok=False)
    record.chmod(0o600)
    # No action on a row that has not been read by this slot holder.
    for request in (stage(receipt), b"discard-retry 0\n", b"accept-retry 0\n", b"keep-retry 0\n"):
        session(private, wid, request, ok=False)
        assert record.read_bytes() == raw
    cmd = [d.BIN / "session", private, wid, "terminal", "1", "panes"]
    with subprocess.Popen(cmd, stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                          stderr=subprocess.PIPE, bufsize=0) as p:
        p.stdin.write(b"open 0\nretry-status 0\n")
        head = b"reserved-retry 1\nrows 0 0\nretry 1 0 3 63 62 3 205 1 " + str(len(PROMPT)).encode() + b"\n"
        assert read_exact(p, len(head)+32+len(PROMPT)) == head + receipt + PROMPT
        record.write_bytes(encode(Table(table.columns, ((*row[:-1], "different"),))))
        p.stdin.write(b"accept-retry 0\n")
        assert p.wait(timeout=5) != 0 and not image(private, store).exists()
        assert b"changed during review" in p.stderr.read()
    record.write_bytes(raw)
    with editor(private, store) as send:
        assert "Recovered retry" in visible(send())
    assert saved(private, store)[63][-1] == PROMPT.decode()
    print("retry recovery: damaged tables, private permissions, changed review, unoffered actions")


def torn_receipt(root):
    store, private = fixture(root, "torn")
    log = store / "log.ktl"
    start = log.stat().st_size
    prepare(store, private)
    full = log.read_bytes()
    staged = pending(private, store).read_bytes()
    lengths = [*range(start, start+13), len(full)//2 + start//2, *range(len(full)-34, len(full))]
    for size in lengths:
        log.write_bytes(full[:size])
        with editor(private, store) as send:
            assert HELD in visible(send()), size
        assert pending(private, store).read_bytes() == staged and not image(private, store).exists()
        assert log.stat().st_size == size
    log.write_bytes(full)
    with editor(private, store) as send:
        assert "Recovered retry" in visible(send())
    assert saved(private, store)[63][-1] == PROMPT.decode()
    print(f"retry recovery: {len(lengths)} torn branch frames held, complete frame recovered once")


def terminal_review(root):
    store, private = fixture(root, "missing-branch")
    text = ("first π\n" + "review\n"*30 + "last 🐈\n").encode()
    prepare(store, private, publish=False, text=text)
    child = HERE.parent / "provider/fixture.py"
    with window(d.CLI, *d.args(store, private, child=child)) as w:
        w.screen(marker=b"PgDn or End")
        w.screen(RETRY, marker=b"PgDn or End")
        w.screen(DROP, marker=b"PgDn or End")
        w.screen(LAST, marker=b"discard private retry")
        w.screen(KEEP, marker=b"Enter save private file")
        page = visible(w.screen(ENTER, marker=b"Private copy saved"))
        assert "Sending in" not in page and "terminal.1.retry.1.txt" in page
        w.screen(b"mine", marker=b"mine")
        w.finish(0, QUIT)
    assert saved(private, store)[62][-1] == "mine"
    assert pending(private, store).with_suffix(".1.txt").read_bytes() == text
    assert not d.rows(store, "conversation_branches")
    no_tickets(store)
    print("retry recovery: disputed prompt in a delivery PTY, private copy and return to editor")


def measure(root):
    for warm in (False, True):
        for size in (12, 131072):
            previews, confirms = [], []
            for index in range(13):
                store, private = fixture(root, f"timing-{warm}-{size}-{index}")
                if warm:
                    with editor(private, store) as send:
                        choose(send, 205, "first retry")
                        send(RETRY)
                        assert "Retry draft saved" in visible(send(ENTER))
                with editor(private, store) as send:
                    if warm:
                        send(TAB)
                        send(TAB)
                    choose(send, 205)
                    send(CLEAR + BEGIN)
                    for pos in range(0, size, 4096):
                        send(b"x"*min(size-pos, 4096))
                    send(END)
                    start = perf_counter_ns()
                    review = send(RETRY)
                    middle = perf_counter_ns()
                    if size > 12:
                        send(LAST)
                    ready = perf_counter_ns()
                    result = send(ENTER)
                    end = perf_counter_ns()
                    assert "Resend prompt" in visible(review) and "Retry draft saved" in visible(result)
                    if index >= 3:
                        previews.append((middle-start)/1e6)
                        confirms.append((end-ready)/1e6)
                assert saved(private, store)[64 if warm else 63][-1] == "x"*size
            ordinal = "second" if warm else "first"
            print(f"{ordinal} retry, {size} bytes, median of ten after three warmups, "
                  f"preview {median(previews):.3f} ms, confirmation {median(confirms):.3f} ms", flush=True)


def main(root):
    d.BIN = root / ".build"
    terminal.TASK = d.BIN / "terminal"
    root = root / "retry-cases"
    root.mkdir()
    if sys.argv[2:] == ["--measure"]:
        measure(root)
        return
    setup_cli(root)
    restart(root)
    disputed(root)
    interruptions(root)
    refusal(root)
    torn_receipt(root)
    terminal_review(root)


if __name__ == "__main__":
    main(Path(sys.argv[1]).absolute())
