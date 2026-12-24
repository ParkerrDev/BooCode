"""First workspace from a native task, stopped at real publication boundaries."""
from contextlib import contextmanager
import os
import resource
import stat
import subprocess

from test import (BASE, PROJECTS, ROOT, WORK, Table, decode, encode, fixture, identity,
                  packet, parse, read_changes, run, snapshot, tables)

FOLDER = ROOT / "雪"
REQUEST = packet("", [FOLDER])
EXPECTED = {p.name: encode(Table(decode(p.read_bytes()).columns, ())) for p in BASE.glob("*.ktb")}


@contextmanager
def pending(db, request=REQUEST):
    with subprocess.Popen([PROJECTS, db, "init"], stdin=subprocess.PIPE,
                          stdout=subprocess.PIPE, stderr=subprocess.PIPE) as task:
        try:
            task.stdin.write(request)
            task.stdin.flush()
            size = int.from_bytes(task.stdout.read(4), "little")
            assert 0 < size < 1048576, task.stderr.read()
            preview = task.stdout.read(size)
            assert len(preview) == size and preview.startswith(b"table activation {\nthread\n1\n}")
            assert not os.path.lexists(db)
            yield task, preview
        finally:
            if task.poll() is None:
                task.kill()
                task.wait(timeout=5)


def reject(db, request=REQUEST):
    result = subprocess.run([PROJECTS, db, "init"], input=request+b"\1",
                            capture_output=True, timeout=5)
    assert result.returncode and not result.stdout and result.stderr, result


def empty_images(db):
    assert len(EXPECTED) == 87
    assert {p.name: p.read_bytes() for p in db.glob("*.ktb")} == EXPECTED
    assert stat.S_IMODE(db.stat().st_mode) == 0o700
    for p in db.iterdir():
        assert stat.S_ISREG(p.lstat().st_mode) and stat.S_IMODE(p.stat().st_mode) == 0o600


def committed(db, name, roots, preview):
    empty_images(db)
    assert set(snapshot(db)) == EXPECTED.keys() | {"log.ktl"}
    data = read_changes(db)
    assert data["projects"].rows == ((1, name, "folder_identities", None),)
    assert data["folder_identities"].rows == tuple(
        (i+1, 1, str(folder), identity(folder)) for i, folder in enumerate(roots))
    assert data["threads"].rows == ((1, 1, None, "New thread", "Codex", "idle", None),)
    assert data["panes"].rows == ((0, 1),)
    scene = run(db, "desktop-view", binary=WORK / "store")
    assert scene == preview.replace(b"thread\n1\n", b"thread\n0\n", 1)
    before = snapshot(db)
    reject(db)
    assert snapshot(db) == before
    return data


def refuse_paths():
    base = WORK / "destinations"
    base.mkdir()
    empty = base / "empty"
    empty.mkdir()
    target = fixture("populated")
    (base / "file").write_bytes(b"unchanged")
    (base / "link").symlink_to(target)
    (base / "dangling").symlink_to(base / "absent")
    before = snapshot(target)
    for dest in (empty, target, base / "file", base / "link", base / "dangling",
                 base / "link" / "store", base / "absent" / "store", str(base)+"/new/",
                 str(base)+"/../relative", os.path.relpath(base / "new"), str(base)+"//new"):
        reject(dest)
    assert not list(empty.iterdir()) and snapshot(target) == before
    assert (base / "file").read_bytes() == b"unchanged"
    assert (base / "link").readlink() == target
    assert (base / "dangling").readlink() == base / "absent"
    assert sorted(p.name for p in base.iterdir()) == ["dangling", "empty", "file", "link"]
    for roots in ([base], [WORK], [ROOT / "alias", FOLDER], [FOLDER, ROOT / "missing"],
                  [ROOT / "file"], ["relative"], [FOLDER, "", FOLDER], ["/"]):
        reject(base / "new", packet("", roots))
        assert not (base / "new").exists()
    reject(ROOT / "workspace", packet("Overlap", [ROOT]))
    reject(FOLDER / "workspace", packet("Overlap", [ROOT / "alias"]))
    assert not (ROOT / "workspace").exists() and not (FOLDER / "workspace").exists()
    print("init: no replacement of directories, stores, files or links. Invalid roots and overlaps refused")


def cancelled():
    db = WORK / "cancelled"
    for ack in (b"", b"\0", b"\2", None):
        with pending(db) as (task, _):
            if ack is None:
                task.kill()
            task.communicate(ack, timeout=5)
            assert task.returncode and not db.exists()
    alias = WORK / "alias"
    alias.symlink_to(FOLDER)
    with pending(db, packet("", [alias])) as (task, _):
        alias.unlink()
        alias.symlink_to(ROOT)
        assert b"Folder changed" in task.communicate(b"\1", timeout=5)[1]
        assert task.returncode and not db.exists()
    parent = WORK / "parent"
    parent.mkdir()
    with pending(parent / "store") as (task, _):
        parent.rename(WORK / "old-parent")
        parent.mkdir()
        assert b"parent changed" in task.communicate(b"\1", timeout=5)[1]
        assert task.returncode and not list(parent.iterdir()) and not list((WORK / "old-parent").iterdir())
    with pending(db) as (task, _):
        db.symlink_to(parent)
        task.communicate(b"\1", timeout=5)
        assert task.returncode and db.readlink() == parent and not list(parent.iterdir())
    print("init: EOF, refusal, kill, late link, root retarget and parent replacement left no writes")


def competing():
    db = WORK / "race"
    roots = [FOLDER, ROOT / "folder 1"]
    with pending(db, packet("First", roots)) as a, pending(db, packet("Second", roots)) as b:
        for task, _ in (a, b):
            task.stdin.write(b"\1")
            task.stdin.flush()
        for task, _ in (a, b):
            task.wait(timeout=10)
        assert sorted([a[0].returncode, b[0].returncode]) == [0, 2]
        name, preview = ("First", a[1]) if not a[0].returncode else ("Second", b[1])
        data = committed(db, name, roots, preview)
    run(db, "compact", binary=WORK / "store")
    assert tables(db) == data
    assert len(parse(run(db, "roots", "1").decode()).rows) == 2
    print("init: two acknowledged previews, one complete winning frame, restart and shared compaction")


def interrupted():
    largest = max(map(len, EXPECTED.values()))
    many = packet("Large", [ROOT / f"folder {i}" for i in range(32)])
    for limit in (10, largest-1, largest):
        db = WORK / f"cut-{limit}"
        with pending(db, many) as (task, _):
            # The stdout preview already completed. Stop during an actual
            # file write, including the larger final transaction image.
            resource.prlimit(task.pid, resource.RLIMIT_FSIZE, (limit, limit))
            task.communicate(b"\1", timeout=10)
            assert task.returncode and db.is_dir() and not (db / "log.ktl").exists()
        images = list(db.glob("*.ktb"))
        assert all(p.read_bytes() == EXPECTED[p.name] for p in images)
        assert (len(images) == 87) == (limit == largest)
        assert (db / ".compact.0").stat().st_size == limit
        before = snapshot(db)
        reject(db)
        assert snapshot(db) == before
        result = subprocess.run([WORK / "store", db, "desktop-view"], capture_output=True, timeout=5)
        assert result.returncode and not result.stdout
    roots = [ROOT / f"folder {i}" for i in range(32)]
    fresh = WORK / "fresh"
    with pending(fresh, many) as (task, preview):
        assert task.communicate(b"\1", timeout=10) == (b"", b"") and not task.returncode
    committed(fresh, "Large", roots, preview)
    print("init: write interruption during first and later schemas and final log, no partial project")


def integrated():
    db = WORK / "native"
    with pending(db) as (task, preview):
        assert task.communicate(b"\1", timeout=10) == (b"", b"") and not task.returncode
    committed(db, FOLDER.name, [FOLDER], preview)
    store = WORK / "branch"
    picker = WORK / "picker"
    workspace = run(db, "workspace-id", binary=store).strip().decode()
    target = parse(run(db, "send-target", "1", "desktop", binary=store).decode()).rows[0]
    assert target[:5] == (workspace, 1, 1, 1, "Codex") and target[-1] is None
    choices = run(db, "picker-view", "1", "1", "Codex", binary=picker)
    assert b'"Claude"' in choices and b'"Codex"' in choices
    from forms.source import parse as parse_page
    page, tail = parse_page(choices.decode())
    assert not tail.strip() and set(page) == {"picker", "transfer_preview", "candidates"}
    source, = page["picker"].value.rows
    counts, = page["transfer_preview"].value.rows
    candidate, = (row for row in page["candidates"].value.rows if row[0] == "Claude")
    assert source[:8] == (1, 1, 0, "Codex", 0, 1, 0, 0)
    assert counts == (0, 0, 0, 0) and candidate == ("Claude", 0, 1, 1, 0, 0)
    fields = (*source[:8], *candidate[:2], "claude", *counts, candidate[-1], source[0])
    change = ("picker-assign", *map(str, fields))
    for i in range(12, 17):
        stale = (*change[:i], "1", *change[i+1:])
        run(db, *stale, body=b"\1", error="Selection changed", binary=picker)
    response = run(db, *change, body=b"\1", binary=picker)
    assert int.from_bytes(response[:8], "little") == 1 and b'"Claude"' in response[12:]
    run(db, "compact")
    target = parse(run(db, "send-target", "1", "desktop", binary=store).decode()).rows[0]
    assert target[:5] == (workspace, 1, 1, 1, "Claude")
    started = parse(run(db, "begin", "1", "Claude", body=b"Local prompt", binary=store).decode()).rows[0]
    assert started[0] == 1 and started[2:5] == (1, "Claude", str(FOLDER))
    run(db, "finish", "1", started[1], "assistant", "4", body=b"Offline answer", binary=store)
    run(db, "compact", binary=store)
    scene = run(db, "desktop-view", binary=WORK / "store")
    assert b"Offline answer" in scene and b"Local prompt" in scene
    assert run(db, "workspace-id", binary=store).strip().decode() == workspace
    response = run(db, "open", "1", body=packet("Second", [ROOT / "folder 2"])+b"\1")
    assert b"Second" in response
    print("init: default name, send target, picker assignment, offline begin/finish, compaction and open")


refuse_paths()
cancelled()
competing()
interrupted()
integrated()
