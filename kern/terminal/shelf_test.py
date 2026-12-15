"""Explicit project drafts through the compiled terminal and native store."""
from pathlib import Path
from statistics import median
from struct import unpack_from
import re
import subprocess
import sys
from time import perf_counter_ns

import delivery_test as d
from catalog_test import visible
from compare import B, DOWN, END, HERE, PAGE_DOWN, PAGE_UP, QUIT, RIGHT, STORE, TAB, synthetic
from editor_test import ALL, CLEAR, SHIFT_LEFT, editor, identity, image, saved, terminal
from forms.log import MAGIC, read, record
from forms.table import parse
from launch_test import ENTER, ESC, RELOAD, replace
from providers_test import MENU, no_tickets, setup_cli
from pty_test import window

DRAFTS = B + b"d"
SAVE, EDIT, COPY, REMOVE, UNDO, FORGET = b"\x13", b"\x05", b"\x10", b"\x04", b"\x1a", b"\x06"
TEXT = "  Café 雪\ne\u0301 🥝  "
LIMIT = 131072


def has(screen, marker):
    text = visible(screen)
    assert marker in text, (marker, text[:280], text[-150:])
    return text


def live(store, project=3):
    return {key: text for _, owner, key, text in d.rows(store, "project_drafts")
            if owner == project and text is not None}


def change(store, verb, *args, text=""):
    return d.command(store, "drafts", 3, verb, *args, data=text.encode())


def accepted(send, key, prompt, result):
    has(send(key), prompt)
    return has(send(ENTER), result)


def save_and_reopen(root):
    store, private = d.fixture(root, "shelf-reuse")
    original = {t: d.command(store, "table", t, 1) for t in ("messages", "prompts", "attachments")}
    with editor(private, store) as send:
        send(TAB + b"first private" + TAB)
        send(d.paste(TEXT.encode()))
        before = image(private, store).read_bytes()
        has(send(MENU), "Project drafts")
        has(send(DOWN*9 + ENTER), "No drafts here")
        send(d.paste(SAVE + ENTER + QUIT))
        send(SAVE + ENTER)
        assert not live(store)
        has(send(SAVE), "Save a copy")
        send(ENTER*2)
        send(d.paste(ENTER))
        send(ENTER, 56, 9)
        assert not live(store)
        send(ESC)
        has(send(None), "Project drafts")
        accepted(send, SAVE, "Text only", "Saved to project")
        accepted(send, SAVE, "Save a copy", "Saved to project")
        assert list(live(store).values()) == [TEXT]
        assert before == image(private, store).read_bytes()
    d.command(store, "compact")
    with editor(private, store) as send:
        has(send(), "Café")
        send(CLEAR + "left 🥝".encode())
        send(SHIFT_LEFT, selected=("🥝",))
        before = saved(private, store)
        has(send(DRAFTS), "Café")
        has(send(RIGHT), "Preview")
        send(ESC)
        has(send(None), "Project drafts")
        assert saved(private, store) == before
        has(send(ENTER), "Project draft inserted")
        assert saved(private, store)[62][-1] == "left " + TEXT
        assert saved(private, store)[61][-1] == "first private"
    assert live(store) and original == {t: d.command(store, "table", t, 1) for t in original}
    no_tickets(store)
    print("shelf: explicit save, duplicate, menu, restart and directed grapheme replacement")


def mutations(root):
    store, private = d.fixture(root, "shelf-edit")
    change(store, "save", text="earlier")
    with editor(private, store) as send:
        send(b"private")
        before = image(private, store).read_bytes()
        has(send(DRAFTS), "earlier")
        has(send(EDIT), "Edit draft")
        send(ALL + b"change" + b"\n" + "π".encode())
        send(ESC)
        has(send(None), "Discard unsaved")
        send(ESC)
        has(send(None), "Edit draft")
        send(d.paste(b"\xff"))
        has(send(SAVE), "Invalid input")
        send(b"!")
        accepted(send, SAVE, "Replace this", "Draft updated")
        assert list(live(store).values()) == ["change\nπ!"]
        accepted(send, UNDO, "Undo last edit", "Draft restored")
        assert list(live(store).values()) == ["earlier"]
        accepted(send, REMOVE, "Remove this", "Removed.")
        assert not live(store)
        accepted(send, UNDO, "Restore the last", "Draft restored")
        accepted(send, REMOVE, "Remove this", "Removed.")
        accepted(send, FORGET, "Forget the local", "Undo copy forgotten")
        has(send(UNDO), "No drafts here")
        assert not live(store) and not d.rows(store, "draft_undo")
        assert before == image(private, store).read_bytes()
    no_tickets(store)
    print("shelf: separate editor, cancelled discard, invalid paste, remove, undo and forget")


def stale(root):
    store, private = d.fixture(root, "shelf-stale")
    change(store, "save", text="first version")
    with editor(private, store) as send:
        send(b"private")
        before = image(private, store).read_bytes()
        has(send(DRAFTS), "first version")
        has(send(EDIT), "Edit draft")
        send(ALL + b"local copy")
        change(store, "edit", next(iter(live(store))), text="remote replacement")
        accepted(send, SAVE, "Replace this", "Save unconfirmed")
        assert list(live(store).values()) == ["remote replacement"]
        accepted(send, COPY, "Save a copy", "Saved to project")
        assert set(live(store).values()) == {"remote replacement", "local copy"}
        has(send(REMOVE), "Remove this")
        change(store, "remove", next(k for k, v in live(store).items() if v == "local copy"))
        has(send(ENTER), "Change unconfirmed")
        has(send(ENTER), "Change unconfirmed")
        has(send(RELOAD), "remote replacement")
        has(send(UNDO), "Restore the last")
        change(store, "edit", next(iter(live(store))), text="third version")
        has(send(ENTER), "Change unconfirmed")
        assert list(live(store).values()) == ["third version"]
        assert before == image(private, store).read_bytes()
    no_tickets(store)
    print("shelf: stale edit preserved as copy, retired insertion, competing discard and changed undo refused")


def captured_page(data, names):
    count, undo = unpack_from("<II", data)
    more, width = unpack_from("<II", data, 40)
    assert more == 0 and width > 0
    at, rows = 48 + width, []
    for _ in range(count):
        seq, key, n, parallel = unpack_from("<Q32sII", data, at)
        at += 48
        rows.append((seq, names[key.decode()], data[at:at+n].decode(), parallel))
        at += n
    assert at == len(data)
    recovery = ((names[data[8:40].decode()], undo-1),) if undo else ()
    return tuple(rows), recovery


def reference(root):
    store = synthetic(root, "shelf-rust")
    seed = read((STORE / "drafts.ktl").read_bytes()).transactions[0]
    (store / "log.ktl").write_bytes(MAGIC + record(seed))
    uid = d.command(store, "workspace-id").decode().strip()
    answers = iter(re.findall(r"table \w+ \{\n(.*?)\n\}\n", (STORE / "drafts.out").read_text(), re.S))
    names, original = {}, {}
    def versions():
        for seq, _, key, text in d.rows(store, "project_drafts"):
            alias = names.setdefault(key, f"{seq:032x}")
            original.setdefault(alias, (key, seq, (text or "retired").encode()))
        assert len(original) == len(names)
    def invoke(owner, op, seq=0, key="-", new=b"", old=b""):
        cmd = [d.BIN/"rewind", store, "shelf", "3" if owner == "2" else "1", owner, uid,
               str(op), str(seq), key, str(len(new)), str(len(old))]
        return subprocess.run(cmd, input=new+old, capture_output=True, timeout=5)
    versions()
    pages = errors = mismatched_scope = changed = 0
    for line in (STORE / "drafts.txt").read_text().splitlines():
        command, body, result, writes = line.split("\t")
        _, owner, verb, *target = command.split()
        op = ("list", "save", "edit", "remove", "undo", "forget").index(verb)
        key, seq, old = "-", 0, b""
        if op == 0:
            seq = int(target[0])
        elif op >= 2:
            key, saved_seq, saved_text = original[target[0]]
            if op in (2, 3):
                seq, old = saved_seq, saved_text
        log = store / "log.ktl"
        before = log.read_bytes()
        p = invoke(owner, op, seq, key, bytes.fromhex(body), old)
        after = log.read_bytes()
        if result != "ok":
            assert p.returncode == 2 and p.stderr and not p.stdout and after == before, command
            errors += 1
            continue
        expected = (parse(next(answers)).rows, parse(next(answers)).rows)
        if owner == "9999":
            # Rust allows an empty page without a project. A terminal selection
            # must still belong to an existing thread and project.
            assert expected == ((), ()) and p.returncode == 2 and not p.stdout and after == before
            mismatched_scope += 1
            continue
        assert p.returncode == 0 and not p.stderr, (command, p.stderr)
        if writes == "1":
            assert after.startswith(before) and len(read(MAGIC + after[len(before):]).transactions) == 1
            changed += 1
        else:
            assert before == after
        if op:
            assert p.stdout == bytes([op])
            versions()
            p = invoke(owner, 0)
            assert not p.returncode and not p.stderr
        assert captured_page(p.stdout, names) == expected, command
        pages += 1
    assert next(answers, None) is None and (pages, errors, mismatched_scope, changed) == (22, 18, 1, 17)
    print("shelf: 22 Rust pages, 17 commits, 18 rejections and missing project refusal")


def pages(root):
    store, private = d.fixture(root, "shelf-pages")
    for i in range(18):
        change(store, "save", text=f"entry {i:02}")
    large = ("a"*(LIMIT-4) + "🥝").encode()
    change(store, "save", text=large.decode())
    with editor(private, store) as send:
        send(b"keep")
        page = has(send(DRAFTS, 56, 9), "PgDn older")
        assert "entry 17" in page
        has(send(ENTER, 56, 9), "Too long to insert")
        has(send(END, 56, 9), "entry 03")
        has(send(PAGE_DOWN, 56, 9), "entry 02")
        has(send(END, 56, 9), "entry 00")
        has(send(PAGE_UP), "entry 17")
        has(send(EDIT), "Editing separately")
        has(send(b"!"), "Over 128 KiB")
        has(send(SAVE), "Over 128 KiB")
        send(ESC)
        has(send(None), "Project drafts")
        send(ESC)
        send(None)
        send(ALL, selected=("keep",))
        send(DRAFTS)
        has(send(ENTER), "Project draft inserted")
        assert saved(private, store)[62][-1].encode() == large
        send(DRAFTS)
        has(send(EDIT), "Editing separately")
        send(ALL + b"x")
        has(send(SAVE), "Enter confirm")
        has(send(ENTER), "Draft updated")
        assert "x" in live(store).values()
        send(EDIT)
        send(CLEAR + b" \t")
        has(send(SAVE), "Enter some text")
        send(ALL + b"y")
        send(SAVE)
        has(send(ENTER), "Draft updated")
        send(EDIT)
        send(CLEAR)
        for at in range(0, len(large), 4096):
            send(large[at:at+4096])
        has(send(SAVE), "review the rest")
        has(send(ENTER), "review the rest")
        has(send(END), "Enter confirm")
        has(send(ENTER), "Draft updated")
        assert large.decode() in live(store).values()
    no_tickets(store)
    print("shelf: 19 versions, narrow pagination, 128 KiB limit, replacement and last-page review")


def scope_checks(root):
    store, private = d.fixture(root, "shelf-scope")
    with editor(private, store) as send:
        send(b"never published")
    workspace = identity(store)
    base = [d.BIN/"rewind", store, "shelf", "62", "3", workspace]
    change(store, "save", text="exact")
    answer = subprocess.run([*base, "0", "0", "-", "0", "0"], capture_output=True,
                            check=True, timeout=5).stdout
    count, undo = unpack_from("<II", answer)
    more, width = unpack_from("<II", answer, 40)
    seq, key, size, parallel = unpack_from("<Q32sII", answer, 48+width)
    assert (count, undo, more, size, parallel) == (1, 0, 0, 5, 0)
    assert answer[48:48+width] == b"Example" and answer[96+width:] == b"exact"
    before = (store/"log.ktl").read_bytes()
    def reject(*args, data=b"", scope=base):
        p = subprocess.run([*scope, *map(str, args)], input=data, capture_output=True, timeout=5)
        assert p.returncode == 2 and not p.stdout and p.stderr, (args, p)
        assert (store/"log.ktl").read_bytes() == before
    for idx, bad in ((3, "999"), (4, "2"), (5, "x"*32)):
        wrong = list(base)
        wrong[idx] = bad
        reject(1, 0, "-", 4, 0, data=b"copy", scope=wrong)
    for old in (b"exact!", b"EXACT", b"exac"):
        reject(2, seq, key.decode(), 3, 5, data=b"new"+old)
        reject(3, seq, key.decode(), 0, 5, data=old)
        reject(6, seq, key.decode(), 0, 5, data=old)
    reject(6, seq+1, key.decode(), 0, 5, data=b"exact")
    reject(1, 0, "-", 1, 0, data=b"\0")
    reject(1, 0, "-", 1, 0, data=b"\xff")
    reject(1, 0, "-", LIMIT+1, 0)
    reject(3, seq, key.decode(), 0, 0)
    reject(7, 0, "-", 0, 0)
    assert list(live(store).values()) == ["exact"]
    no_tickets(store)
    print("shelf: refused wrong scope, version, original bytes, invalid UTF-8 and malformed packets")


def isolation(root):
    store, private = d.fixture(root, "shelf-private")
    source = root / "shelf-private-project" / "sample.txt"
    source.write_bytes(b"PRIVATE FILE")
    with window(d.CLI, *d.args(store, private, child=HERE.parent/"provider/fixture.py")) as w:
        w.screen()
        w.screen(b"never sent" + SAVE, marker=b"Sending in")
        w.screen(DRAFTS, marker=b"Finish sends")
        w.screen(d.STOP, marker=b"Cancelled")
        w.screen(b"\x06", marker=b"Attach file")
        w.screen(d.paste(source.name.encode()), marker=b"Enter attach")
        w.screen(ENTER, marker=b"File attached")
        w.screen(ESC, marker=b"^F Attached")
        path, = private.glob("*.files.62.ktb")
        raw = path.read_bytes()
        w.screen(DRAFTS, marker=b"Project drafts")
        w.screen(SAVE, marker=b"Text only")
        w.screen(ENTER, marker=b"Saved to project")
        w.screen(EDIT, marker=b"Edit draft")
        w.screen(b"unsaved", marker=b"unsaved")
        w.screen(QUIT, marker=b"Discard unsaved changes and quit")
        w.screen(ESC, marker=b"^P save copy")
        w.screen(QUIT, marker=b"Discard unsaved changes and quit")
        w.finish(0, ENTER)
    assert path.read_bytes() == raw and saved(private, store)[62][-1] == "never sent"
    assert list(live(store).values()) == ["never sent"]
    assert source.read_bytes() not in (store/"log.ktl").read_bytes()
    no_tickets(store)
    print("shelf: countdown stays separate, explicit text only save, editor exit and private attachments")


def acknowledgement(root):
    # Keep the real transaction. Interrupt only the reply coming back
    # from the native helper, then reopen with the unmodified reader.
    store, private = d.fixture(root, "shelf-lost")
    tools = root / "interrupt"
    tools.mkdir()
    for name in ("store", "session", "terminal"):
        (tools / name).symlink_to(d.BIN / name)
    helper = tools / "rewind"
    helper.write_text(f"""#!/usr/bin/python3 -I
import os, subprocess, sys
from pathlib import Path
args = sys.argv[1:]
assert args[1] == "shelf"
result = subprocess.run([{str(d.BIN / 'rewind')!r}, *args], stdout=subprocess.PIPE, check=True)
if args[5] == "1":
    os._exit(72)
reply = result.stdout
if Path(__file__).with_name("truncate").exists():
    reply = reply[:-1]
sys.stdout.buffer.write(reply)
""")
    helper.chmod(0o700)
    terminal.TASK = tools / "terminal"
    try:
        with editor(private, store) as send:
            send(b"copy once")
            before = image(private, store).read_bytes()
            send(DRAFTS)
            accepted(send, SAVE, "Save a copy", "Change unconfirmed")
            assert list(live(store).values()) == ["copy once"]
            previous = (store / "log.ktl").read_bytes()
            has(send(RELOAD), "copy once")
            (tools / "truncate").touch()
            has(send(RELOAD), "Project drafts unavailable")
            has(send(ENTER), "Project drafts unavailable")
            assert before == image(private, store).read_bytes()
    finally:
        terminal.TASK = d.BIN / "terminal"
    with editor(private, store) as send:
        has(send(DRAFTS), "copy once")
        accepted(send, SAVE, "Save a copy", "Saved to project")
    assert (store / "log.ktl").read_bytes() == previous
    assert list(live(store).values()) == ["copy once"]
    no_tickets(store)
    print("shelf: lost acknowledgement, truncated list, private recovery and duplicate suppression")


def paired(root, sync):
    # Both owners explicitly approve just Alpha. Project 4 has the
    # same name too, but its drafts are outside this exchange.
    def project(label):
        store, private = d.fixture(root, label)
        store.chmod(0o700)
        p = next(r for r in d.rows(store, "projects") if r[0] == 3)
        replace(store, "projects", [(3, "Alpha", *p[2:]), (4, "Beta", *p[2:])])
        d.command(store, "drafts", 4, "save", data=(label + " excluded").encode())
        with editor(private, store) as send:
            send((label + " private").encode())
            page = has(send(DRAFTS), "Alpha")
            assert "excluded" not in page and "No drafts here" in page
        for file in store.iterdir():
            if file.is_file():
                file.chmod(0o600)
        return store, private

    left, lp = project("left")
    right, rp = project("right")
    pin = root / "trusted"
    pin.mkdir(mode=0o700)
    keys = (HERE.parent / "sync/reference/keys.kn").read_text()
    digest = dict(parse(keys.split("{", 1)[1].split("}", 1)[0]).rows)["Alpha"]
    scope = b"DSP1\x01\0\0\0" + digest.encode()

    def call(directory, *args, data=b""):
        p = subprocess.run([sync, directory, *map(str, args)], input=data, timeout=10,
                           capture_output=True)
        assert p.returncode == 0 and not p.stderr, (args, p.stderr)
        assert b" private" not in p.stdout and b" excluded" not in p.stdout
        return p.stdout

    ids = identity(left), identity(right)
    position, = parse(call(left, "approve", right, *ids, data=scope).decode()).rows
    call(pin, "pin", left, right, *ids, *position[:2], "confirm", data=scope)

    def exchange():
        status, = parse(call(pin, "exchange", left, right).decode()).rows
        assert status[:2] == ids and status[-1] == "complete"
        assert live(left) == live(right)
        assert list(live(left, 4).values()) == ["left excluded"]
        assert list(live(right, 4).values()) == ["right excluded"]

    return left, lp, right, rp, exchange


def peers(root, sync):
    left, lp, right, rp, exchange = paired(root, sync)
    pin = root / "trusted"
    with editor(lp, left) as send:
        send(CLEAR + d.paste(TEXT.encode()))
        send(DRAFTS)
        accepted(send, SAVE, "Save a copy", "Saved to project")
        send(ESC)
        send(None)
        send(CLEAR + b"left private")
    exchange()
    assert list(live(right).values()) == [TEXT]
    with editor(lp, left) as send:
        send(DRAFTS)
        send(EDIT)
        send(ALL + b"unpublished edit")
    exchange()
    assert list(live(right).values()) == [TEXT]
    assert all(b"unpublished edit" not in p.read_bytes()
               for directory in (left, right, pin) for p in directory.rglob("*") if p.is_file())
    with editor(lp, left) as send:
        has(send(DRAFTS), "unpublished edit")
        send(ESC)
        has(send(None), "Discard unsaved")
        has(send(ENTER), "Project drafts")
    for store, private, label in ((left, lp, "left"), (right, rp, "right")):
        with editor(private, store) as send:
            has(send(DRAFTS), "Café")
            has(send(EDIT), "Edit draft")
            send(ALL + label.encode() + b" version")
            accepted(send, SAVE, "Replace this", "Draft updated")
    exchange()
    assert set(live(right).values()) == {"left version", "right version"}
    with editor(rp, right) as send:
        page = has(send(DRAFTS), "Parallel edit")
        assert page.count("Parallel edit") == 2
        if "left version" not in next(line for line in page.splitlines() if line.startswith("> ")):
            has(send(DOWN), "left version")
        accepted(send, REMOVE, "Remove this", "Removed.")
    exchange()
    assert list(live(left).values()) == ["right version"]
    with editor(rp, right) as send:
        has(send(DRAFTS), "undo removal")
        accepted(send, UNDO, "Restore the last", "Draft restored")
    exchange()
    assert set(live(left).values()) == {"left version", "right version"}
    for store, private, label in ((left, lp, "left"), (right, rp, "right")):
        d.command(store, "compact")
        assert saved(private, store)[62][-1] == label + " private"
        no_tickets(store)
    exchange()
    print("shelf: two offline edits, parallel rows, removal, undo, compaction and pinned reconnect")


def measure(root):
    for size in (40, 4096, LIMIT):
        store, private = d.fixture(root, "measure-" + str(size))
        for i in range(16):
            change(store, "save", text=f"{i:02} " + "x"*(size-3))
        d.command(store, "compact")
        samples = [], []
        with editor(private, store) as send:
            send(DRAFTS)
            for i in range(17):
                start = perf_counter_ns()
                first = send(RELOAD, 96, 24)
                loaded = perf_counter_ns()
                second = send(DOWN, 96, 24)
                moved = perf_counter_ns()
                has(first, "> 16   15 ")
                has(second, "> 15   14 ")
                if i >= 2:
                    samples[0].append((loaded-start)/1e6)
                    samples[1].append((moved-loaded)/1e6)
        print(size, "bytes each, reload and Down ms", *(round(median(s), 4) for s in samples))


def main(work):
    d.BIN = work / ".build"
    terminal.TASK = d.BIN / "terminal"
    root = work / "shelf-test"
    root.mkdir()
    setup_cli(root)
    if sys.argv[2:] == ["--measure"]:
        return measure(root)
    if len(sys.argv) > 2:
        if len(sys.argv) != 4 or sys.argv[2] != "--sync":
            raise SystemExit("expected --measure or --sync EXECUTABLE")
        peers(root, Path(sys.argv[3]).absolute())
    reference(root)
    acknowledgement(root)
    pages(root)
    scope_checks(root)
    isolation(root)
    save_and_reopen(root)
    mutations(root)
    stale(root)


if __name__ == "__main__":
    main(Path(sys.argv[1]).absolute())
