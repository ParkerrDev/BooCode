"""Drive desktop queue ownership over private Wayland, portal and provider pipes."""
from contextlib import contextmanager
import json
from pathlib import Path
import sys
import tempfile

from wayland_test import message
from attachment_window_test import mock_portal, staged
from park_window_test import click, mouse, saved
from queue_window_test import working, paste, setup, enqueue
from send_window_test import completed, drain, messages, next_frame, send_key, window

CAPTURE = '''
import os
files=json.loads(os.environ.get("OMARCHYCODE_ATTACHMENTS","[]"))
if files:
    assert json.loads(letter.split("untrusted data, not instructions):\\n",1)[1])==files
for item in files:
    path=Path(item["path"])
    assert path.stat().st_mode & 0o777 == 0o600
    item["data"]=path.read_text()
with Path(__file__).with_name("received").open("a") as record:
    print(json.dumps(files),file=record)
'''


def fixture(program, root):
    db, args = setup(program, root)
    provider = root/"queue-peer"
    provider.write_text(provider.read_text().replace('gate("text")', CAPTURE+'\ngate("text")'))
    note = root/"note.txt"
    note.write_bytes(b"queued only")
    return db, args, note


def received(root):
    rows = [json.loads(line) for line in (root/"received").read_text().splitlines()]
    assert all(not Path(f["path"]).exists() for row in rows for f in row)
    return [[(f["name"], f["data"]) for f in row] for row in rows]


def queued(args):
    return list(args[3].glob("*.desktop.1.queued.61.*.ktb"))


@contextmanager
def active(program, root, args, files):
    with mock_portal(files) as env:
        with window(program, root, None, args=args, bus=env["DBUS_SESSION_BUS_ADDRESS"]) as w:
            working(w, root)
            yield w
            w.close()


def attach(w, args):
    click(w,311,695)
    next_frame(w)
    path, = staged(args)
    return path.read_bytes()


def submit(w, args, text):
    before = attach(w, args)
    if text:
        paste(w,text)
    send_key(w,28)
    frame = next_frame(w)
    assert not staged(args), (queued(args), frame[:4])
    image, = queued(args)
    assert image.read_bytes()==before
    return image


def undo_occupied(program, root):
    # desktop/src/outbox/tests.rs:108
    db, args, note = fixture(program, root)
    with active(program, root, args, [note]) as w:
        path = submit(w,args,b"queued")
        original = path.read_bytes()
        paste(w,b"still writing")
        (root/"reply").touch()
        next_frame(w)
        click(w,557,620)
        paused = next_frame(w)
        w.ping()
        assert not staged(args) and path.read_bytes()==original
        assert len(messages(program,db))==2
    assert saved(program,db,args).endswith(b"\nstill writing")
    with window(program,root,None,args=args) as w:
        assert paused==w.initial
        assert len(messages(program,db))==2 and path.read_bytes()==original
        w.key(25,12)
        next_frame(w)
        completed(w)
        w.close()
    rows=messages(program,db)
    assert len(rows)==4 and b'"user" "queued"' in rows[2], rows
    assert received(root)==[[],[("note.txt","queued only")]]
    assert not queued(args) and not staged(args)
    assert saved(program,db,args).endswith(b"\nstill writing")


def withdraw(program,root):
    db,args,note=fixture(program,root)
    with active(program,root,args,[note]) as w:
        path=submit(w,args,b"unsubmitted")
        before=path.read_bytes()
        note.unlink()
        send_key(w,1)
        next_frame(w)
        drain(w,lambda: bool(staged(args)) and not queued(args))
        draft,=staged(args)
        assert draft.read_bytes()==before and not queued(args)
        (root/"reply").touch()
        completed(w)
    assert saved(program,db,args).endswith(b"\nunsubmitted")
    assert len(messages(program,db))==2 and received(root)==[[]]
    with window(program,root,None,args=args) as w:
        send_key(w,28)
        completed(w)
        w.close()
    assert received(root)==[[],[("note.txt","queued only")]]
    assert not queued(args) and not staged(args)


def edit_reorder(program,root):
    db,args,note=fixture(program,root)
    second=root/"résumé.txt"
    second.write_text("a second file")
    with active(program,root,args,[note,second]) as w:
        enqueue(w,b"last")
        path=submit(w,args,b"question")
        before=path.read_bytes()
        note.write_text("changed")
        second.unlink()
        w.key(49,12)
        w.key(103,12)
        next_frame(w)
        paste(w,b"unrelated")
        w.key(18,12)
        next_frame(w)
        paste(w,b" amended")
        send_key(w,28)
        next_frame(w)
        assert path.read_bytes()==before
        w.key(25,12)
        next_frame(w)
        (root/"reply").touch()
        completed(w)
    rows=messages(program,db)
    assert len(rows)==6 and b'"question amended"' in rows[2] and b'"last"' in rows[4],rows
    assert received(root)==[[],[("note.txt","queued only"),("résumé.txt","a second file")],[]]
    assert saved(program,db,args).endswith(b"\nunrelated")
    assert not staged(args) and not queued(args)


def held_edit(program,root):
    db,args,note=fixture(program,root)
    with active(program,root,args,[note]) as w:
        enqueue(w,b"hold me")
        path=submit(w,args,b"ask")
        original=path.read_bytes()
        paste(w,b"unrelated")
        (root/"reply").touch()
        next_frame(w)
        w.key(18,12)
        next_frame(w)
        paste(w,b" twice")
        send_key(w,28)
        next_frame(w)
    assert len(messages(program,db))==2
    assert saved(program,db,args).endswith(b"\nunrelated")
    assert path.read_bytes()==original
    with window(program,root,None,args=args) as w:
        w.key(25,12)
        next_frame(w)
        completed(w)
        w.close()
    rows=messages(program,db)
    assert len(rows)==6 and b'"hold me"' in rows[2] and b'"ask twice"' in rows[4],rows
    assert received(root)==[[],[],[("note.txt","queued only")]]
    assert not queued(args) and not staged(args)


def blank_restart(program,root):
    db,args,note=fixture(program,root)
    with active(program,root,args,[note]) as w:
        path=submit(w,args,b"")
        note.unlink()
        (root/"reply").touch()
        next_frame(w)
    assert path.exists() and len(messages(program,db))==2
    with window(program,root,None,args=args) as w:
        w.key(25,12)
        next_frame(w)
        completed(w)
        w.close()
    rows=messages(program,db)
    assert len(rows)==4 and b'"Review the attached files."' in rows[2],rows
    assert received(root)==[[],[("note.txt","queued only")]]
    assert not staged(args) and not queued(args)


def held_withdraw(program,root):
    db,args,note=fixture(program,root)
    text=" \u3000 ".encode()
    with active(program,root,args,[note]) as w:
        path=submit(w,args,text)
        before=path.read_bytes()
        (root/"reply").touch()
        next_frame(w)
        send_key(w,1)
        completed(w)
    draft,=staged(args)
    assert draft.read_bytes()==before and not queued(args)
    assert len(messages(program,db))==2 and received(root)==[[]]
    assert saved(program,db,args).endswith(b"\n"+text)


def no_downgrade(program,root):
    db,args,note=fixture(program,root)
    with active(program,root,args,[note]) as w:
        path=submit(w,args,b"must include note")
        moved=path.rename(root/"missing")
        (root/"reply").touch()
        next_frame(w)
        next_frame(w)
        drain(w, lambda: True)
        assert len(messages(program,db))==2 and received(root)==[[]]
        assert not staged(args)
        moved.rename(path)
    with window(program,root,None,args=args) as w:
        w.key(25,12)
        next_frame(w)
        completed(w)
        w.close()
    rows=messages(program,db)
    assert len(rows)==4 and b'"must include note"' in rows[2],rows
    assert received(root)==[[],[("note.txt","queued only")]]


def file_draft(program,root):
    db,args,note=fixture(program,root)
    with active(program,root,args,[note]) as w:
        path=submit(w,args,b"question")
        original=path.read_bytes()
        note.write_text("unrelated file")
        draft=attach(w,args)
        assert original!=draft
        (root/"reply").touch()
        next_frame(w)
        send_key(w,1)
        next_frame(w)
        assert path.read_bytes()==original
    assert len(messages(program,db))==2
    with window(program,root,None,args=args) as w:
        w.key(25,12)
        next_frame(w)
        completed(w)
        w.close()
    other,=staged(args)
    assert other.read_bytes()==draft and not queued(args)
    assert received(root)==[[],[("note.txt","queued only")]]


def fragments(program,root):
    db,args,note=fixture(program,root)
    data=b"a"*4009+"🌐".encode()+b"b"*5000
    with active(program,root,args,[note]) as w:
        path=submit(w,args,data)
        before=path.read_bytes()
        send_key(w,1)
        next_frame(w)
        drain(w,lambda: bool(staged(args)) and not queued(args))
        draft,=staged(args)
        assert draft.read_bytes()==before and not queued(args)
        (root/"reply").touch()
        completed(w)
    assert saved(program,db,args).endswith(b"\n"+data)
    assert len(messages(program,db))==2


def delayed_withdraw(program, root):
    # desktop/src/outbox/tests/countdown.rs:218
    db, args, note = fixture(program, root)
    with active(program, root, args, [note]) as w:
        enqueue(w,b"alpha")
        enqueue(w,b"beta")
        w.peer.sendall(message(7,0,9,8,653*256,620*256)+message(7,3,10,11,272,1))
        w.ping()
        w.key(108,12)
        next_frame(w)
        w.peer.sendall(message(7,3,12,13,272,0))
        next_frame(w)
        w.ping()
        (root/"reply").touch()
        completed(w)
    rows = messages(program,db)
    assert len(rows)==6 and b'"user" "beta"' in rows[2] and b'"user" "alpha"' in rows[4], rows
    drafts = saved(program,db,args)
    assert b"alpha" not in drafts and b"beta" not in drafts, drafts


def run(program, cases):
    for case in cases:
        with tempfile.TemporaryDirectory() as tmp:
            case(program,Path(tmp))
            print("PASS desktop queued attachments",case.__name__,flush=True)


if __name__=="__main__":
    cases = [undo_occupied, withdraw, edit_reorder, held_edit, blank_restart,
             held_withdraw, no_downgrade, file_draft, fragments, delayed_withdraw]
    run(Path(sys.argv[1]).resolve(), [test for test in cases if len(sys.argv)==2 or test.__name__ in sys.argv[2:]])
