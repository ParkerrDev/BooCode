"""Thread actions on an isolated display and a local workspace."""
import os
import struct
import subprocess
import sys
import tempfile
from pathlib import Path

sys.path.insert(0, os.environ["KERN_TREE"])
from clipboard_window_test import TEXT, UTF8, bind, expect, message, read_copy, request, string
from forms.storage import decode, encode
from forms.table import Table
from park_window_test import mouse, saved
from private_window_test import window
from workspace_window_test import projects

PULL = b"https://github.com/o/r/pull/42"
LINKED = "Fix the login form"
PLAIN = "Write the release notes"
SIZE = (1420, 900)


def desk(program, root):
    db = root / "db"
    folder = root / "first"
    folder.mkdir()
    packet = struct.pack("<II", 0, len(bytes(folder))) + bytes(folder) + b"\1"
    subprocess.run([program.with_name("projects"), db, "init"], input=packet,
                   capture_output=True, check=True, timeout=10)
    projects(program, db, "compact")

    def table(key, rows, names=None):
        path = db / f"{key}.ktb"
        names = names.split() if names else decode(path.read_bytes()).columns
        path.write_bytes(encode(Table(tuple(names), tuple(rows))))

    table("provider_profiles", [(1, 1, "Echo", "cat", 0, None, None, None)],
          "id version name command argc home usage_file usage_account")
    table("provider_args", [], "id value")
    table("threads", [(i, 1, None, title, "Echo", "idle", None)
                      for i, title in enumerate(("New thread", LINKED, PLAIN), start=1)])
    table("github_links", [(1, 2, PULL.decode(), "Fix login")])
    args = ["--workspace", db, "--recovery", root / "private"]
    projects(program, db, "blank-base", str(args[3]))
    return db, args, (db / "sync-id").read_bytes().hex().encode()


def press(w, x, y, button=272):
    w.peer.sendall(message(7, 0, 9, 8, x*256, y*256)
                   + message(7, 3, 10, 11, button, 1)
                   + message(7, 3, 12, 13, button, 0))


def shortcut(w, mods=5):
    w.peer.sendall(message(11, 4, 2, mods, 0, 0, 0)
                   + message(11, 3, 92, 5, 46, 1)
                   + message(11, 3, 93, 7, 46, 0))


def copied(w, serial, text, source=17, old=0):
    expect(w.peer, message(15, 0, source),
           *(message(source, 0, string(t)) for t in
             (UTF8, b"text/plain;charset=UTF-8", b"UTF8_STRING", TEXT)),
           message(16, 1, source, serial))
    if old:
        expect(w.peer, message(old, 1))
    frame = w.frame()
    assert read_copy(request(w, source)) == text
    return frame


def references(program, root):
    db, args, key = desk(program, root)
    url = b"p3code://thread/" + key + b"/"
    with window(program, root, None, args=args, size=SIZE) as w:
        bind(w)
        mouse(w)
        w.key(30)
        w.key(48)
        baseline = w.key(105, 1)
        press(w, 233, 342)
        linked = w.frame()
        assert linked != baseline
        press(w, 92, 394)
        done = copied(w, 10, PULL)
        assert done[SIZE[0]*4*60:] == baseline[SIZE[0]*4*60:]
        press(w, 110, 286, 273)
        plain = w.frame()
        assert plain not in (baseline, linked)
        press(w, 92, 338)
        done = copied(w, 10, url + b"3", 18, 17)
        assert done[SIZE[0]*4*60:] == baseline[SIZE[0]*4*60:]
        w.close()
    assert saved(program, db, args).endswith(b"1 1 0 1 2 1 2\nab")
    print("PASS Copy reference via more and secondary click, PR or thread link, draft and selection preserved")


def links(program, root):
    db, args, key = desk(program, root)
    url = b"p3code://thread/" + key + b"/"
    with window(program, root, None, args=args, size=SIZE) as w:
        bind(w)
        mouse(w)
        press(w, 233, 342)
        w.frame()
        press(w, 92, 427)
        copied(w, 10, url + b"2")
        press(w, 110, 342)
        w.frame()
        shortcut(w)
        copied(w, 92, PULL, 18, 17)
        w.close()
    print("PASS Copy link always yields a thread URL and Ctrl Shift C copies the linked pull request")


def dismiss(program, root):
    db, args, key = desk(program, root)
    with window(program, root, None, args=args, size=SIZE) as w:
        bind(w)
        mouse(w)
        press(w, 233, 342)
        first = w.frame()
        assert w.key(1) == w.initial
        press(w, 110, 342, 273)
        assert w.frame() == first
        press(w, 110, 286)
        assert w.frame() == w.initial
        shortcut(w, 13)
        w.ping()
        shortcut(w, 23)
        copied(w, 92, b"p3code://thread/" + key + b"/1")
        w.close()
    print("PASS Escape and outside press, Alt exclusion, Caps and Num Lock, unlinked active reference")


def lookup(program, root):
    db, args, key = desk(program, root)
    worker = program.with_name("projects")

    def call(count, *ids, scope=key, ok=True):
        packet = scope + struct.pack("<" + "Q"*len(ids), *ids)
        result = subprocess.run([worker, db, "thread-references", str(count)], input=packet,
                                capture_output=True, timeout=10)
        if not ok:
            assert result.returncode == 2 and not result.stdout, result
            return
        assert not result.returncode and not result.stderr, result
        rows, body = [], result.stdout
        for _ in range(max(1, count)):
            n, = struct.unpack("<I", body[:4])
            rows.append(body[4:4+n])
            body = body[4+n:]
            assert len(rows[-1]) == n
        assert not body
        return rows

    links = db / "github_links.ktb"
    original = decode(links.read_bytes())
    newer = b"https://github.com/o/r/pull/43"
    rows = (*original.rows, (2, 2, newer.decode(), "Amended"),
            (3, 2, "https://github.com/o/r/issues/44", "Issue"))
    links.write_bytes(encode(Table(original.columns, rows)))
    assert call(0, 2) == [newer] and call(0, 3) == [b""]
    threads = db / "threads.ktb"
    original = decode(threads.read_bytes())
    hidden = (4, 1, None, "😀"*257, "Echo", "idle", None)
    threads.write_bytes(encode(Table(original.columns, (*original.rows, hidden))))
    assert call(64, *([3, 4, 2, 900]*16)) == [
        PLAIN.encode(), "😀".encode()*256, LINKED.encode(), b""]*16
    call(1, 2, scope=key[::-1] if key != key[::-1] else b"x"*32, ok=False)
    call(1, 0, ok=False)
    call(0, 900, ok=False)
    call(1, 2, 3, ok=False)
    call(2, 2, ok=False)
    call(65, *([2]*65), ok=False)
    print("PASS latest PR, 64 ordered titles, 256-scalar limit, missing ID, scope and size guards")


if __name__ == "__main__":
    program = Path(sys.argv[1]).resolve()
    for run in (references, links, dismiss, lookup):
        with tempfile.TemporaryDirectory() as folder:
            run(program, Path(folder))
