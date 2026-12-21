"""Drive first-turn Undo and Send now on the private Wayland socket."""
from pathlib import Path
import sys
import tempfile
import time

from park_window_test import mouse, saved
from send_window_test import completed, fixture, message, messages, next_frame, send_key, window


def check(program, root):
    db, args = fixture(program, root.resolve())
    with window(program, root, None, args=args) as w:
        mouse(w)
        draft = send_key(w, 30)
        send_key(w, 28)
        held = next_frame(w)
        assert draft != held and not messages(program, db)

        def down(x):
            w.peer.sendall(message(7, 0, 9, 8, x*256, 620*256) + message(7, 3, 10, 11, 272, 1))
            w.ping()

        def up():
            w.peer.sendall(message(7, 3, 12, 13, 272, 0))
            return next_frame(w)

        down(557)
        up()
        completed(w)
        assert not messages(program, db)
        send_key(w, 28)
        assert next_frame(w) == held

        # The same coordinates belong to a different send after cancellation.
        down(631)
        send_key(w, 1)
        completed(w)
        send_key(w, 28)
        assert next_frame(w) == held
        assert up() == held
        w.ping()
        assert not messages(program, db)

        down(631)
        start = time.monotonic()
        up()
        next_frame(w)
        assert time.monotonic()-start < 3
        completed(w)
        w.close()
    rows = messages(program, db)
    assert len(rows) == 2 and b'"user" "a"' in rows[0] and b"Local echo: a" in rows[1], rows
    assert not saved(program, db, args).endswith(b"\na")
    print("PASS first Undo, stale Send now ignored, fresh Send now released once")


if __name__ == "__main__":
    with tempfile.TemporaryDirectory() as tmp:
        check(Path(sys.argv[1]).resolve(), Path(tmp))
