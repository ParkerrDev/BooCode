"""Reuse real catalog rows through the compiled terminal with private stores."""
from contextlib import ExitStack, contextmanager
import os
from pathlib import Path
import signal
from statistics import median
from struct import pack, unpack
import subprocess
import sys
from time import perf_counter_ns

import delivery_test as d
from compare import DOWN, END, HERE, HOME, LEFT, ORACLE, PAGE_DOWN, PAGE_UP, QUIT, RIGHT, TAB, client
from editor_test import BACK, BEGIN, CLEAR, END as FINISH, SHIFT_LEFT, editor, image, saved, terminal
from forms.log import Delete, Put, record
from forms.storage import decode
from launch_test import ENTER, ESC, RELOAD, replace
from providers_test import MENU, competing_writer, expect, no_tickets, setup_cli
from pty_test import window

PROMPTS = b"\x10"
MAXIMUM = 131072


def visible(screen):
    return "\n".join(s for _, s in screen.values())


def fixture(root, name, rows):
    store, private = d.fixture(root, "catalog-" + name)
    replace(store, "prompts", rows)
    return store, private


def captures(root):
    bodies = ["first archived", *(f"item {i:03}" for i in range(1, 502)), "MAGIC 100%_done",
              "Magic 100XaDone", "Élan 猫", "élan ねこ", " cats 🐈\r\nand dogs\t ",
              " \u2003\t\n", "x" * (MAXIMUM + 1)]
    cases = (ORACLE / "catalog.out").read_text().splitlines()
    draft = bytes.fromhex(cases.pop()).decode()
    store, private = fixture(root, "rust", enumerate(bodies, 1))
    before = (store / "log.ktl").read_bytes()
    with editor(private, store) as send:
        send("keep π".encode() + SHIFT_LEFT, selected=("π",))
        original = image(private, store).read_bytes()
        send(PROMPTS)
        hits = 0
        for case in cases:
            query, ids = case.split("|")
            want = [bodies[int(i)-1].replace("\r", "�").replace("\n", " ").replace("\t", "�")
                    for i in ids.split()]
            page = send(CLEAR + query.encode(), 88, 55)
            if not want:
                assert "No matching prompts" in visible(page)
                continue
            assert f"1 of {len(want)} " in visible(page)
            actual = []
            for start in range(0, len(want), 50):
                if start:
                    page = send(PAGE_DOWN, 88, 55)
                assert f"{start+1} of {len(want)} " in visible(page)
                actual.extend(s[2:] for (_, y), (_, s) in page.items() if 3 <= y < 53)
            assert actual == want, (query, len(actual), actual[:3], want[:3])
            hits += len(actual)
        assert image(private, store).read_bytes() == original
        send(CLEAR + b"cats")
        assert "Prompt appended to draft" in visible(send(ENTER))
        assert saved(private, store)[62][-3:] == (len(draft.encode()), len(draft.encode()), draft)
    assert (store / "log.ktl").read_bytes() == before
    with editor(private, store) as send:
        assert "keep π" in visible(send())
        assert "No matching prompts" in visible(send(PROMPTS + b"keep"))
    print(f"terminal catalog: {len(cases)} Rust queries, {hits} ordered rows, exact append and recovery")


def browse(root):
    body = "first\n" + "wrapped 猫 " * 40 + "\n\nlast"
    store, private = fixture(root, "preview", [(5, body), (6, "newest")])
    with client(terminal.TASK, store) as read:
        assert "Saved prompts" not in visible(read(PROMPTS))
        assert "Saved prompts" not in visible(read(MENU))
    with editor(private, store) as send:
        send(b"left")
        send(TAB + b"right" + SHIFT_LEFT, selected=("t",))
        draft = image(private, store).read_bytes()
        assert "Saved prompts" in visible(send(MENU))
        assert "Thread 61" in visible(send(DOWN * 7 + ENTER))
        assert "newest" in visible(send(END + HOME + PAGE_DOWN + PAGE_UP))
        assert "2 of 2" in visible(send(DOWN))
        assert "Lines 1 to 2" in visible(send(RIGHT, 32, 7))
        assert "last" not in visible(send(PAGE_DOWN, 32, 7))
        assert "last" in visible(send(END, 50, 8))
        assert "Lines 1 to" in visible(send(HOME))
        assert "→ preview" in visible(send(LEFT))
        send(ESC)
        send(None, selected=("t",))
        assert image(private, store).read_bytes() == draft
        send(PROMPTS + DOWN + RIGHT)
        send(ESC)
        assert "2 of 2" in visible(send(None))
        assert "Resize" in visible(send(ENTER, 17, 5))
        send(ENTER)
        assert image(private, store).read_bytes() == draft
        send(ENTER)
        now = saved(private, store)
        assert now[62][-1] == "left" and now[61][-1] == "right" + body
    print("terminal catalog: viewer, menu, scroll, resize, cancellation and sibling selection")


def stale(root):
    for name, replacement in (("deleted", []), ("changed", [(7, "edited")]), ("moved", [(8, "chosen")])):
        store, private = fixture(root, name, [(7, "chosen")])
        with editor(private, store) as send:
            send(b"stay")
            original = image(private, store).read_bytes()
            send(PROMPTS + RIGHT)
            replace(store, "prompts", replacement)
            assert "Prompt changed. Draft kept" in visible(send(ENTER))
            assert "Prompt changed" in visible(send(ENTER))
            assert original == image(private, store).read_bytes()
            panel = visible(send(RELOAD))
            if replacement:
                assert replacement[0][1] in panel
                send(ENTER)
                assert saved(private, store)[62][-1] == "stay" + replacement[0][1]
            else:
                assert "No saved prompts yet" in panel
    store, private = fixture(root, "log", [])
    d.command(store, "message", 62, "sent", "user", data=b"original")
    message = next(row[0] for row in d.rows(store, "messages") if row[1] == 62)
    with editor(private, store) as send:
        assert "original" in visible(send(PROMPTS))
        d.command(store, "edit", message, 0, data=b"revised")
        assert "revised" in visible(send(RELOAD))
        log = (store / "log.ktl").read_bytes()
        assert "appended" in visible(send(ENTER))
        assert saved(private, store)[62][-1] == "revised"
        assert (store / "log.ktl").read_bytes() == log
    print("terminal catalog: deleted, changed and renumbered choices blocked, replayed message edits")


def boundaries(root):
    large = "z" * (MAXIMUM-3) + "猫"
    store, private = fixture(root, "bounds", [(1, large)])
    with editor(private, store) as send:
        send(b"a" + SHIFT_LEFT, selected=("a",))
        before = image(private, store).read_bytes()
        assert "Too long" in visible(send(PROMPTS))
        send(ENTER)
        send(ESC)
        send(None, selected=("a",))
        assert before == image(private, store).read_bytes()
        send(CLEAR + PROMPTS)
        page = send(BEGIN + b"z" * 509 + "猫".encode() + FINISH, 32, 8)
        assert "猫▏" in visible(page) and "1 of 1" in visible(page)
        assert "exceeds 512 bytes" in visible(send(b"x"))
        assert "exceeds 512 bytes" in visible(send(ENTER))
        assert "1 of 1" in visible(send(CLEAR + b"z" * 512))
        send(RIGHT)
        assert "猫" in visible(send(END))
        assert "appended" in visible(send(ENTER))
        assert saved(private, store)[62][-3:] == (MAXIMUM, MAXIMUM, large)
    with editor(private, store) as send:
        assert "猫" in visible(send())
    store, private = fixture(root, "controls", [(2, "abc\x1b[2J\x07\u202e猫\x13\nend")])
    with editor(private, store) as send:
        send(b"safe")
        original = image(private, store).read_bytes()
        send(PROMPTS + ENTER)
        send(ENTER + d.SEND)
        send(BEGIN + QUIT + d.SEND + ENTER + FINISH)
        for bad in (b"a\x00", b"\xff", b"\xed\xa0\x80", b"\xc1\x80"):
            panel = send(CLEAR + BEGIN + bad + FINISH)
            assert "Invalid search text" in visible(panel)
            assert "Invalid search text" in visible(send(ENTER))
        send(CLEAR + b"\x80")
        assert "Invalid search text" in visible(send(ENTER))
        send(CLEAR + b"\xc3")
        assert "Invalid search text" in visible(send(ENTER))
        send(CLEAR + b"\xe7")
        send(b"\x8c")
        assert "1 of 1" in visible(send(b"\xab"))
        assert "Find  ▏" in visible(send(BACK))
        send(BEGIN[:4])
        send(BEGIN[4:] + "猫".encode() + FINISH[:2])
        assert "Find  猫▏" in visible(send(FINISH[2:]))
        assert "abc�[2J��猫�" in visible(send(RIGHT))
        send(BEGIN + ENTER + QUIT + FINISH)
        assert image(private, store).read_bytes() == original
        send(ENTER)
        assert saved(private, store)[62][-1] == "safeabc\x1b[2J\x07\u202e猫\x13\nend"
    print("terminal catalog: 512-byte filter, exact 128 KiB append, overflow, controls and partial UTF-8")


def sessions(root):
    store, private = fixture(root, "sessions", [(1, " example result")])
    with window(d.CLI, *d.args(store, private, slot=1, child=HERE.parent / "provider/fixture.py")) as first:
        first.screen()
        first.screen(b"one")
        first.screen(PROMPTS, marker=b"Saved prompts")
        first.screen(BEGIN + b"EXAMPLE" + FINISH, marker=b"EXAMPLE")
        with window(d.CLI, "--edit", private, "--slot", "2", store) as second:
            second.screen()
            second.screen(b"two")
            second.screen(PROMPTS + RIGHT, marker=b"Lines 1")
            second.finish(128+signal.SIGTERM, sig=signal.SIGTERM)
        first.screen(ENTER + d.SEND, marker=b"Saved prompts")
        assert saved(private, store)[62][-1] == "one"
        first.screen(ENTER, marker=b"Prompt appended")
        first.finish(0, QUIT)
    assert saved(private, store, 1)[62][-1] == "one example result"
    assert saved(private, store, 2)[62][-1] == "two"
    no_tickets(store)
    print("terminal PTY: interrupted preview, separate slots, grouped Enter and Send, no launch")


def submission(root):
    store, private = fixture(root, "send", [])
    child = HERE.parent / "provider/fixture.py"
    with window(d.CLI, *d.args(store, private, 61, 62, child=child)) as w:
        w.screen()
        w.screen(d.paste(d.PROMPT) + d.SEND, marker=b"Sending in")
        frame = w.screen(PROMPTS, marker=b"Finish sends")
        assert "Saved prompts" not in visible(frame)
        w.screen(d.SEND, marker=b"Completed")
        w.finish(0, QUIT)
    sent, = d.rows(store, "prompts")
    assert sent[1].encode() == d.PROMPT
    turn, = d.rows(store, "reply_turns")
    assert turn[2] == 62
    d.command(store, "drafts", 3, "save", data=b"separate project draft")
    d.command(store, "compact")
    # The desktop's Sent prompts request goes through this same store command.
    page = d.command(store, "catalog", 0, data=b"PaIrEd")
    assert b"paired" in page and b"separate project draft" not in page
    log = (store / "log.ktl").read_bytes()
    with editor(private, store, 61) as send:
        assert "No matching" in visible(send(PROMPTS + b"separate"))
        assert "1 of 1" in visible(send(CLEAR))
        assert "appended" in visible(send(ENTER))
    assert saved(private, store)[61][-1].encode() == d.PROMPT
    assert d.command(store, "catalog", 0, data=b"PaIrEd") == page
    assert len(d.rows(store, "send_tickets")) == 1 and (store / "log.ktl").read_bytes() == log
    print("terminal catalog: sent turn, compaction, desktop page, project draft isolation and second conversation")


@contextmanager
def slot_worker(private, workspace):
    with subprocess.Popen([terminal.TASK.with_name("session"), private, workspace, "terminal", "1", "panes"],
                          stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL) as worker:
        try:
            yield worker
        finally:
            worker.stdin.close()
            worker.stdout.close()
            try:
                worker.wait(timeout=2)
            except subprocess.TimeoutExpired:
                worker.kill()


def acknowledgement(root):
    # Hold back just the session reply after it has safely recorded the
    # new draft. A writer may enter only when the renderer is done.
    for lose in (False, True):
        store, private = fixture(root, "ack-" + str(lose), [(9, "answer")])
        with ExitStack() as stack:
            workspace = d.command(store, "workspace-id").strip().decode("ascii")
            worker = stack.enter_context(slot_worker(private, workspace))
            tx, source = worker.stdin.fileno(), worker.stdout.fileno()
            reader, writer = os.pipe()
            stack.callback(os.close, reader)
            reply = stack.enter_context(os.fdopen(writer, "wb", buffering=0))
            extra = ["--edit", str(tx), str(reader), workspace]
            task = stack.enter_context(subprocess.Popen(
                [terminal.TASK, store, *extra], stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                pass_fds=(tx, reader), restore_signals=False))
            try:
                def relay(data):
                    expect(source, data)
                    assert reply.write(data) == len(data)

                def frame():
                    length, _ = unpack("<II", task.stdout.read(8))
                    assert 0 < length <= 4194304
                    return task.stdout.read(length)

                relay(b"reserved 1\n")
                relay(b"rows 0 0\n")
                task.stdin.write(pack("<III", 90, 14, 1) + PROMPTS)
                task.stdin.flush()
                assert b"Saved prompts" in frame()
                competing_writer(store, False)
                task.stdin.write(pack("<III", 90, 14, 1) + ENTER)
                task.stdin.flush()
                data = b"ok 1 1\n"
                expect(source, data)
                competing_writer(store, True)
                if lose:
                    reply.close()
                    assert b"Save unconfirmed" in frame()
                else:
                    assert reply.write(data) == len(data)
                    assert b"Prompt appended" in frame()
                competing_writer(store, False)
                task.stdin.close()
                assert task.wait(timeout=3) == 0
            finally:
                if task.poll() is None:
                    task.kill()
        with editor(private, store) as send:
            assert "answer" in visible(send())
        assert saved(private, store)[62][-1] == "answer"
    print("terminal catalog: writer excluded through acknowledgement, lost reply reopened once")


def cached_files(root):
    # The first 128 KiB agree in each pair. Keep size and mtime identical.
    pad = [(i, f"prior {i} " + "z"*193) for i in range(1, 801)]
    for where in ("table", "log"):
        store, private = fixture(root, "changed-" + where, [])
        path = store / ("prompts.ktb" if where == "table" else "log.ktl")
        prefix = (store / "log.ktl").read_bytes()

        def publish(word):
            items = [*pad, (801, word)]
            if where == "table":
                replace(store, "prompts", items)
            else:
                earlier = record([Put("prompts", 1, row) for row in pad])
                path.write_bytes(prefix + earlier + record([Put("prompts", 1, items[-1])]))

        publish("violet")
        old = path.read_bytes()
        state = path.stat()
        with editor(private, store) as send:
            send(b"stay")
            before = image(private, store).read_bytes()
            expected = send(PROMPTS)
            assert "violet" in visible(expected)
            for _ in range(3):
                assert send(RELOAD) == expected
            publish("orange")
            os.utime(path, ns=(state.st_atime_ns, state.st_mtime_ns))
            now = path.read_bytes()
            assert len(now) == len(old) > MAXIMUM and now[:MAXIMUM] == old[:MAXIMUM] and now != old
            assert "Prompt changed" in visible(send(ENTER))
            assert image(private, store).read_bytes() == before
            assert "orange" in visible(send(RELOAD))
            assert "appended" in visible(send(ENTER))
            assert saved(private, store)[62][-1] == "stayorange"
            send(PROMPTS)
            # Exercise both a shorter image and an extension at a frame boundary.
            if where == "table":
                replace(store, "prompts", [])
            else:
                path.write_bytes(prefix)
            assert "No saved prompts" in visible(send(RELOAD))
            publish("returned")
            assert "returned" in visible(send(RELOAD))
        competing_writer(store, False)
    print("terminal catalog: multi-block table and log changes, identical size and mtime, truncation and growth")


def replay(root):
    store, private = fixture(root, "replay", [(1, "base")])
    log = store / "log.ktl"
    with editor(private, store) as send:
        assert "base" in visible(send(PROMPTS))
        # Even a matching prefix is insufficient when a writer appended a frame.
        with log.open("ab") as sink:
            sink.write(record([Delete("prompts", (1,)), Put("prompts", 1, (3, "incoming"))]))
        assert "Prompt changed" in visible(send(ENTER))
        fresh = send(RELOAD)
        assert "incoming" in visible(fresh) and "base" not in visible(fresh)
        d.command(store, "compact")
        assert send(RELOAD) == fresh
        send(ESC)
        send(None)
        send(RELOAD)
        assert send(PROMPTS) == fresh
        with log.open("ab") as sink:
            sink.write(record([Put("prompts", 1, (4, "torn"))])[:-1])
        assert send(RELOAD) == fresh
        send(ENTER)
        assert saved(private, store)[62][-1] == "incoming"
    print("terminal catalog: appended changes, compaction, ordinary workspace reload and torn tail")


def isolation(root):
    store, private = fixture(root, "independent", [(2, "present")])
    with editor(private, store) as send:
        send(b"unsent")
        before = image(private, store).read_bytes()
        expected = send(PROMPTS)
        rows = decode((store / "threads.ktb").read_bytes()).rows
        replace(store, "threads", [(*r[:4], "Codex", *r[5:]) if r[0] == 62 else r for r in rows])
        assert send(RELOAD) == expected
        send(ESC)
        assert "Codex  /  62" in visible(send(None))
        assert image(private, store).read_bytes() == before
    for name in ("prompts.ktb", "sync-id"):
        path = store / name
        old = path.read_bytes()
        with terminal.launch(private, "1", [store]) as task:
            task.stdin.write(pack("<III", 90, 14, 1) + PROMPTS)
            task.stdin.flush()
            size, _ = unpack("<II", task.stdout.read(8))
            assert b"Saved prompts" in task.stdout.read(size)
            path.write_bytes(old[:-1] + bytes([old[-1] ^ 4]))
            task.stdin.write(pack("<III", 90, 14, 1) + ENTER)
            task.stdin.flush()
            assert task.wait(timeout=4) != 0 and not task.stdout.read()
        path.write_bytes(old)
        assert image(private, store).read_bytes() == before
        competing_writer(store, False)
    print("terminal catalog: unrelated thread changes refreshed, bad checksum and workspace replacement refused")


def measure(root):
    for count in (50, 5000):
        store, private = fixture(root, "measure-" + str(count),
                                 [(i, f"saved item {i} " + "x" * 180) for i in range(1, count+1)])
        timings = []
        with editor(private, store) as send:
            send()
            for _ in range(23):
                start = perf_counter_ns()
                opening = send(PROMPTS)
                middle = perf_counter_ns()
                filtered = send(b"missing")
                end = perf_counter_ns()
                assert f"1 of {min(count, 500)} " in visible(opening)
                assert "No matching prompts" in visible(filtered)
                timings.append((middle-start, end-middle))
                send(ESC)
                send(None)
        print(count, "prompts, median ms for 20 opens and misses",
              *(f"{median(samples)/1e6:.3f}" for samples in zip(*timings[3:])))


def paired(root, previous):
    current = terminal.TASK
    for count in (50, 5000):
        store, private = fixture(root, "pairs-" + str(count),
                                 [(i, f"saved item {i} " + "x" * 180) for i in range(1, count+1)])
        times = {previous: [], current: []}
        for i in range(23):
            frames = []
            for exe in ((previous, current) if i % 2 == 0 else (current, previous)):
                terminal.TASK = exe
                with editor(private, store) as send:
                    send()
                    start = perf_counter_ns()
                    opened = send(PROMPTS)
                    cold = perf_counter_ns()-start
                    send(ESC)
                    send(None)
                    start = perf_counter_ns()
                    reopened = send(PROMPTS)
                    warm = perf_counter_ns()-start
                    assert opened == reopened and f"1 of {min(count, 500)} " in visible(opened)
                    frames.append(opened)
                    if i >= 3:
                        times[exe].append((cold, warm))
            assert frames[0] == frames[1]
        for exe, samples in times.items():
            print(count, "prompts,", "previous" if exe == previous else "current",
                  "median ms for 20 first opens and reopens",
                  *(f"{median(part)/1e6:.3f}" for part in zip(*samples)))
    terminal.TASK = current


def main(root):
    d.BIN = root / ".build"
    terminal.TASK = d.BIN / "terminal"
    root = root / "catalog-cases"
    root.mkdir()
    if len(sys.argv) == 4 and sys.argv[2] == "--measure-reopens":
        return paired(root, Path(sys.argv[3]).absolute())
    if sys.argv[2:] == ["--measure"]:
        return measure(root)
    setup_cli(root)
    captures(root)
    browse(root)
    stale(root)
    cached_files(root)
    replay(root)
    isolation(root)
    boundaries(root)
    sessions(root)
    submission(root)
    acknowledgement(root)


if __name__ == "__main__":
    main(Path(sys.argv[1]).absolute())
