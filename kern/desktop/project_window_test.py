"""Compare direct project windows with the frozen workspace exports."""
import fcntl
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import time

from private_window_test import render, window

HERE = Path(__file__).resolve().parent
REF = HERE.parent / "store/reference"


def contents(db):
    return {p.name: p.read_bytes() for p in db.iterdir() if p.name != "lock"}


def refused(program, args, reason):
    result = subprocess.run([program, "--store", *args], env={}, capture_output=True, timeout=12)
    assert result.returncode == 2 and not result.stdout, (result.returncode, result.stderr)
    assert reason in result.stderr, result.stderr
    assert len(result.stderr.splitlines()) == 1, result.stderr


def snapshots(program, root):
    db = shutil.copytree(REF/"store", root/"project with spaces")
    before = contents(db)
    for name, ids in (("workspace.out", ()), ("workspace-grid.out", ("+013", "21", "5", "2"))):
        scene = root/"expected.kn"
        scene.write_bytes((HERE/"workspace.kn").read_bytes() + (REF/name).read_bytes())
        expected = render(program, scene)
        scene.unlink()
        options = [arg for thread in ids for arg in ("--thread", thread)]
        with window(program, root, None, args=["--store", db.name, *options]) as w:
            assert w.initial == expected
            assert not Path(f"/proc/{w.child.pid}/task/{w.child.pid}/children").read_text()
            with (db/"lock").open("rb") as handle:
                fcntl.flock(handle, fcntl.LOCK_EX | fcntl.LOCK_NB)
                w.ping()
                assert w.key(30) != expected
                w.close()
        assert contents(db) == before and (db/"lock").read_bytes() == b""
    print("PASS saved layout and four selected threads match frozen exports, unlocked during edits")


def contention(program, root):
    db = root/"project with spaces"
    with (db/"lock").open("rb") as handle:
        fcntl.flock(handle, fcntl.LOCK_EX)
        with subprocess.Popen([program, "--store", db], env={}, stderr=subprocess.PIPE,
                              stdout=subprocess.PIPE) as child:
            try:
                children = Path(f"/proc/{child.pid}/task/{child.pid}/children")
                deadline = time.monotonic() + 5
                while not children.read_text().strip():
                    assert child.poll() is None and time.monotonic() < deadline
                    time.sleep(.01)
                time.sleep(.1)
                assert child.poll() is None
            finally:
                fcntl.flock(handle, fcntl.LOCK_UN)
            # With no compositor in the environment, a completed read exits 69.
            assert child.communicate(timeout=10) == (b"", b"") and child.returncode == 69
    subprocess.run([program.with_name("projects"), db, "save-layout", "13", "21", "5", "2"],
                   env={}, capture_output=True, timeout=10, check=True)
    before = contents(db)
    assert before["log.ktl"]
    scene = root/"grid.kn"
    scene.write_bytes((HERE/"workspace.kn").read_bytes() + (REF/"workspace-grid.out").read_bytes())
    with window(program, root, None, args=["--store", db]) as w:
        assert w.initial == render(program, scene)
        w.close()
    assert contents(db) == before
    print("PASS locked read waits for writer and saved layout replays from the change log")


def invalid(program, root):
    db = shutil.copytree(REF/"store", root/"invalid")
    for opts in ([], ["--thread"], ["--thread", "0"], ["--thread", "-1"],
                 ["--thread", "2", "--thread", "+02"], ["--private", "path"],
                 ["--thread", "1"] * 5, ["--thread", "9223372036854775808"]):
        refused(program, [] if not opts else [db, *opts], b"--store")
    assert not (db/"lock").exists()
    threads = db/"threads.ktb"
    threads.write_bytes(b"KTB2" + threads.read_bytes()[4:])
    refused(program, [db], b"newer format")
    assert not (db/"lock").exists()
    refused(program, [root/"project with spaces", "--thread", "99999"], b"unknown pane thread")
    print("PASS invalid selections and newer format rejected before lock creation, unknown thread refused")


def bounded(program, root):
    package = root/"relocated"
    package.mkdir()
    for src in program.parent.iterdir():
        if src.name in (program.name, "projects") or src.name.startswith(program.name+"."):
            (package/src.name).symlink_to(src)
    layout = package/(program.name+".workspace")
    layout.unlink()
    layout.write_bytes((HERE/"workspace.kn").read_bytes().ljust(1048575, b" "))
    refused(package/program.name, [root/"project with spaces"], b"desktop text limit")
    print("PASS combined layout and snapshot bounded below one MiB")


def main(program):
    with tempfile.TemporaryDirectory(dir="/tmp") as folder:
        root = Path(folder)
        snapshots(program, root)
        contention(program, root)
        invalid(program, root)
        bounded(program, root)


if __name__ == "__main__":
    main(Path(sys.argv[1]).absolute())
