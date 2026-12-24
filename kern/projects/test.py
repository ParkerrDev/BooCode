"""Read projects through independent KTB1 and KTL1 readers and the unmodified store."""
import os
from pathlib import Path
import shutil
import struct
import subprocess
import sys

sys.path.insert(0, os.environ["KERN_TREE"])
from forms.log import Delete, Put, apply, read, record
from forms.storage import decode, encode
from forms.table import Table, parse

WORK = Path(sys.argv[1])
BASE = Path("../store/reference/store")
ROOT = WORK / "roots"
PROJECTS = WORK / "projects"
OPEN = ("open", "2", "11")
NAMES = ("projects", "folder_identities", "threads", "panes")


def fixture(name):
    return shutil.copytree(BASE, WORK / name)


def snapshot(db):
    return {p.name: p.read_bytes() for p in db.iterdir() if p.name != "lock"}


def packet(title, paths):
    name = title.encode()
    block = "\n".join(map(str, paths)).encode()
    return struct.pack("<II", len(name), len(block)) + name + block


def run(db, *args, body=b"", error="", binary=PROJECTS):
    before = snapshot(db) if error else None
    result = subprocess.run([binary, db, *args], input=body, capture_output=True, timeout=6)
    if error:
        assert result.returncode and error.encode() in result.stderr, result
        assert snapshot(db) == before
    else:
        assert result.returncode == 0 and not result.stderr, result
    return result.stdout


def tables(db):
    return {n: decode((db / f"{n}.ktb").read_bytes()) for n in NAMES}


def read_changes(db):
    log = read((db / "log.ktl").read_bytes())
    assert not log.torn and len(log.transactions) == 1
    return apply(tables(db), log.transactions, dict.fromkeys(NAMES, 1))


def identity(p):
    st = p.stat()
    return f"{st.st_dev}:{st.st_ino}"


def rust_cases():
    data = Path("reference/projects.kn").read_text()
    rows = parse(data.split("{", 1)[1].rsplit("}", 1)[0]).rows
    for i, (title, folders, expected) in enumerate(rows):
        db = fixture(f"case-{i}")
        paths = [f"{ROOT}/{p}" for p in folders.split("|")] if folders else []
        body = packet(title, paths)
        if expected.startswith("!"):
            run(db, "create", body=body, error=expected[1:])
            continue
        name, *ordered = expected.split("|")
        assert run(db, "create", body=body) == b"3\n"
        logical = read_changes(db)
        assert logical["projects"].rows[-1] == (3, name, "folder_identities", None)
        roots = tuple((k, str(ROOT / p), identity(ROOT / p)) for k, p in enumerate(ordered))
        assert parse(run(db, "roots", "3").decode()).rows == roots
        assert logical["folder_identities"].rows[1:] == tuple((k + 2, 3, p, dev) for k, p, dev in roots)
        run(db, "compact")
        assert tables(db) == logical
        assert parse(run(db, "roots", "3").decode()).rows == roots
    print(f"projects: {len(rows)} Rust cases, ordered identities, native replay and compaction")


def invalid(body):
    db = fixture("invalid")
    for msg, reason in (
        (body[:7], "Missing project"), (body[:-1], "Invalid project"), (body + b"x", "Unexpected"),
        (body[:8] + b"\0" + body[9:], "Invalid project"), (body[:8] + b"\xff" + body[9:], "Invalid project"),
        (packet("test", ["relative"]), "absolute"), (packet("test", ["https://example.invalid"]), "absolute"),
        (packet("test", [ROOT, "", ROOT]), "absolute"), (packet("test", ["/" * 4096]), "absolute"),
        (packet("a\nb", [ROOT]), "Choose a name"), (packet("test", [db]), "outside"),
        (packet("test", [WORK]), "outside"), (struct.pack("<II", 1, 131073), "Choose a name"),
    ):
        run(db, "create", body=msg, error=reason)
    run(db, "roots", "1", error="native local")
    run(db, "open", "11", "2", body=body, error="Workspace changed")
    run(db, *OPEN, body=body, error="cancelled")
    run(db, *OPEN, body=body + b"\x02", error="cancelled")
    f = db / "folder_identities.ktb"
    t = decode(f.read_bytes())
    f.write_bytes(encode(Table(t.columns, ((1, 3, "orphan", "missing"),))))
    run(db, "create", body=body, error="Conflicting")
    f.write_bytes(encode(Table(t.columns, (("1", 1, "path", "identity"),))))
    run(db, "create", body=body, error="Incompatible workspace format. Check your P3 Code version before opening it.")
    print("projects: malformed fields, stale layout, cancellation and malformed native tables refused")


def defaults():
    db = fixture("defaults")
    blank = ROOT / "  "
    blank.mkdir()
    run(db, *OPEN, body=packet("", [blank]) + b"\1", error="Choose a name")
    body = packet(" ", [str(ROOT / "alias") + "/./"]) + b"\1"
    run(db, *OPEN, body=body)
    assert read_changes(db)["projects"].rows[-1][1] == "alias"
    assert parse(run(db, "roots", "3").decode()).rows[0][1] == str(ROOT / "雪")
    run(db, "open", "2", "11", "61", body=body)
    run(db, "open", "2", "11", "61", "62", body=body, error="Close a pane")
    run(db, "compact")
    assert [row[0] for row in tables(db)["projects"].rows] == [1, 2, 3, 4]
    print("projects: name from alias spelling, blank basename, two appends and full layout")


def interrupted():
    db = fixture("interrupt")
    old = snapshot(db)
    chosen = ROOT / "mutable"
    chosen.mkdir()
    alias = ROOT / "live"
    alias.symlink_to(chosen)
    body = packet("", [ROOT / "雪", alias])
    for change in ("kill", "retarget", "replace"):
        with subprocess.Popen([PROJECTS, db, *OPEN], stdin=subprocess.PIPE,
                              stdout=subprocess.PIPE, stderr=subprocess.PIPE) as task:
            task.stdin.write(body)
            task.stdin.flush()
            size = int.from_bytes(task.stdout.read(4), "little")
            assert size and b'3 "\xe9\x9b\xaa"' in task.stdout.read(size)
            if change == "kill":
                task.kill()
                task.wait(timeout=4)
            else:
                if change == "retarget":
                    alias.unlink()
                    alias.symlink_to(ROOT / "folder 1")
                else:
                    chosen.rename(ROOT / "old")
                    chosen.mkdir()
                _, reason = task.communicate(b"\1", timeout=5)
                assert task.returncode and b"Folder changed" in reason, reason
                alias.unlink()
                alias.symlink_to(chosen)
        assert snapshot(db) == old
    run(db, *OPEN, body=body + b"\1")
    chosen.rename(ROOT / "moved")
    chosen.mkdir()
    run(db, "roots", "3", error="identity changed")
    print("projects: killed preview, redirected alias and directory replacement before and after commit")


def recovery(body):
    db = fixture("recovery")
    response = run(db, *OPEN, body=body + b"\1")
    assert len(response) == 4 + int.from_bytes(response[:4], "little")
    scene = run(db, "desktop-view", binary=WORK / "store")
    assert scene == response[4:].replace(b"thread\n61\n", b"thread\n0\n", 1)
    logical = read_changes(db)
    assert logical["threads"].rows[-1] == (61, 3, None, "New thread", "Codex", "idle", None)
    assert logical["panes"].rows == ((0, 2), (1, 11), (2, 61))
    data = (db / "log.ktl").read_bytes()
    run(db, "compact")
    assert tables(db) == logical
    assert run(db, "desktop-view", binary=WORK / "store") == scene
    partial = fixture("partial")
    log = partial / "log.ktl"
    prior = run(partial, "desktop-view", binary=WORK / "store")
    for cut in range(len(data)):
        log.write_bytes(data[:cut])
        assert run(partial, "desktop-view", binary=WORK / "store") == prior
    for cut in (1, 4, 10, 16, len(data) // 2, len(data) - 1):
        log.write_bytes(data[:cut])
        assert run(partial, *OPEN, body=body + b"\1") == response
        assert log.read_bytes() == data
    log.write_bytes(data[:-1] + bytes([data[-1] ^ 1]))
    run(partial, *OPEN, body=body + b"\1", error="suspect final record")
    log.write_bytes(data)
    for name in NAMES:
        shutil.copyfile(db / f"{name}.ktb", partial / f"{name}.ktb")
        assert run(partial, "desktop-view", binary=WORK / "store") == scene
        assert read_changes(partial) == logical
    run(partial, "compact", binary=WORK / "store")
    assert tables(partial) == logical and log.read_bytes() == b"KTL1"
    print(f"projects: shared reader, {len(data)} torn prefixes, retry, damage and mixed compaction images")


def append_only():
    db = fixture("conflicts")
    for name in ("projects", "folder_identities"):
        first = tables(db)[name].rows[0]
        changed = list(first)
        changed[2] = "replacement"
        insert = Put(name, 1, (100, *first[1:]))
        for ops, error in (
            ([Delete(name, first[:1])], "unsupported table deletion"),
            ([Put(name, 1, tuple(changed))], "conflicting project row"),
            ([insert, insert], "unordered project insert"),
            ([insert, Put(name, 1, first)], "unordered project insert"),
        ):
            (db / "log.ktl").write_bytes(b"KTL1" + record(ops))
            run(db, "compact", error=error, binary=WORK / "store")
    print("projects: shared compactor refused replacement, deletion, duplicate and unordered keys")


if __name__ == "__main__":
    ROOT.mkdir()
    for folder in ["雪", *(f"folder {i}" for i in range(33))]:
        (ROOT / folder).mkdir()
    (ROOT / "alias").symlink_to("雪")
    (ROOT / "file").write_text("fixture")
    request = packet("Team", [ROOT / "雪", ROOT / "folder 1"])
    rust_cases()
    invalid(request)
    defaults()
    recovery(request)
    append_only()
    assert all(not list(p.iterdir()) for p in ROOT.iterdir() if p.is_dir())
    interrupted()
