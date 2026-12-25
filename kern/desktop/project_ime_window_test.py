"""Exercise project text input and verify composition stays out of chat."""
from pathlib import Path
import sys
import tempfile

from ime_hold_window_test import TextInput, fixture, message, string, window
from park_window_test import saved


def key(code, mods=0):
    return (message(11, 4, 2, mods, 0, 0, 0) + message(11, 3, 4, 5, code, 1)
            + message(11, 3, 6, 7, code, 0))


def check(program):
    with tempfile.TemporaryDirectory() as d:
        root = Path(d)
        db, args = fixture(program, root, ids=(61,))
        with window(program, root, None, args=args) as w:
            w.key(48)
            w.key(24, 4)
            w.key(30)
            ti = TextInput(w)
            text = '夏'.encode()
            w.peer.sendall(message(16, 2, string(text), len(text), len(text)) + message(16, 5, ti.serial))
            ti.hold(.4)
            assert ti.context == b'a' and ti.frames > 0, (ti.context, ti.frames)
            w.peer.sendall(message(16, 3, string(text)) + message(16, 5, ti.serial))
            ti.hold(.4)
            assert ti.context == b'a' + text, ti.context
            w.peer.sendall(key(44, 4))
            ti.hold(.4)
            # Rust commit_composed appends to the open typing group.
            assert ti.context == b'', ti.context
            w.peer.sendall(key(15))
            ti.hold(.4)
            assert ti.context == b'', ti.context
            w.peer.sendall(message(16, 3, string(text)) + message(16, 5, ti.serial))
            ti.hold(.4)
            assert ti.context == text, ti.context
            w.peer.sendall(key(1))
            ti.hold(.4)
            assert ti.context == b'b', ti.context
            w.peer.sendall(message(16, 1, 8))
            ti.hold(.3)
            w.close()
        rows = saved(program, db, args)
        assert rows.endswith(b'\nb') and text not in rows, rows
        print("PASS project composition, commit and undo, second field, draft isolation")


if __name__ == '__main__':
    check(Path(sys.argv[1]).resolve())
