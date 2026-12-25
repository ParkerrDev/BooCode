"""Exercise first-launch publication faults on a private Wayland protocol socket."""
import ctypes
import inspect
import os
from pathlib import Path
import shutil
import signal
import struct
import subprocess
import sys
import tempfile


def worker():
    """Interpose only the selected fault. The package worker performs all real writes."""
    import os
    from pathlib import Path
    import resource
    import struct
    import subprocess
    import sys

    if Path(sys.argv[0]).name == "session":
        Path(sys.argv[0]).with_name("session-started").touch()
        print("reserved invalid", flush=True)
        sys.stdin.buffer.read()
        return 0

    program = Path(sys.argv[0]).with_name("original-projects")
    db = Path(sys.argv[1])
    root = db.parent
    mode = (root / "fault").read_text()
    with (root / "trace").open("a") as trace:
        print(sys.argv[2], file=trace)
    if sys.argv[2] != "init-blank":
        if mode == "reopen" and sys.argv[2] == "blank-created":
            return 5
        os.execv(program, [program, *sys.argv[1:]])
    if mode == "before":
        return 5
    if mode == "preview":
        sys.stdout.buffer.write(struct.pack("<I", 99) + b"broken")
        return 5
    request = sys.stdin.buffer.read(8)
    request += sys.stdin.buffer.read(sum(struct.unpack("<II", request)))
    with subprocess.Popen([program, *sys.argv[1:]], stdin=subprocess.PIPE,
                          stdout=subprocess.PIPE) as child:
        child.stdin.write(request)
        child.stdin.flush()
        prefix = child.stdout.read(4)
        assert len(prefix) == 4
        preview = child.stdout.read(int.from_bytes(prefix, "little"))
        sys.stdout.buffer.write(prefix + preview)
        sys.stdout.buffer.flush()
        ack = sys.stdin.buffer.read(1)
        assert ack == b"\1" and not db.exists() and not (root / "drafts").exists()
        if mode == "race":
            (root / "other").rename(db)
        if mode == "cut":
            resource.prlimit(child.pid, resource.RLIMIT_FSIZE, (10, 10))
        confirmation, _ = child.communicate(ack, timeout=12)
        if child.returncode or mode == "lost":
            return 5
        assert len(confirmation) == 33
        if mode == "short":
            confirmation = confirmation[:-3]
        if mode == "extra":
            confirmation += b"X"
        if mode == "wrong":
            confirmation = (b"a" if confirmation[:1] != b"a" else b"b") + confirmation[1:]
        if mode in ("swap", "identified"):
            db.rename(root / "original")
            (root / "other").rename(db)
        sys.stdout.buffer.write(confirmation)
    return 0


def snapshot(db):
    return {p.name: p.read_bytes() for p in db.iterdir()}


def children(pid):
    return list(map(int, Path(f"/proc/{pid}/task/{pid}/children").read_text().split()))


def alternate(program, root, identified):
    folder = root / "alternate"
    folder.mkdir()
    other = root / "other"
    request = struct.pack("<II", 5, len(bytes(folder))) + b"other" + bytes(folder)
    subprocess.run([program, other, "init-blank"], input=request + b"\1",
                   check=True, capture_output=True, timeout=10)
    if identified:
        subprocess.run([program, other, "blank-base", root / "drafts"], check=True,
                       capture_output=True, timeout=10)
    return snapshot(other)


def exercise(program, root, mode):
    from first_workspace_window_test import bind, fresh, offer, submit, tables, transfer, window

    args = fresh(root)
    db, drafts = args[1], args[3]
    folder = root / "sample"
    folder.mkdir()
    (root / "fault").write_text(mode)
    trace = root / "trace"
    if mode in ("race", "swap", "identified"):
        old = alternate(program.with_name("original-projects"), root, mode == "identified")
    # Keep the socket path short even with a deep TMPDIR.
    pin = os.open(root, os.O_DIRECTORY)
    try:
        runtime = Path(f"/proc/{os.getpid()}/fd/{pin}")
        with window(program, runtime, None, args=args) as w:
            bind(w)
            offer(w)
            w.key(28)
            transfer(w, bytes(folder))
            w.frame()
            assert not db.exists() and not drafts.exists() and not trace.exists()
            assert not children(w.child.pid)
            if mode == "close":
                w.close()
            elif mode in ("before", "preview"):
                w.key(28)
                assert not children(w.child.pid) and not db.exists() and not drafts.exists()
                submit(w, 1)
            else:
                submit(w, 1 if mode == "escape" else 28)
            out, err = w.child.communicate(timeout=16)
            assert program.with_name("session-started").exists() == (mode == "session")
            assert not out and not drafts.exists() and not list(folder.iterdir())
            if mode in ("escape", "close", "before", "preview"):
                assert not w.child.returncode and not db.exists()
                assert trace.exists() == (mode in ("before", "preview"))
            else:
                assert w.child.returncode and b"procedure called as a statement" not in err, (mode, err)
                if mode in ("race", "cut", "lost", "short", "extra"):
                    assert b"Workspace confirmation lost" in err, (mode, err)
                else:
                    assert b"Workspace created" in err, (mode, err)
                if mode in ("race", "swap", "identified"):
                    assert old == snapshot(db)
                elif mode == "cut":
                    assert not (db / "log.ktl").exists()
                else:
                    assert tables(db)["projects"].rows[0][1] == "sample"
                assert "blank-base" not in trace.read_text().splitlines()
    finally:
        os.close(pin)
        leaked = children(os.getpid())
        for pid in leaked:
            try:
                os.kill(pid, signal.SIGKILL)
            except ProcessLookupError:
                pass
            os.waitpid(pid, 0)
        assert not leaked, (mode, leaked)
    print("PASS bootstrap guard", mode)


def main(program):
    # PR_SET_CHILD_SUBREAPER makes abandoned helpers directly observable here.
    assert ctypes.CDLL(None).prctl(36, 1, 0, 0, 0) == 0
    with tempfile.TemporaryDirectory() as directory:
        package = Path(directory)
        for asset in program.parent.glob(program.name + "*"):
            if asset.is_file():
                shutil.copy2(asset, package / asset.name)
        shutil.copy2(program.with_name("projects"), package / "original-projects")
        for name in ("projects", "session"):
            wrapper = package / name
            wrapper.write_text(f"#!{sys.executable} -B\n" + inspect.getsource(worker) + "\nraise SystemExit(worker())\n")
            wrapper.chmod(0o700)
        for mode in ("escape", "close", "before", "preview", "race", "cut", "lost",
                     "reopen", "swap", "identified", "short", "extra", "wrong", "session"):
            with tempfile.TemporaryDirectory(dir=package) as d:
                exercise(package / program.name, Path(d), mode)


if __name__ == "__main__":
    main(Path(sys.argv[1]).resolve())
