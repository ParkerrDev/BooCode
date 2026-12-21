"""Protect unreadable sessions and volatile edits on a private Wayland socket."""
import os
from pathlib import Path
import subprocess
import sys
import tempfile

from park_window_test import bind, click, contents, message, mouse, offer, transfer, window
from private_window_test import close_prompt, confirm_discard
from send_window_test import fixture


def damaged(program, root):
    db, args = fixture(program, root, ids=(61,))
    with window(program, root, None, args=args) as w:
        w.close()
    identity = (db/"sync-id").read_bytes().hex()
    path = args[3]/f"{identity}.desktop.1.ktb"
    path.write_bytes(b"{invalid")
    path.chmod(0o600)
    return db, args, path


def reference(program, root):
    # desktop/src/tests.rs unreadable_session_is_not_overwritten_when_closing
    db, args, path = damaged(program, root)
    before = contents(db)
    with window(program, root, None, args=args, size=(1420, 900)) as w:
        bind(w)
        offer(w)
        mouse(w)
        transfer(w, b"Do not discard")
        edited = w.frame()
        assert edited != w.initial
        dialog = close_prompt(w)
        assert dialog != edited
        assert click(w, 688, 514) == edited
        w.key(30, 4)
        transfer(w, b"Do not discard")
        assert w.frame() == edited
        assert path.read_bytes() == b"{invalid"
        assert close_prompt(w) == dialog
        assert close_prompt(w) == dialog
        assert w.key(30) == dialog
        assert w.key(1) == edited
        assert close_prompt(w) == dialog
        assert b"invalid file size" in confirm_discard(w)
    assert path.read_bytes() == b"{invalid" and contents(db) == before
    print("PASS unreadable session, exact draft after Keep working, repeat close ignored, discard preserves bytes")


def guard(program, root):
    db, args, path = damaged(program, root)
    before = contents(db)
    with window(program, root, None, args=args) as w:
        with window(program, root, None, args=args+["--slot","1"], refused=True) as err:
            assert b"session in use" in err
        mouse(w)
        draft = w.key(30)
        for key, mods in ((20,4), (49,4), (19,4), (28,0)):
            assert w.key(key, mods) == draft
        dialog = close_prompt(w)
        assert w.key(28) == draft
        assert close_prompt(w) == dialog
        assert w.key(15) != dialog
        w.peer.sendall(message(11, 3, 4, 5, 28, 1))
        out, err = w.child.communicate(timeout=10)
        assert w.child.returncode == 75 and not out and b"invalid file size" in err, err
    assert contents(db) == before and path.read_bytes() == b"{invalid"
    assert not list(args[3].glob("*.pending"))
    path.unlink()
    with window(program, root, None, args=args+["--slot","1"]) as w:
        w.key(30)
        w.close()
    assert path.read_bytes().startswith(b"KTB1")
    print("PASS protected slot excludes another window, send and layout writes blocked, lock reusable on exit")


def compact(program, root):
    _, args, path = damaged(program, root)
    with window(program, root, None, args=args, size=(320, 240)) as w:
        mouse(w)
        draft = w.key(30)
        panel = close_prompt(w)
        assert click(w, 2, 2) == panel
        assert click(w, 90, 184) == draft
        assert close_prompt(w) == panel
        assert b"invalid file size" in confirm_discard(w)
    assert path.read_bytes() == b"{invalid"
    print("PASS minimum-size dialog, outside click ignored and both buttons reachable")


def checksum(program, root):
    db, args, path = damaged(program, root)
    path.unlink()
    with window(program, root, None, args=args) as w:
        w.key(30)
        w.close()
    broken = bytearray(path.read_bytes())
    broken[-1] ^= 1
    path.write_bytes(broken)
    with window(program, root, None, args=args) as w:
        mouse(w)
        edited = w.key(48)
        panel = w.key(16, 4)
        assert edited != panel and w.key(16, 4) == panel
        assert w.key(1) == edited
        assert close_prompt(w) == panel
        assert b"checksum" in confirm_discard(w)
    assert path.read_bytes() == broken
    print("PASS damaged checksum, Ctrl+Q, Escape and confirmed close preserve original bytes")


def unsafe(program, root):
    db, args, path = damaged(program, root)
    original = path.with_suffix(".original")
    path.rename(original)
    path.symlink_to(original)
    with window(program, root, None, args=args, refused=True) as err:
        assert b"regular session file" in err
    path.unlink()
    os.link(original, path)
    with window(program, root, None, args=args, refused=True) as err:
        assert b"unsafe session file" in err
    original.unlink()
    path.chmod(0o644)
    with window(program, root, None, args=args, refused=True) as err:
        assert b"unsafe session file" in err
    path.chmod(0o600)
    identity = (db/"sync-id").read_bytes().hex()
    result = subprocess.run([program.with_name("session"), args[3], identity, "desktop", "1", "panes"],
                            input=b"protect\nclear 0 3 61 0 1\n", env={}, capture_output=True, timeout=10)
    assert result.returncode == 2 and result.stdout == b"reserved 1\nprotected\n", result
    assert b"protected session is read only" in result.stderr and path.read_bytes() == b"{invalid"
    print("PASS unsafe session paths refused, guard worker rejects writes")


if __name__ == "__main__":
    for test in (reference, guard, compact, checksum, unsafe):
        with tempfile.TemporaryDirectory() as directory:
            test(Path(sys.argv[1]).resolve(), Path(directory))
