"""Exercise native private workspace windows against synthetic imported stores."""
from concurrent.futures import ThreadPoolExecutor
import fcntl
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile

from private_window_test import render, session, window
from project_window_test import contents, HERE, REF


def projects(program, db, *args):
    return subprocess.run([program.with_name("projects"), db, *args], env={}, check=True,
                          timeout=12, capture_output=True).stdout


def identity_race(program, root):
    db = shutil.copytree(REF/"store", root/"concurrent")
    recovery = root/"unused"
    with ThreadPoolExecutor(max_workers=4) as pool:
        replies = list(pool.map(lambda _: projects(program, db, "private-view", recovery), range(4)))
    identity = (db/"sync-id").read_bytes().hex().encode()
    expected = identity + b"\n" + projects(program, db, "desktop-view")
    assert replies == [expected]*4 and not recovery.exists()
    (db/"sync-id").write_bytes(bytes(range(16)))
    projects(program, db, "save-layout", "13", "21", "5", "2")
    expected = b"000102030405060708090a0b0c0d0e0f\n" + projects(program, db, "desktop-view")
    assert projects(program, db, "private-view", recovery) == expected
    print("PASS concurrent first opens, known identity and exact desktop-view with replayed log")


def baseline(program, root, db):
    scene = root/"view.kn"
    scene.write_bytes((HERE/"workspace.kn").read_bytes() + projects(program, db, "desktop-view"))
    return render(program, scene)


def sessions(program, root):
    db = shutil.copytree(REF/"store", root/"first store")
    private = root/"private drafts"
    args = ["--workspace", db, "--recovery", private]
    before = contents(db)
    with window(program, root, None, args=args) as first:
        raw = (db/"sync-id").read_bytes()
        assert len(raw) == 16 and (db/"sync-id").stat().st_mode & 0o777 == 0o600
        identity = raw.hex()
        with (db/"lock").open("rb") as lock:
            fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
            first.ping()
        original = baseline(program, root, db)
        assert first.initial == original
        with window(program, root, None, args=args+["--slot", "1"], refused=True) as err:
            assert b"session in use" in err, err
        with window(program, root, None, args=args, slot=2) as second:
            assert second.initial == original
            selected = second.key(48)
            second.close()
        first.key(30)
        edited = first.key(105, 1)
        first.close()
    assert contents(db) == {**before, "sync-id": raw}
    assert session(program, private, b"list\n", identity).endswith(b"1 2 0 1 1 0 1\na")
    assert session(program, private, b"list\n", identity, 2).endswith(b"1 2 0 1 1 1 1\nb")
    for slot, frame in ((1, edited), (2, selected)):
        reverse = ["--workspace", db, "--slot", str(slot), "--recovery", private]
        with window(program, root, None, args=reverse, slot=slot) as resumed:
            assert resumed.initial == frame
            resumed.close()
    print("PASS workspace identity, two automatic slots, locked slot refusal, selections and restart")

    other = shutil.copytree(REF/"store", root/"second")
    with window(program, root, None, args=["--workspace", other, "--recovery", private]) as w:
        assert w.initial == original and (other/"sync-id").read_bytes() != raw
        w.key(46)
        w.close()
    with window(program, root, None, args=args) as w:
        assert w.initial == edited
        w.close()
    print("PASS identical thread IDs in separate stores keep independent drafts")

    projects(program, db, "save-layout", "11", "2")
    expected = baseline(program, root, db)
    with window(program, root, None, args=args) as w:
        assert w.initial != expected
        # Focus follows thread 2 to the second slot after the reorder.
        assert w.key(2, 4) != w.initial
        w.key(32)
        w.close()
    rows = session(program, private, b"list\n", identity)
    assert b"1 2 0 2 1 0 1\na" in rows and b"1 11 0 1 1 1 1\nd" in rows, rows
    projects(program, db, "save-layout", "11")
    with window(program, root, None, args=args) as w:
        w.key(18)
        w.close()
    parked = session(program, private, b"list\n", identity)
    assert b"1 2 0 2 1 0 1\na" in parked and b"1 11 0 1 2 2 2\nde" in parked, parked
    projects(program, db, "save-layout", "2")
    with window(program, root, None, args=args) as w:
        w.key(33)
        w.close()
    restored = session(program, private, b"list\n", identity)
    assert b"1 2 0 1 1 1 1\nf" in restored and b"1 11 0 1 2 2 2\nde" in restored, restored
    print("PASS reordered, parked and reopened drafts track threads and directed selections")


def rejected(program, root):
    db = shutil.copytree(REF/"store", root/"untouched")
    alias = root/"alias"
    alias.symlink_to(db)
    public = root/"public"
    public.mkdir()
    public.chmod(0o755)
    private = root/"uncreated"
    variants = [[p] for p in (alias/"drafts", db, db/"inside", public, root/"missing"/"leaf", "relative")]
    variants += [[private, "--slot", num] for num in ("0", "17", "-1")]
    variants += [[private, "--recovery", private], [private, "--thread", "2"]]
    for options in variants:
        p = subprocess.run([program, "--workspace", db, "--recovery", *options],
                           env={}, capture_output=True, timeout=10)
        assert p.returncode == 2 and not p.stdout and p.stderr, (options, p)
        assert not (db/"sync-id").exists() and not (db/"lock").exists()
    assert not private.exists() and not (db/"drafts").exists()
    (db/"sync-id").write_bytes(b"short")
    p = subprocess.run([program, "--workspace", db, "--recovery", private],
                       env={}, capture_output=True, timeout=10)
    assert p.returncode == 2 and b"invalid workspace identity" in p.stderr
    assert not private.exists() and (db/"sync-id").read_bytes() == b"short"
    print("PASS bad paths, aliases, slots and damaged workspace identity refused before draft creation")


if __name__ == "__main__":
    with tempfile.TemporaryDirectory(dir="/tmp") as folder:
        program = Path(sys.argv[1]).absolute()
        identity_race(program, Path(folder))
        rejected(program, Path(folder))
        sessions(program, Path(folder))
