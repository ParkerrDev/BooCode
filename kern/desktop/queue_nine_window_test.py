"""Exercise the ninth recovery slot on a private Wayland peer with an offline provider."""
from pathlib import Path
import sys
import tempfile

import os
sys.path.insert(0, os.environ["KERN_TREE"])
from forms.storage import decode
from queue_window_test import click, drain, enqueue, messages, next_frame, paste, saved, setup, window, working

TAIL = tuple(f"queued {i}" for i in range(8))


def paused(args, texts):
    path, = args[3].glob("send.*.ktb")
    rows = decode(path.read_bytes()).rows
    queue = rows[2:]
    assert tuple(row[-1] for row in queue) == texts
    for i, row in enumerate(queue):
        assert row[5:9] == (1, 61, 3, i+1) and row[11:14] == ("", 0, 0)
    return rows[1], queue


def nine(program, root):
    # desktop/src/outbox/tests/countdown.rs undo_has_room_beside_eight_paused_followups
    db, args = setup(program, root)
    with window(program, root, None, args=args) as w:
        working(w, root)
        for text in TAIL:
            enqueue(w, text.encode())
        click(w, 585, 582)
        next_frame(w)
        (root/"reply").touch()
        next_frame(w)
        w.ping()
        history = messages(program, db)
        assert len(history) == 2 and b'"user" "original"' in history[0]
        assert b"committed answer" in history[1]
        _, tail = paused(args, TAIL)
        assert all(len(row[9]) == len(row[10]) == 64 for row in tail)

        draft = paste(w, b"wrong thread")
        click(w, 653, 695)
        w.peer.settimeout(2)
        try:
            held = next_frame(w)
        except TimeoutError as error:
            raise AssertionError("first send refused beside eight paused follow-ups") from error
        finally:
            w.peer.settimeout(10)
        assert held != draft
        owner, _ = paused(args, TAIL)
        assert owner[8] > 0 and owner[-1] == "wrong thread"
        paste(w, b"new draft")
        click(w, 557, 620)
        drain(w, lambda: len(decode(next(args[3].glob("send.*.ktb")).read_bytes()).rows) == 11)
        assert messages(program, db) == history
        w.close()
    with window(program, root, None, args=args, size=(1420, 900)) as w:
        w.ping()
        w.close()
    assert saved(program, db, args).endswith(b"3 61 0 1 9 9 9\nnew draft")
    editor, queue = paused(args, ("wrong thread", *TAIL))
    assert not editor[8] and queue[0][9:11] == ("", "")
    assert tuple(row[9:] for row in tail) == tuple(row[9:] for row in queue[1:])
    assert messages(program, db) == history
    print("PASS undo_has_room_beside_eight_paused_followups, paused nine, separate newer draft, two messages")


if __name__ == "__main__":
    with tempfile.TemporaryDirectory() as tmp:
        nine(Path(sys.argv[1]).resolve(), Path(tmp))
