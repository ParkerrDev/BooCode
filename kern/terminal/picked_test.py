"""Private selections, draft recovery and delivery on disposable PTYs."""
import json
import os
from pathlib import Path
from statistics import median
from struct import pack, unpack_from
import subprocess
import sys
from tempfile import TemporaryDirectory
from time import perf_counter_ns

import delivery_test as d
from catalog_test import visible
from compare import DOWN, END, ORACLE, QUIT, TAB, UP
from editor_test import CLEAR, identity, saved, terminal
from files_test import FILES, child, packets
from forms.storage import decode, encode
from forms.table import Table
from launch_test import ENTER, ESC, replace
from providers_test import no_tickets, setup_cli
from pty_test import window

OPEN, REMOVE = b"\x06", b"\x04"
REVIEW = b"Enter send with files"
NO_HASH = bytes(64)


def attach(w, text):
    w.screen(d.paste(text.encode()), marker=b"Enter attach")
    return visible(w.screen(ENTER, marker=b"File attached"))


def copies(store, private, slot=1, thread=62):
    return private / f"{identity(store)}.terminal.{slot}.files.{thread}.ktb"


def delivery(root, profile):
    prompt, manifest = json.loads((ORACLE / "direct.out").read_text())
    label = "picked-" + profile
    store, private = d.fixture(root, label, profile, folder=label + "-project")
    replace(store, "attachments", [])
    folder = root / (label + "-project")
    before = (store / "log.ktl").read_bytes()
    with window(d.CLI, "--edit", private, store, "62") as w:
        w.screen()
        w.screen(prompt.encode() + OPEN, marker=b"Attach file")
        for i, (name, _, data, _) in enumerate(FILES):
            source = folder / name
            source.write_bytes(data)
            page = attach(w, name if i % 2 else str(source))
            assert f"Attached {i+1}" in page, page
            source.write_bytes(b"replaced")
            source.unlink()
        w.screen(ESC, marker=b"^F Attached")
        w.finish(0, QUIT)
    assert (store / "log.ktl").read_bytes() == before
    no_tickets(store)
    selected = copies(store, private)
    assert selected.stat().st_mode & 0o777 == 0o600
    image = selected.read_bytes()
    assert str(folder).encode() not in image and prompt.encode() not in image
    rows = decode(image).rows
    assert len(rows) == 10 and len(set(row[2] for row in rows)) == 10
    for row, (name, mime, data, _) in zip(rows, FILES):
        assert row[3:7] == (name, mime, len(data), data)
        assert row[7:] == (identity(store), 3, 1)
    with window(d.CLI, *d.args(store, private, 62, child=child(root), profile=profile)) as w:
        assert prompt in visible(w.screen())
        page = visible(w.screen(d.SEND, marker=REVIEW))
        assert "Review attached files" in page and "photo.avif" in page and "Files 10" in page
        if profile == "Claude":
            w.screen(ENTER, marker=b"Sending in")
            w.screen(d.STOP, marker=b"Cancelled")
            no_tickets(store)
            assert selected.read_bytes() == image
            w.screen(d.SEND, marker=REVIEW)
        w.screen(ENTER, marker=b"Sending in")
        d.wait(w, b"Completed")
        assert not selected.exists()
        if profile == "Claude":
            w.screen(b"next" + d.SEND, marker=b"Sending in")
            d.wait(w, b"Completed")
        w.finish(0, QUIT)
    (text, files), *more = map(json.loads, (folder / "seen").read_text().splitlines())
    assert text.split("\n\nAttached files")[0] == prompt
    assert [dict(f, path=Path(f["path"]).name) for f in files] == manifest
    assert all(not Path(f["path"]).parent.exists() for f in files)
    if profile == "Claude":
        assert len(more) == 1 and not more[0][1]
    d.command(store, "compact")
    archived = decode((store / "attachments.ktb").read_bytes()).rows
    assert [r[2:] for r in archived] == [r[2:7] for r in rows]
    assert str(folder).encode() not in (store / "prompts.ktb").read_bytes()
    print("picked:", profile, "ten files match direct Rust manifest after reopen, acceptance and compaction")


def roots(root):
    store, private = d.fixture(root, "folders")
    private.mkdir(mode=0o700)
    workspace = d.command(store, "workspace-id").decode().strip()
    host = terminal.Picks(private, store, workspace)
    first, second = root / "folders-project", root / "second"
    second.mkdir()
    folders = []
    for index, folder in enumerate((first, second), 1):
        (folder / "same").write_bytes(folder.name.encode())
        info = folder.stat()
        folders.append((index, 3, str(folder), f"{info.st_dev}:{info.st_ino}"))
    replace(store, "projects", [(3, "Folders", "folder_identities", None)])
    replace(store, "folder_identities", folders)
    replace(store, "thread_folders", [(62, str(second))])
    for thread, folder in ((61, first), (62, second)):
        host.change(1, thread, 3, 0, NO_HASH, b"same")
        row, = decode(host.path(1, thread).read_bytes()).rows
        assert row[3] == "same" and row[6] == folder.name.encode()
    first.rename(root / "moved")
    first.mkdir()
    (first / "same").write_bytes(b"unexpected replacement")
    reject(store, "pick-root", 61, 3, 1, workspace, data=b"")
    reject(store, "pick-root", 62, 4, 1, workspace, data=b"")
    reject(store, "pick-root", 62, 3, 1, "0" * 32, data=b"")
    no_tickets(store)
    print("picked: first registered folder, thread override, moved project and foreign scope")


def offline(root):
    # No Python adapter or provider tools in the installed directory.
    tools = root / "offline"
    app = tools / ".build"
    app.mkdir(parents=True)
    for name in ("viewer", "terminal", "store", "session", "projects", "rewind", "statistics", "picker"):
        (app / name).symlink_to(d.BIN / name)
    folder = tools / "project"
    folder.mkdir()
    source = folder / "note.txt"
    source.write_bytes(b"file bytes")
    store = tools / "workspace"
    private = tools / "drafts"
    edit = ("--edit", "drafts", "--slot", "16")
    with window(tools, *edit, "--new-workspace", store, native=True) as w:
        w.screen(marker=b"Enter review")
        w.screen(os.fsencode(folder)+ENTER, marker=b"Enter create")
        assert not private.exists() and not store.exists()
        w.screen(ENTER, marker=b"Slot 16")
        w.screen("private 猫".encode()+OPEN, marker=b"Attach file")
        attach(w, source.name)
        w.finish(0, QUIT)
    selected = copies(store, private, slot=16, thread=1)
    assert saved(private, store, 16)[1][-1] == "private 猫"
    assert decode(selected.read_bytes()).rows[0][6] == b"file bytes"
    source.unlink()
    with window(tools, *edit, "workspace", native=True) as w:
        w.screen(marker="private 猫".encode())
        w.screen(OPEN, marker=b"note.txt")
        w.screen(REMOVE, marker=b"Enter remove")
        w.screen(ENTER, marker=b"Attachment removed")
        w.finish(0, QUIT)
    assert not selected.exists()
    alias = tools / "alias"
    alias.symlink_to(store)
    for bad in ("workspace/inside", "alias/inside", "alias", "project/../workspace"):
        with window(tools, "--edit", bad, store, native=True) as w:
            assert w.child.wait(timeout=5) == 2 and b"Cannot edit" in w.child.stderr.read()
    assert not (store / "inside").exists()
    print("native offline editor: workspace creation, draft, attachment, reopen, removal and private path checks")


def editing(root):
    store, private = d.fixture(root, "editing")
    folder = root / "editing-project"
    source = folder / "one"
    source.write_bytes(b"one")
    (folder / "two").write_bytes(b"two")
    (folder / "link").symlink_to(source)
    os.mkfifo(folder / "pipe")
    other = root / "outside"
    other.write_bytes(b"client")
    with window(d.CLI, "--edit", private, store, "61", "62") as w:
        w.screen()
        w.screen(b"original"+OPEN, marker=b"Attach file")
        selected = copies(store, private)
        w.screen(d.paste(b"one\n") + ENTER, marker=b"Invalid path")
        w.screen(ENTER, marker=b"Invalid path")
        w.screen(CLEAR + b"one" + ENTER, marker=b"Enter attach")
        w.screen(ENTER * 2, marker=b"Enter attach")
        assert not selected.exists()
        for invalid in ("link", "pipe", ".", "absent", "one/"):
            w.screen(CLEAR + invalid.encode(), marker=b"Enter attach")
            w.screen(ENTER, marker=b"File unavailable")
            assert not selected.exists()
        w.screen(CLEAR, marker=b"Type path")
        attach(w, "one")
        first = selected.read_bytes()
        attach(w, "two")
        assert "1. one" in visible(w.screen(UP, marker=b"Type path"))
        w.screen(REMOVE, marker=b"Enter remove")
        w.screen(ESC, marker=b"Type path")
        assert len(decode(selected.read_bytes()).rows) == 2
        w.screen(DOWN + REMOVE, marker=b"Enter remove")
        w.screen(ENTER, marker=b"Attachment removed")
        assert selected.read_bytes() == first
        w.screen(REMOVE, marker=b"Enter remove")
        w.screen(ENTER, marker=b"Attachment removed")
        assert not selected.exists()
        attach(w, "two")
        w.screen(ESC)
        w.screen(TAB + b"sibling" + OPEN, marker=b"Attached 0")
        attach(w, str(other))
        with window(d.CLI, "--edit", private, "--slot", "2", store, "62") as second:
            second.screen()
            second.screen(OPEN, marker=b"Attached 0")
            attach(second, "one")
            second.finish(0, QUIT)
        w.finish(0, QUIT)
    assert saved(private, store)[62][-1] == "original" and saved(private, store)[61][-1] == "sibling"
    for slot, thread, data in ((1, 62, b"two"), (1, 61, b"client"), (2, 62, b"one")):
        assert decode(copies(store, private, slot, thread).read_bytes()).rows[0][6] == data
    no_tickets(store)
    print("picked: source rejection, input isolation, explicit removal, drafts, panes and competing slots")


def stage(root, name):
    store, private = d.fixture(root, name)
    replace(store, "attachments", [])
    folder = root / f"{name}-project"
    (folder / "draft.txt").write_bytes(b"draft")
    with window(d.CLI, "--edit", private, store, "62") as w:
        w.screen()
        w.screen(b"resend " + "π".encode() + OPEN, marker=b"Attach file")
        attach(w, "draft.txt")
        w.finish(0, QUIT)
    selected = copies(store, private)
    table = decode(selected.read_bytes())
    row, = table.rows
    changed = encode(Table(table.columns, ((*row[:6], b"other", *row[7:]),)))
    return store, private, selected, changed


def disputed(root):
    store, private, selected, changed = stage(root, "disputed")
    original = selected.read_bytes()
    before = (store / "log.ktl").read_bytes()
    with window(d.CLI, *d.args(store, private, 62, child=child(root))) as w:
        w.screen()
        w.screen(OPEN, marker=b"draft.txt")
        selected.write_bytes(changed)
        w.screen(REMOVE, marker=b"Enter remove")
        w.screen(ENTER, marker=b"File unavailable")
        assert selected.read_bytes() == changed
        w.screen(ESC)
        selected.write_bytes(original)
        w.screen(d.SEND + ENTER, marker=REVIEW)
        w.screen(d.paste(ENTER), marker=REVIEW)
        w.screen(ENTER*2, marker=REVIEW)
        selected.unlink()
        w.screen(ENTER, marker=b"Check attachments")
        selected.write_bytes(original)
        selected.chmod(0o644)
        w.screen(d.SEND, marker=b"Check attachments")
        selected.chmod(0o600)
        w.screen(d.SEND, marker=REVIEW)
        selected.write_bytes(changed)
        w.screen(ENTER, marker=b"Check attachments")
        selected.write_bytes(original)
        w.screen(d.SEND, marker=REVIEW)
        w.screen(ENTER, marker=b"Sending in")
        selected.write_bytes(changed)
        d.wait(w, b"Blocked by change")
        w.finish(0, QUIT)
    no_tickets(store)
    assert saved(private, store)[62][-1] == "resend π"
    assert (store / "log.ktl").read_bytes() == before
    assert not (root / "disputed-project/seen").exists()
    print("picked: changed removal, missing or unsafe copy, disputed review and countdown kept the draft")


def reject(store, *args, data):
    result = subprocess.run([d.BIN / "store", store, *map(str, args)], input=data,
                            capture_output=True, timeout=10)
    assert result.returncode == 2 and not result.stdout and result.stderr, (args, result)


def transactions(root):
    store, private, selected, changed = stage(root, "ticket")
    original = selected.read_bytes()
    scope = ("pick-files", 62, 3, 1, identity(store))
    raw = pack("<III", len(original), 0, 0)+NO_HASH+original
    digest = d.command(store, *scope, data=raw)[12:76]
    claim = b"\x01" + digest + original
    route = ("send-picked", 62, "Claude")
    for bad in (b"", claim[:-1], claim+b"x", b"\x02"+claim[1:], b"\x01"+NO_HASH+original,
                b"\x01"+digest+changed):
        reject(store, *route, data=bad)
    for col, value in ((0, 2), (1, 61), (2, "other"), (3, "../file"), (4, "image/png"),
                       (5, 4), (6, None), (7, "0"*32), (8, 1), (9, 2)):
        table = decode(original)
        row = list(table.rows[0])
        row[col] = value
        altered = encode(Table(table.columns, (tuple(row),)))
        reject(store, *scope, data=pack("<III", len(altered), 0, 0)+NO_HASH+altered)
    assert d.command(store, *route, data=claim) != d.command(store, "send-target", 62, "Claude")
    launch, probe = packets(store, private, claim, thread=62, verb="send-picked")
    log = store / "log.ktl"
    before = log.read_bytes()
    reject(store, "watch-release", 62, "Claude", data=launch)
    with TemporaryDirectory(dir="/var/tmp", prefix="p3-files-") as folder:
        path = Path(folder) / "picked.ktb"
        cmd = ("watch-picked", 62, "Claude", folder)
        reject(store, *cmd, data=launch)
        path.write_bytes(changed)
        path.chmod(0o600)
        reject(store, *cmd, data=launch)
        path.write_bytes(original)
        reject(store, "watch-files", 62, "Claude", folder, data=launch)
        reject(store, "watch-picked", 62, "Grok", folder, data=launch)
        assert log.read_bytes() == before and list(Path(folder).iterdir()) == [path]
        result = d.command(store, *cmd, data=launch)
        assert not path.exists() and (Path(folder) / "file-0.txt").read_bytes() == b"draft"
        reject(store, *cmd, data=launch)
    committed = log.read_bytes()
    for n in (1, 4, 12, 13, len(committed)-len(before)-1):
        log.write_bytes(committed[:len(before)+n])
        no_tickets(store)
        assert not any(m[1] == 62 for m in d.rows(store, "messages"))
    log.write_bytes(committed)
    d.command(store, "compact")
    proof = d.command(store, "send-resolve", 62, data=probe)
    assert proof[64:96] == result[:32]
    assert unpack_from("<I", d.command(store, *scope, data=raw), 8) == (1,)
    reject(store, *route, data=claim)
    with window(d.CLI, "--edit", private, store, "62") as w:
        w.screen()
        w.screen(OPEN, marker=b"Already sent")
        w.screen(REMOVE, marker=b"Enter remove")
        w.screen(ENTER, marker=b"Attachment removed")
        w.finish(0, QUIT)
    assert not selected.exists()
    print("picked: scope and body changes, route separation, duplicate launch, torn commits and lost confirmation")


def limits(root):
    store, private, selected, _ = stage(root, "limits")
    host = terminal.Picks(private, store, identity(store))
    table = decode(selected.read_bytes())
    first, = table.rows
    def items(count):
        return encode(Table(table.columns, tuple(
            (i, 62, f"tasto:{i:032x}", *first[3:]) for i in range(1, count+1))))
    selected.write_bytes(items(99))
    info = host.change(1, 62, 3, 0, NO_HASH, b"")
    info = host.change(1, 62, 3, 0, info[12:76], b"draft.txt")
    assert unpack_from("<I", info) == (100,)
    try:
        host.change(1, 62, 3, 0, info[12:76], b"draft.txt")
        raise AssertionError("accepted 101 files")
    except subprocess.CalledProcessError as error:
        assert b"100 files" in error.stderr
    with window(d.CLI, *d.args(store, private, 62, child=child(root))) as w:
        w.screen()
        w.screen(d.SEND, resize=(9,56), marker=b"review the rest")
        w.screen(ENTER, marker=b"review the rest")
        w.screen(END, marker=REVIEW)
        w.screen(ESC, resize=(22,120))
        w.finish(0, QUIT)
    path = root / "limits-project/big"
    selected.unlink()
    with path.open("wb") as file:
        file.write(b"GIF89a")
        file.truncate(10485760)
    info = host.change(1, 62, 3, 0, NO_HASH, b"big")
    assert unpack_from("<I", info) == (1,)
    selected.unlink()
    with path.open("ab") as file:
        file.write(b"!")
    try:
        host.change(1, 62, 3, 0, NO_HASH, b"big")
        raise AssertionError("accepted oversized image")
    except subprocess.CalledProcessError:
        pass
    assert not selected.exists()
    no_tickets(store)
    print("picked: count, narrow review, 10 MiB image boundary and refusal without publication")


def measure(root):
    store, private = d.fixture(root, "speed")
    private.mkdir(mode=0o700)
    workspace = d.command(store, "workspace-id").decode().strip()
    host = terminal.Picks(private, store, workspace)
    for size in (0, 4096, 131073, 1048576):
        (root / "speed-project/example").write_bytes(b"a" * size)
        samples = {"attach": [], "review": [], "remove": []}
        for index in range(11):
            start = perf_counter_ns()
            added = host.change(1, 62, 3, 0, NO_HASH, b"example")
            copied = perf_counter_ns()
            view = host.change(1, 62, 3, 0, NO_HASH, b"")
            reviewed = perf_counter_ns()
            removed = host.change(1, 62, 3, 1, view[12:76], b"")
            end = perf_counter_ns()
            assert added == view and unpack_from("<I", view) == (1,)
            assert removed == pack("<III", 0, 76, 0) + NO_HASH
            assert not host.path(1, 62).exists()
            if index >= 2:
                samples["attach"].append((copied - start) / 1e6)
                samples["review"].append((reviewed - copied) / 1e6)
                samples["remove"].append((end - reviewed) / 1e6)
        for name, values in samples.items():
            print(size, name, "ms", *(round(x, 3) for x in (min(values), median(values), max(values))))


def main(work):
    d.BIN = work / ".build"
    terminal.TASK = d.BIN / "terminal"
    root = work / "selected-files"
    root.mkdir()
    setup_cli(root)
    if sys.argv[2:] == ["--measure"]:
        return measure(root)
    offline(root)
    roots(root)
    transactions(root)
    limits(root)
    disputed(root)
    if sys.argv[2:] == ["--controls"]:
        return
    editing(root)
    for profile in ("Claude", "Codex", "Grok", "OpenCode"):
        delivery(root, profile)


if __name__ == "__main__":
    main(Path(sys.argv[1]).absolute())
