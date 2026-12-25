"""Drive the single-file chooser over a private bus and inspect recovered text."""
from pathlib import Path
import sys
import tempfile

from attachment_window_test import choose, fixture, mock_portal, mouse, staged, window
from park_window_test import saved


def check(program, path, expected, *, offline=False, undo=False, second=False):
    with tempfile.TemporaryDirectory() as folder:
        root = Path(folder)
        db, args = fixture(program, root)
        if offline:
            args = args[:4]
        choices = None if path is None else [root/path, root/"ignored"]
        with mock_portal(choices, single=True) as env:
            with window(program, root, None, args=args, bus=env["DBUS_SESSION_BUS_ADDRESS"]) as w:
                mouse(w)
                if undo:
                    before = w.key(30)
                frame = choose(w, 768 if second else 346)
                if undo:
                    assert frame != before
                    assert w.key(44, 4) == before
                if choices is None:
                    assert frame == w.initial
                w.close()
        rows = saved(program, db, args)
        if expected:
            thread = 62 if second else 61
            assert f"3 {thread} ".encode() in rows and rows.split(b"\n", 3)[3] == expected.encode(), rows
        else:
            assert rows.endswith(b"rows 0 0\n"), rows
        assert not staged(args) and not staged(args, 62)
        print("PASS path", repr(path), "offline", offline, "undo", undo, "second", second)


def main(program):
    check(program, 'project/sub/a "b"\\c', ' "sub/a \\"b\\"\\\\c" ', offline=True)
    check(program, 'project/夏 e\u0301', ' "夏 e\\u{301}" ', second=True)
    check(program, '/tmp/outside project', ' "/tmp/outside project" ')
    check(program, 'project/undo', 'a', undo=True)
    check(program, None, '')
    check(program, 'project/bad\nname', '')
    check(program, 'project/bad\u0085name', '')


if __name__ == "__main__":
    main(Path(sys.argv[1]).resolve())
