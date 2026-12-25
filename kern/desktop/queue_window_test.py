"""Drive the standalone window and its durable send controller on a private socket."""
from pathlib import Path
import sys
import tempfile

from park_window_test import bind, click, mouse, offer, saved, transfer
from send_window_test import PEER, completed, drain, fixture, messages, next_frame, projects, send_key, window


def setup(program, root):
    db, args = fixture(program, root)
    peer = root/"queue-peer"
    # The original waits for a file. Subsequent requests include conversation context.
    peer.write_text(PEER.replace('assert letter == "a"', 'assert letter'))
    peer.chmod(0o700)
    return db, [*args[:-1], f"Claude={peer}"]


def paste(w, text):
    transfer(w, text)
    return next_frame(w)


def working(w, root):
    bind(w)
    offer(w)
    mouse(w)
    paste(w, b"original")
    send_key(w, 28)
    for _ in range(3):
        next_frame(w)
    for step in ("text", "activity"):
        (root/step).touch()
        next_frame(w)


def enqueue(w, text):
    draft = paste(w, text)
    assert send_key(w, 28) == draft
    queued = next_frame(w)
    assert queued != draft
    return queued


def reorder(program, root):
    db, args = setup(program, root)
    with window(program, root, None, args=args) as w:
        working(w, root)
        enqueue(w, b"third")
        enqueue(w, b"second")
        w.key(49, 12)
        w.key(103, 12)
        next_frame(w)
        paste(w, b"unfinished")
        w.key(3, 4)
        paste(w, b"other draft")
        (root/"reply").touch()
        completed(w)
        w.close()
    rows = messages(program, db)
    assert len(rows) == 6, rows
    for row, prompt in zip(rows[::2], (b"original", b"second", b"third"), strict=True):
        assert b'"user" "'+prompt+b'"' in row, row
    assert not projects(program, db, "messages", "62").splitlines()[1:]
    drafts = saved(program, db, args)
    assert b"3 61 0 1 10 10 10\nunfinished" in drafts, drafts
    assert b"3 62 0 2 11 11 11\nother draft" in drafts, drafts
    print("PASS reordered original, second, third in one thread, both newer drafts preserved")


def pause_restart(program, root):
    db, args = setup(program, root)
    with window(program, root, None, args=args) as w:
        working(w, root)
        running = enqueue(w, b"waiting")
        click(w, 585, 582)
        paused = next_frame(w)
        assert paused != running
        (root/"reply").touch()
        done = next_frame(w)
        w.ping()
        w.close()
    rows = messages(program, db)
    assert len(rows) == 2, rows
    with window(program, root, None, args=args) as w:
        assert done == w.initial
        mouse(w)
        w.key(25, 12)
        next_frame(w)
        send_key(w, 1)
        completed(w)
        w.close()
    assert saved(program, db, args).endswith(b"3 61 0 1 7 7 7\nwaiting")
    assert messages(program, db) == rows
    print("PASS paused queue survives restart without replay, Resume and Undo restore exact draft")


def withdrawal(program, root):
    db, args = setup(program, root)
    with window(program, root, None, args=args) as w:
        working(w, root)
        text = b"wrong thread"
        enqueue(w, text)
        send_key(w, 1)
        next_frame(w)
        # The two withdrawal responses can share one compositor frame.
        drain(w, lambda: any(text in f.read_bytes() for f in args[3].glob("*.desktop.1.ktb")))
        assert len(messages(program, db)) == 1
        (root/"reply").touch()
        completed(w)
        w.close()
    rows = messages(program, db)
    assert len(rows) == 2 and b"committed answer" in rows[1], rows
    assert saved(program, db, args).endswith(b"\n"+text)
    print("PASS Escape withdraws text without stopping the original turn")


def amendment(program, root):
    db, args = setup(program, root)
    with window(program, root, None, args=args) as w:
        working(w, root)
        enqueue(w, b"first")
        w.key(18, 12)
        next_frame(w)
        paste(w, b" cancelled")
        send_key(w, 1)
        w.key(18, 12)
        next_frame(w)
        paste(w, b" amended")
        send_key(w, 28)
        next_frame(w)
        w.key(25, 12)
        next_frame(w)
        (root/"reply").touch()
        completed(w)
        w.close()
    rows = messages(program, db)
    assert len(rows) == 4 and b'"user" "first amended"' in rows[2], rows
    print("PASS cancelled edit preserved the row, saved replacement dispatched once")


def fragmented(program, root):
    db, args = setup(program, root)
    text = b"a"*4077 + "🌐".encode() + b"b"*4200
    with window(program, root, None, args=args) as w:
        working(w, root)
        enqueue(w, text)
        send_key(w, 1)
        next_frame(w)
        next_frame(w)
        (root/"reply").touch()
        completed(w)
        w.close()
    assert saved(program, db, args).endswith(b"\n"+text)
    assert len(messages(program, db)) == 2
    print("PASS three fragments split a UTF-8 character, withdrawal restored every byte")


def stop_queued(program, root):
    db, args = setup(program, root)
    with window(program, root, None, args=args) as w:
        working(w, root)
        enqueue(w, b"waiting")
        click(w, 652, 582)
        next_frame(w)
        w.close()
    rows = messages(program, db)
    assert len(rows) == 2 and b'"error" "Stopped"' in rows[1], rows
    with window(program, root, None, args=args) as w:
        send_key(w, 1)
        completed(w)
        w.close()
    assert saved(program, db, args).endswith(b"\nwaiting")
    assert messages(program, db) == rows
    print("PASS stopping the original leaves its follow-up paused and recoverable")


def occupied(program, root):
    db, args = setup(program, root)
    with window(program, root, None, args=args) as w:
        working(w, root)
        enqueue(w, b"do not send")
        paste(w, b"in progress")
        send_key(w, 1)
        next_frame(w)
        w.key(25, 12)
        next_frame(w)
        click(w, 652, 582)
        next_frame(w)
        w.close()
    rows = messages(program, db)
    assert len(rows) == 2 and b'"error" "Stopped"' in rows[1], rows
    assert saved(program, db, args).endswith(b"\nin progress")
    with window(program, root, None, args=args) as w:
        for _ in b"in progress":
            send_key(w, 14)
        send_key(w, 1)
        completed(w)
        w.close()
    assert saved(program, db, args).endswith(b"\ndo not send")
    assert messages(program, db) == rows
    print("PASS occupied draft refused withdrawal, Stop kept one paused entry across restart")


def edit_other(program, root):
    db, args = setup(program, root)
    with window(program, root, None, args=args) as w:
        working(w, root)
        enqueue(w, b"later")
        enqueue(w, b"next")
        w.key(49, 12)
        w.key(103, 12)
        next_frame(w)
        paste(w, b"unsent")
        w.key(3, 4)
        paste(w, b"draft in second pane")
        click(w, 615, 617)
        next_frame(w)
        amended = paste(w, b" amended")
        (root/"reply").touch()
        assert next_frame(w) == amended
        assert w.key(44, 4) != amended
        assert w.key(44, 5) == amended
        assert len(messages(program, db)) == 2
        w.key(28, 4)
        assert next_frame(w) != amended
        w.key(25, 12)
        next_frame(w)
        click(w, 631, 582)
        drain(w, lambda: len(messages(program, db)) == 4)
        send_key(w, 1)
        next_frame(w)
        w.close()
    rows = messages(program, db)
    assert len(rows) == 4 and b'"user" "next amended"' in rows[2], rows
    assert not projects(program, db, "messages", "62").splitlines()[1:]
    drafts = saved(program, db, args)
    assert b"3 61 0 1 6 6 6\nunsent" in drafts, drafts
    assert b"3 62 0 2 20 20 20\ndraft in second pane" in drafts, drafts
    with window(program, root, None, args=args) as w:
        for _ in b"unsent":
            send_key(w, 14)
        send_key(w, 1)
        completed(w)
        w.close()
    assert b"3 61 0 1 5 5 5\nlater" in saved(program, db, args)
    assert messages(program, db) == rows
    print("PASS edit from another pane, reply during edit, explicit resume, both drafts and remaining row")


def close_edit(program, root):
    db, args = setup(program, root)
    with window(program, root, None, args=args) as w:
        working(w, root)
        enqueue(w, b"untouched")
        paste(w, b"draft")
        w.key(105, 1)
        w.key(18, 12)
        next_frame(w)
        paste(w, b" replacement")
        (root/"reply").touch()
        next_frame(w)
        w.close()
    assert saved(program, db, args).endswith(b"3 61 0 1 5 4 5\ndraft")
    with window(program, root, None, args=args) as w:
        send_key(w, 30)
        w.close()
    assert saved(program, db, args).endswith(b"\ndrafa")
    with window(program, root, None, args=args) as w:
        for _ in b"drafa":
            send_key(w, 14)
        send_key(w, 1)
        completed(w)
        w.close()
    assert saved(program, db, args).endswith(b"\nuntouched")
    assert len(messages(program, db)) == 2
    print("PASS closing the edit page preserved the paused original and backward draft selection")


def rejected_edit(program, root):
    db, args = setup(program, root)
    with window(program, root, None, args=args) as w:
        working(w, root)
        enqueue(w, b"original follow-up")
        paste(w, b"unrelated")
        w.key(18, 12)
        next_frame(w)
        for bad in (b"  ", b"/github issues", b"/brain run 1", b"$organize-threads"):
            w.key(30, 4)
            edited = paste(w, bad)
            click(w, 881, 699)
            refused = next_frame(w)
            assert refused[:4] != edited[:4]
            assert refused[1120*4*50:] == edited[1120*4*50:]
        click(w, 211, 701)
        w.key(44, 4)
        (root/"reply").touch()
        next_frame(w)
        w.close()
    assert b"unrelated" not in saved(program, db, args)
    with window(program, root, None, args=args) as w:
        send_key(w, 1)
        completed(w)
        w.close()
    assert saved(program, db, args).endswith(b"\noriginal follow-up")
    assert len(messages(program, db)) == 2
    print("PASS invalid replacements retained the editor, cancel restored composer undo history")


def failed_edit(program, root):
    db, args = setup(program, root)
    with window(program, root, None, args=args) as w:
        working(w, root)
        enqueue(w, b"original follow-up")
        w.key(18, 12)
        next_frame(w)
        (root/"reply").touch()
        next_frame(w)
        w.key(30, 4)
        intended = paste(w, b"keep this")
        transfer(w, b"bad\0text")
        w.ping()
        # Remove only the temporary fixture's checkpoint after the original
        # reply commits. The controller must reject the attempted overwrite.
        checkpoint, = args[3].glob("send.*.ktb")
        backup = root/"checkpoint"
        children = Path(f"/proc/{w.child.pid}/task/{w.child.pid}/children")
        assert len(children.read_text().split()) == 2
        checkpoint.rename(backup)
        send_key(w, 28)
        warning = next_frame(w)
        assert warning[:4] != intended[:4]
        assert warning[1120*4*50:] == intended[1120*4*50:]
        assert not checkpoint.exists() and len(children.read_text().split()) == 1
        backup.rename(checkpoint)
        send_key(w, 1)
        w.close()
    with window(program, root, None, args=args) as w:
        send_key(w, 1)
        completed(w)
        w.close()
    assert saved(program, db, args).endswith(b"\noriginal follow-up")
    assert len(messages(program, db)) == 2
    print("PASS rejected NUL paste and missing checkpoint kept proposed edit visible and original recoverable")


if __name__ == "__main__":
    for test in (reorder, pause_restart, withdrawal, amendment, fragmented, stop_queued, occupied,
                 edit_other, close_edit, rejected_edit, failed_edit):
        with tempfile.TemporaryDirectory() as folder:
            test(Path(sys.argv[1]).resolve(), Path(folder))
