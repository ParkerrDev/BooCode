"""Exercise the native blank provider selector without any external account."""
from pathlib import Path
import subprocess
import sys
import tempfile

from attachment_window_test import opening, choose
from forms.storage import decode, encode
from forms.table import Table
from park_window_test import mouse, click, saved, session
from send_window_test import fixture, window, send_key, next_frame, completed

def provider(program, db, args, slot=1):
    report = session(program, args[3], b"preview-view\n", (db/"sync-id").read_bytes().hex(), slot)
    frame = report.split(b"\n", 2)[2]
    assert len(frame) >= 120
    focus = int.from_bytes(frame[:8], "little")
    for start in range(40, len(frame), 80):
        if int.from_bytes(frame[start+28:start+32], "little") == focus:
            count = int.from_bytes(frame[start+24:start+28], "little")
            return frame[start+32:start+32+count]
    raise AssertionError(report)

def options(program, db):
    return subprocess.check_output([program.with_name("projects"), db, "blank-providers"], timeout=10)

def disable(db, *names):
    path = db / "disabled.ktb"
    cols = decode(path.read_bytes()).columns
    path.write_bytes(encode(Table(cols, tuple((i, n) for i, n in enumerate(names, 1)))))

def profiles(program, root, count=1):
    db, args = fixture(program, root, ids=tuple(range(61, 61+count)))
    args += ["--delivery", f"Codex={program.with_name('local-echo')}"]
    return db, args

def offline(program, root):
    db, args = profiles(program, root)
    with window(program, root, None, args=args[:4]) as w:
        w.key(49, 4)
        typed = w.key(30)
        assert w.key(38, 4) != typed
        w.key(48)
        w.close()
    assert provider(program, db, args) == b""
    assert saved(program, db, args).endswith(b"\nab")
    shared = (db/"log.ktl").read_bytes()
    with window(program, root, None, args=args) as w:
        before = w.initial
        menu = w.key(38, 4)
        assert w.key(106) != menu
        assert w.key(1) == before
        w.close()
    assert provider(program, db, args) == b""
    with window(program, root, None, args=args) as w:
        assert w.key(28) == menu
        w.key(106)
        selected = w.key(28)
        w.close()
    assert provider(program, db, args) == b"Claude"
    assert (db/"log.ktl").read_bytes() == shared
    with window(program, root, None, args=args) as w:
        assert w.initial == selected
        send_key(w, 28)
        next_frame(w)
        send_key(w, 1)
        completed(w)
        w.close()
    assert saved(program, db, args).endswith(b"\nab")
    print("ok   offline text, empty provider after restart, explicit keyboard choice, first-send Undo")

def controls(program, root, slot=1):
    db, args = profiles(program, root)
    args += ["--slot", str(slot)]
    with window(program, root, None, args=args, slot=slot) as w:
        mouse(w)
        w.key(49, 4)
        w.key(30)
        w.close()
    assert provider(program, db, args, slot) == b"Codex"
    shared = (db/"log.ktl").read_bytes()
    with window(program, root, None, args=args, slot=slot) as w:
        mouse(w)
        start = w.initial
        opened = click(w, 968, 455)
        assert opened != start
        chosen = click(w, 433, 455)
        assert chosen != start
        w.key(48)
        w.key(38, 4)
        w.key(105)
        w.key(28)
        w.key(44, 4)
        w.close()
    assert provider(program, db, args, slot) == b"Codex"
    state = session(program, args[3], b"list\n", (db/"sync-id").read_bytes().hex(), slot)
    assert state.endswith(b"\na"),state
    assert shared == (db/"log.ktl").read_bytes()
    print("ok   preset order, provider click, keyboard return and retained undo, session", slot)

def stale(program, root):
    db, args = profiles(program, root)
    assert options(program, db) == bytes([2, 1, 4, 3])
    with window(program, root, None, args=args) as w:
        w.key(49, 4)
        w.key(30)
        w.key(38, 4)
        w.key(106)
        disable(db, "Claude")
        w.key(28)
        w.close()
    assert options(program, db) == bytes([2, 4, 3, 0])
    assert provider(program, db, args) == b"Codex"
    assert saved(program, db, args).endswith(b"\na")
    disable(db, "Codex", "Claude", "Grok", "OpenCode")
    assert options(program, db) == bytes(4)
    with window(program, root, None, args=args) as w:
        w.key(38, 4)
        w.key(48)
        w.close()
    assert saved(program, db, args).endswith(b"\nab")
    print("ok   stale profile refusal and empty picker preserve draft and selection")

def files(program, root):
    db, args = profiles(program, root, 2)
    with window(program, root, None, args=args) as w:
        w.key(49, 4)
        w.key(30)
        w.close()
    source = root / "file.txt"
    source.write_bytes(b"original contents")
    with opening(program, root, args, [source]) as w:
        choose(w)
        selected, = args[3].glob("*.blank.*")
        before = selected.read_bytes()
        source.unlink()
        w.key(38, 4)
        w.key(106)
        w.key(28)
        assert selected.read_bytes() == before
    assert provider(program, db, args) == b"Claude"
    assert saved(program, db, args).endswith(b"\na")
    assert b"original contents" in selected.read_bytes()
    print("ok   file selection unchanged after provider change and deletion of source")

if __name__ == "__main__":
    program = Path(sys.argv[1]).resolve()
    for case in (offline, controls, lambda p,d: controls(p,d,2), stale, files):
        with tempfile.TemporaryDirectory() as tmp:
            case(program, Path(tmp))
