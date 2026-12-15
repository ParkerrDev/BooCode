"""Exercise real database commands against disposable workspace upgrades."""
import fcntl
from pathlib import Path
import runpy
import shutil
import subprocess
import sys
import tempfile

HERE = Path(__file__).resolve().parent
NEWER = b"This workspace uses a newer format. Update P3 Code before opening it.\n"
INCOMPATIBLE = b"Incompatible workspace format. Check your P3 Code version before opening it.\n"


def image(db):
    # Include directory changes, short-lived names and atomic replacements.
    return {p.name: (s.st_ino, s.st_size, s.st_ctime_ns, s.st_mtime_ns)
            for p in [db, *db.iterdir()] for s in (p.lstat(),)}


def refused(binary, db, command, data=b"", reason=NEWER):
    before = image(db)
    call = subprocess.run([binary, db, *command.split()], input=data, capture_output=True, timeout=5)
    assert (call.returncode, call.stdout, call.stderr) == (2, b"", reason), call
    assert before == image(db), command


def standalone(store, db):
    # The file must still compile directly against the public include tree.
    runpy.run_path(str(HERE.parent / "projects/build.py"))["header_source"]()
    commands = (
        ("workspace-id", b""), ("threads", b""), ("save-layout 2", b""),
        ("capture-crash 57 /synthetic/editor 11", b""), ("drafts 1 save", b"draft"),
        ("thread 1 Codex", b""), ("begin 2", b"prompt"), ("edit 2", b"edit"),
        ("harness claude lean default", b""), ("compact", b""), ("append", b"payload"),
    )
    table = db / "reply_usage.ktb"
    original = table.read_bytes()
    log = db / "log.ktl"
    for existing in (False, True):
        if existing:
            (db / "lock").touch(mode=0o600)
        for path, replacement in ((table, b"KTB2" + original[4:]), (log, b"KTL9")):
            path.write_bytes(replacement)
            for command, data in commands:
                refused(store, db, command, data)
            if path == log:
                path.unlink()
            else:
                path.write_bytes(original)
        table.write_bytes(original[:4] + bytes([original[4] + 1]) + original[5:])
        refused(store, db, "workspace-id", reason=INCOMPATIBLE)
        table.write_bytes(original)
    print(f"format: {len(commands)*4+2} refused commands with no data, identity or lock changes")


def upgrades(store, db):
    path = db / "provider_choices.ktb"
    with (db / "lock").open("rb") as lock:
        for command in ("workspace-id", "threads", "compact", "save-layout 2"):
            fcntl.flock(lock, fcntl.LOCK_EX)
            with subprocess.Popen([store, db, *command.split()], stdin=subprocess.DEVNULL,
                                  stdout=subprocess.PIPE, stderr=subprocess.PIPE) as task:
                try:
                    task.wait(timeout=0.1)
                    raise AssertionError(f"{command} did not wait for the exclusive writer")
                except subprocess.TimeoutExpired:
                    pass
                finally:
                    path.write_bytes(b"KTB2\x02")
                    before = image(db)
                    fcntl.flock(lock, fcntl.LOCK_UN)
                out, err = task.communicate(timeout=5)
                assert (task.returncode, out, err) == (2, b"", NEWER), (command, out, err)
                assert image(db) == before
            path.unlink()
    # No restart, repair or stale format cache is required after restoring the table.
    result = subprocess.run([store, db, "workspace-id"], capture_output=True, timeout=5, check=True)
    assert result.stdout == (db / "sync-id").read_bytes().hex().encode() + b"\n"
    print("format: four upgrades while waiting for the lock and subsequent compatible open passed")


def composed(folder, db):
    commands = (
        ("store", "send-target 2 Codex"), ("store", "branch-edit 2"),
        ("store", "watch-lock 2"), ("store", "reports"),
        ("picker", "selection 2"), ("picker", "list"),
        ("statistics", "statistics day 1710072900 UTC"), ("projects", "roots 1"),
        ("rewind", "launch claude lean default " + "f"*32),
    )
    (db / "reply_usage.ktb").write_bytes(b"KTB9")
    for locked in (False, True):
        if locked:
            (db / "lock").touch(mode=0o600)
        for name, command in commands:
            refused(folder / name, db, command, b"edit" if command == "branch-edit 2" else b"")
    print(f"format: {2*len(commands)} composed calls refused without side effects")


def main():
    with tempfile.TemporaryDirectory(dir=sys.argv[2]) as directory:
        db = shutil.copytree(HERE / "reference/store", Path(directory) / "workspace")
        target = Path(sys.argv[1])
        if target.is_dir():
            composed(target, db)
        else:
            standalone(target, db)
            upgrades(target, db)


if __name__ == "__main__":
    main()
