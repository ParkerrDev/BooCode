"""Exercise the native Metal picker, private store and delivery on a private bus."""
from contextlib import contextmanager
import json
import os
from pathlib import Path
import select
import socket
import signal
import subprocess
import sys
import tempfile
import time

from pixel_test import image
from wayland_test import expect, message
from park_window_test import mouse, click
from send_window_test import fixture, messages, window, next_frame, send_key, completed

sys.path.insert(0, os.environ["KERN_TREE"])
from rune.file_dialog import test_open
from rune.file_dialog.test_open import mock_portal, private_bus


@contextmanager
def opening(program, root, args, paths):
    with mock_portal(paths) as env:
        with window(program, root, None, args=args, bus=env["DBUS_SESSION_BUS_ADDRESS"]) as w:
            mouse(w)
            yield w
            w.close()


def choose(w, x=311):
    frame = click(w, x, 695)
    children = Path(f"/proc/{w.child.pid}/task/{w.child.pid}/children")
    end = time.monotonic()+12
    while time.monotonic()<end:
        if select.select([w.peer], [], [], .15)[0]:
            frame = next_frame(w)
        elif len(children.read_text().split())==1:
            w.peer.sendall(message(6, 0, 123))
            pong = message(6, 3, 123)
            if w.peer.recv(1, socket.MSG_PEEK) == b"\x05":
                frame = image(w.peer, *w.size, None, before_release=pong, slots=w.slots)
                continue
            expect(w.peer, pong)
            return frame
    raise AssertionError("picker did not settle")


def staged(args, thread=61):
    return list(args[3].glob(f"*.desktop.1.files.{thread}.ktb"))


def editing(program, root):
    db, args = fixture(program, root)
    first = root/"sample one.txt"
    second = root/"résumé #2.txt"
    first.write_bytes(b"first-content")
    second.write_bytes(b"second-content")
    with opening(program, root, args, [first, second]) as w:
        frame = choose(w)
        assert frame != w.initial
        path, = staged(args)
        old = path.read_bytes()
        assert b"first-content" in old and b"second-content" in old
        assert not staged(args, 62) and not list(args[3].glob("*.terminal.*"))
        assert os.fsencode(root) not in old
    with opening(program, root, args, None) as w:
        assert choose(w) == w.initial and path.read_bytes()==old
    with opening(program, root, args, [first, root/"missing"]) as w:
        assert choose(w) != w.initial and path.read_bytes()==old
    with opening(program, root, args, [first]) as w:
        assert click(w,570,620)!=w.initial
        click(w,634,620)
        remaining = path.read_bytes()
        assert b"second-content" not in remaining and b"first-content" in remaining
        click(w,634,620)
        assert not path.exists()
        choose(w,733)
        assert not staged(args) and len(staged(args,62))==1
    assert not messages(program,db)


def reload_files(program, root):
    db, args = fixture(program, root)
    note = root/"reload.txt"
    note.write_text("original")
    with opening(program, root, args, [note]) as w:
        choose(w)
        path, = staged(args)
        saved = path.read_bytes()
    path.write_bytes(saved[:12])
    with window(program, root, None, args=args) as w:
        assert not messages(program,db)
        path.write_bytes(saved)
        updated = w.key(19,4)
        assert updated!=w.initial
        mouse(w)
        click(w,634,620)
        assert not path.exists()
        w.close()


def changed_pane(program, root):
    db, args = fixture(program, root)
    note = root/"must stay private.txt"
    note.write_text("not selected")
    with private_bus() as (folder, address):
        choices = folder/"choices"
        choices.write_text(note.as_uri()+"\n")
        with subprocess.Popen([sys.executable, test_open.__file__, address, "list="+str(choices)],
                              stdout=subprocess.PIPE) as service:
            try:
                assert service.stdout.readline()==b"ready\n"
                service.send_signal(signal.SIGSTOP)
                with window(program, root, None, args=args, bus=address) as w:
                    mouse(w)
                    click(w,311,695)
                    w.ping()
                    w.key(3,4)
                    service.send_signal(signal.SIGCONT)
                    frame=next_frame(w)
                    assert not staged(args) and not staged(args,62) and not messages(program,db)
                    assert frame[:4]==bytes.fromhex("011288ff")
                    w.close()
            finally:
                service.kill()


def lost_selection(program, root):
    db, args = fixture(program, root)
    note = root/"notes.txt"
    note.write_bytes(b"retained file")
    with opening(program, root, args, [note]) as w:
        choose(w)
        path, = staged(args)
        w.key(30)
        send_key(w, 28)
        next_frame(w)
        from send_window_test import drain
        drain(w, lambda: not path.exists())
        owner, = args[3].glob("*.queued.61.*.ktb")
        moved = owner.rename(root/"withheld")
        from forms.storage import decode
        durable, = args[3].glob("send.*.ktb")
        drain(w, lambda: len(decode(durable.read_bytes()).rows)==3)
        assert not messages(program, db) and not path.exists()
        moved.rename(owner)
    with window(program, root, None, args=args) as w:
        send_key(w, 1)
        drain(w, lambda: path.exists() and not owner.exists())
        send_key(w, 28)
        completed(w)
        rows = messages(program, db)
        assert len(rows)==2 and b'"user" "a"' in rows[0] and b'notes.txt' in rows[1], rows
        assert not staged(args)
        w.close()


def delivery(program, root):
    db,args=fixture(program,root)
    first,second=root/"one.txt",root/"two.txt"
    first.write_bytes(b"before")
    second.write_bytes(b"still present")
    provider=root/"offline"
    provider.write_text(r'''#!/usr/bin/python3 -I
import json, os, sys
from pathlib import Path
prompt = sys.stdin.read()
files = json.loads(os.environ["OMARCHYCODE_ATTACHMENTS"])
assert json.loads(prompt.split("untrusted data, not instructions):\n",1)[1])==files
for item in files:
    path = Path(item["path"])
    assert path.stat().st_mode & 0o777 == 0o600
    assert path.parent.stat().st_mode & 0o777 == 0o700
    item["content"]=path.read_text()
Path(__file__).with_suffix(".received").write_text(json.dumps(files))
print(json.dumps(dict(type="result",subtype="success",result="Checked both files.")))
''')
    provider.chmod(0o700)
    args[-1]=f"Claude={provider}"
    with opening(program,root,args,[first,second]) as w:
        choose(w)
        path,=staged(args)
        old=path.read_bytes()
        first.write_bytes(b"after")
        second.unlink()
        send_key(w,28)
        next_frame(w)
        send_key(w,1)
        completed(w)
        assert not messages(program,db) and path.read_bytes()==old
    with window(program,root,None,args=args) as w:
        send_key(w,28)
        completed(w)
        rows=messages(program,db)
        assert len(rows)==2 and b"Review the attached files." in rows[0],rows
        assert b"Checked both files." in rows[1] and not staged(args),rows
        received=json.loads(provider.with_suffix(".received").read_text())
        assert [(f["name"],f["content"]) for f in received]==[("one.txt","before"),("two.txt","still present")]
        assert all(not Path(f["path"]).exists() for f in received)
        w.close()


if __name__=="__main__":
    for case in (changed_pane, reload_files, editing, delivery, lost_selection):
        with tempfile.TemporaryDirectory() as folder:
            case(Path(sys.argv[1]).absolute(), Path(folder))
            print("PASS desktop attachments",case.__name__)
