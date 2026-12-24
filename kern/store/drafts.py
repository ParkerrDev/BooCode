"""Compare explicit saves, immutable replacements and local undo with Rust."""
from contextlib import ExitStack
import fcntl
import json
import os
from pathlib import Path
import re
import signal
import subprocess
import tempfile
import time

from compact import ORIGINAL, compact, fixture, verify_images
from freeze_drafts import NAMES, normalize, page_ids
from recovery import instrument, pause, process, refused
from replay import HERE, KERN, MAGIC, STORE, Put, apply, decode, read, record, run
from writes import REF, image, tables


KEYS = dict.fromkeys(NAMES, 1)
EMPTY = {n: decode(ORIGINAL[n]) for n in NAMES}
SETUP, *CHANGES = read((REF / "drafts.ktl").read_bytes()).transactions
START = MAGIC + record(SETUP)
STALE = b"Draft changed elsewhere. Save a copy to keep this text.\n"
EXPIRED = b"Undo expired. Reopen project drafts.\n"


TITLE = 'Café "quoted" \\ 例'
SHELF = b"table shelf {\nproject older more title\n"


def shelf_header(project, older, more, title=TITLE):
    quoted = json.dumps(title, ensure_ascii=False)
    return SHELF + f"{project} {int(older)} {int(more)} {quoted}\n}}\n".encode()


def calls(work, retire, desktop=False):
    store = fixture(work, f"drafts-{retire}-{desktop}", START)
    expected = actual = apply(EMPTY, [SETUP], KEYS)
    names = {}
    earliest = int(time.time()) - 1
    normalize(actual, names, earliest, int(time.time()))
    count = 0
    pages = []
    for line in (REF / "drafts.txt").read_text().splitlines():
        command, body, answer, changed = line.split("\t")
        aliases = {v: k for k, v in names.items()}
        args = [aliases.get(a, a) for a in command.split()]
        before = image(store)
        data = bytes.fromhex(body)
        if desktop:
            args[0] = "draft-page"
            data += b"\0" + TITLE.encode()
        p = run(store, *args, data=data)
        after = image(store)
        if answer != "ok":
            assert (p.returncode, p.stdout, p.stderr) == (2, b"", (answer + "\n").encode()), (command, p)
            assert after == before
            continue
        assert p.returncode == 0 and not p.stderr, (command, p)
        if changed == "1":
            assert after.startswith(before)
            log = read(MAGIC + after[len(before):])
            assert len(log.transactions) == 1 and not log.torn, command
            actual = apply(actual, log.transactions, KEYS)
            expected = apply(expected, [CHANGES[count]], KEYS)
            count += 1
        else:
            assert after == before, command
        normal = normalize(actual, names, earliest, int(time.time()) + 1)
        assert normal == expected, (command, normal, expected)
        page = p.stdout
        if desktop:
            older = args[2] == "list" and int(args[3]) > 0
            header = shelf_header(args[1], older, len(ids(page)) == 16)
            assert page.startswith(header), (args, page[:96])
            page = page[len(header):]
        pages.append(page_ids(page.decode(), names))
        tables(store, actual)
        if retire:
            compact(store)
            verify_images(store, actual)
    assert count == len(CHANGES)
    assert "".join(pages) == (REF / "drafts.out").read_text()
    compact(store)
    verify_images(store, actual)


def invoke(store, op="list", *args, data=None, error=None):
    before = image(store)
    p = run(store, "drafts", "1", op, *args, data=data)
    if error is None:
        assert p.returncode == 0 and not p.stderr, p
    else:
        assert p.returncode == 2 and not p.stdout and error in p.stderr, p
        assert image(store) == before
    return p.stdout


def ids(page):
    return re.findall(rb'^\d+ "([a-f0-9]{32})" ', page, re.M)


def desktop_limits(work):
    def page(store, cursor=0, title=TITLE):
        p = run(store, "draft-page", "1", "list", str(cursor), data=b"\0"+title.encode())
        assert not p.returncode and not p.stderr, p.stderr
        return p.stdout

    store = fixture(work, "desktop", None)
    for i in range(17):
        raw = invoke(store, "save", data=str(i).encode())
        assert page(store) == shelf_header(1, False, i >= 15) + raw
    assert page(store, 2) == shelf_header(1, True, False) + invoke(store, "list", "2")
    title = "😀"*96
    assert page(store, title=title) == shelf_header(1, False, True, title) + raw
    before = image(store)
    for frame in (b"missing", b"x\0\xff", b"x\0a\0b", b"x\0"+b"a"*97,
                  b"x\0"+title.encode()+b"a", b"a"*131073+b"\0"):
        p = run(store, "draft-page", "1", "save", data=frame)
        assert p.returncode == 2 and not p.stdout and image(store) == before

    for delta in (-1, 0, 1):
        store = fixture(work, f"boundary-{delta}", None)
        # Each single-digit sequence and its ID, quotes and LF cost 42 bytes.
        for i in range(3):
            raw = invoke(store, "save", data=bytes([97+i])*(131072-42+(delta+1 if i == 0 else 0)))
        prefix, rows = raw.split(b"seq id body parallel\n")
        body, undo = rows.split(b"}\ntable undo {\n")
        assert len(body)-1 == 393216+delta, len(body)
        if delta > 0:
            body = b"".join(body.splitlines(keepends=True)[:2])
        expected = prefix+b"seq id body parallel\n"+body+b"}\ntable undo {\n"+undo
        assert page(store) == shelf_header(1, False, delta > 0)+expected
    invoke(store, "save", data=b"\x01"*131072)
    large = page(store)
    assert large.startswith(shelf_header(1, False, True)) and len(ids(large)) == 1
    assert large.count(b"\\u0001") == 131072

    # The first escaped row alone exceeds the page limit. Discard a
    # different save and undo it without disclosing its body in between.
    hidden = b"private undo text"
    target = ids(invoke(store, "save", data=hidden))[0]
    frame = b"\0" + TITLE.encode()
    removed = run(store, "draft-page", "1", "discard", target, data=frame)
    assert not removed.returncode and not removed.stderr
    assert removed.stdout == page(store) == large[:-2] + b'"' + target + b'" 0\n}\n'
    assert hidden not in removed.stdout
    restored = run(store, "draft-page", "1", "undo", target, data=frame)
    assert not restored.returncode and not restored.stderr
    assert restored.stdout == page(store) and restored.stdout.startswith(shelf_header(1, False, True))
    assert hidden in restored.stdout and target not in restored.stdout
    assert len(ids(restored.stdout)) == 1 and restored.stdout.endswith(b"table undo {\nid edit\n}\n")


def limits(work):
    store = fixture(work, "limits", None)
    for i in range(19):
        page = invoke(store, "save", data=f"item {i}".encode())
    assert len(ids(page)) == 16 and b"item 18" in page and b'"item 2"' not in page
    assert len(ids(invoke(store, "list", "4"))) == 3
    assert run(store, "drafts", "1").stdout == page
    for invalid in ("", "1", "x" * 32, "0" * 33, "../file", "a" * 100):
        invoke(store, "discard", invalid, error=STALE)
        invoke(store, "undo", invalid, error=EXPIRED)
    invoke(store, "remove", "F" * 32, error=STALE)
    for data in (b"\xff", b"\0x", b"x" * 131073):
        invoke(store, "save", data=data, error=b"Enter between")
    with process(STORE, store, "drafts", "1", "save") as child:
        before = image(store)
        # Leave the pipe open at the first excess byte.
        data = memoryview(b"a" * 131073)
        while data:
            data = data[child.stdin.write(data):]
        assert child.wait(timeout=10) == 2 and image(store) == before
    large = b"x" * 131072
    for i in range(9):
        page = invoke(store, "save", data=bytes([65 + i]) + large[1:])
    assert len(page) > 1048576 and len(ids(page)) == 16
    compact(store)
    assert invoke(store) == page
    assert (store / "prompts.ktb").read_bytes() == ORIGINAL["prompts"]


def expiry(work):
    store = fixture(work, "expiry", None)
    original = ids(invoke(store, "save", data=b"private undo text"))[0]
    page = invoke(store, "discard", original)
    assert original in page and b"private undo text" not in page
    state = apply(EMPTY, read(image(store)).transactions, KEYS)
    row, = state["draft_undo"].rows
    assert abs(row[-1] - 600 - int(time.time())) <= 2
    expired = Put("draft_undo", 1, (*row[:-1], int(time.time()) - 1))
    (store / "log.ktl").write_bytes(image(store) + record([expired]))
    invoke(store, "undo", original, error=EXPIRED)
    assert original not in invoke(store)
    compact(store)
    assert decode((store / "draft_undo.ktb").read_bytes()) == EMPTY["draft_undo"]
    invoke(store, "undo", original, error=EXPIRED)
    assert not list(store.glob(".draft-clock.*"))


def interruptions(work):
    store = fixture(work, "cuts", START)
    original = invoke(store)
    target = ids(original)[0]
    changed = invoke(store, "edit", target, data=b"retained")
    assert target in changed and len(ids(changed)) == 2
    committed = image(store)
    path = store / "log.ktl"
    for size in range(len(START), len(committed)):
        path.write_bytes(committed[:size])
        assert invoke(store) == original, size
    invoke(store, "edit", target, data=b" ", error=b"Enter between")
    retry = invoke(store, "edit", target, data=b"retained")
    assert ids(retry)[0] != ids(changed)[0]
    assert len(read(image(store)).transactions) == 2
    tool = instrument(work)
    expected = apply(EMPTY, read(committed).transactions, KEYS)
    for step in range(16):
        copy = fixture(work, f"stop-{step}", committed)
        with process(tool, copy, "compact") as child:
            pause(child, step)
            child.kill()
            assert child.wait(timeout=10) == -signal.SIGKILL
        assert invoke(copy) == changed
        compact(copy)
        verify_images(copy, expected)
        restored = invoke(copy, "undo", target)
        assert b"Mac" in restored and target not in restored and b"retained" not in restored
    path.write_bytes(START + record([Put("project_drafts", 1, (4, 1, "../unsafe", "text"))]))
    refused(store, b"invalid draft id")


def unsafe_ids(work):
    store = fixture(work, "bad-ids", START)
    for change, reason in (
        (Put("project_drafts", 1, (4, 2, f"{2:032x}", "another")), b"duplicate draft id"),
        (Put("draft_families", 1, (3, "a"*32, "b"*32)), b"invalid draft family"),
        (Put("draft_undo", 1, (1, "x"*32, None, "0"*32, "old", 0)), b"invalid draft id"),
    ):
        (store / "log.ktl").write_bytes(START + record([change]))
        refused(store, reason)
        invoke(store, "save", data=b"valid", error=reason)

    # A short read or a collision with a retired ID must never turn into
    # a deterministic ID, a partial edit, or a reused tombstone.
    (store / "log.ktl").write_bytes(START)
    source, tool, entropy = work / "entropy.kn", work / "entropy", work / "bytes"
    code = (HERE / "store.kn").read_text()
    assert code.count('"/dev/urandom"') == 1
    source.write_text(code.replace('"/dev/urandom"', f'"{entropy}"'))
    subprocess.run([os.environ["KERN"], "build", source, "--include", KERN,
                    "--io", "--files", "--no-solver", "-o", tool], check=True, timeout=60)
    for data, reason in [(b"short", b"no draft randomness"), ((1).to_bytes(16), b"draft id collision")]:
        entropy.write_bytes(data)
        p = subprocess.run([tool, store, "drafts", "1", "edit", f"{2:032x}"],
                           input=b"new", capture_output=True, timeout=10)
        assert p.returncode == 2 and not p.stdout and reason in p.stderr, p
        assert image(store) == START
    entropy.write_bytes(b"short")
    p = subprocess.run([tool, store, "workspace-id"], capture_output=True, timeout=10)
    assert p.returncode == 2 and not p.stdout and b"no identity randomness" in p.stderr, p
    assert not (store / "sync-id").exists() and image(store) == START


def concurrent(work):
    store = fixture(work, "race", None)
    target = ids(invoke(store, "save", data=b"before"))[0]
    for action, error in [("edit", STALE), ("undo", EXPIRED)]:
        with ExitStack() as stack:
            children = []
            with (store / "lock").open("a+b") as gate:
                fcntl.flock(gate, fcntl.LOCK_EX)
                for i in range(4):
                    child = stack.enter_context(process(STORE, store, "drafts", "1", action, target))
                    if action == "edit":
                        child.stdin.write(f"writer {i}".encode())
                    child.stdin.close()
                    children.append(child)
            answers = [(p.wait(timeout=10), p.stdout.read(), p.stderr.read()) for p in children]
            assert answers.count((2, b"", error)) == 3, answers
            success, = [out for status, out, err in answers if status == 0 and not err]
            assert invoke(store) == success
    assert len(read(image(store)).transactions) == 3
    page = invoke(store)
    assert b"before" in page and target not in page


if __name__ == "__main__":
    with tempfile.TemporaryDirectory(dir=os.environ["STORE_TMP"]) as directory:
        work = Path(directory)
        calls(work, False)
        calls(work, True)
        calls(work, False, desktop=True)
        desktop_limits(work)
        limits(work)
        expiry(work)
        interruptions(work)
        unsafe_ids(work)
        concurrent(work)
    print("drafts: Rust pages, immutable edits, undo, conflicts, limits, races and recovery passed")
