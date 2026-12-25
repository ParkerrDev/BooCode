"""Local thread references survive draft storage and behave as one editor item."""
import sys
import tempfile
from pathlib import Path

from reference_window_test import desk, window, bind, saved, mouse, projects
from park_window_test import click
from clipboard_window_test import offer, transfer, publish, request, read_copy
from pixel_test import image


def paste(program, root, args, text):
    with window(program, root, None, args=args) as w:
        bind(w)
        offer(w)
        transfer(w, text)
        image(w.peer, *w.size, None, slots=w.slots)
        w.close()


def check(program, root, action):
    db, args, key = desk(program, root)
    url = b"p3code://thread/" + key + b"/2"
    if action == "unknown":
        text = url + b"99 " + url.replace(key, b"0"*32 if key != b"0"*32 else b"1"*32)
        paste(program, root, args, text)
        assert saved(program, db, args).endswith(text)
        return
    paste(program, root, args, b"hey " + url)
    markdown = b"hey [Fix the login form](" + url + b")"
    assert saved(program, db, args).endswith(markdown)
    with window(program, root, None, args=args) as w:
        if action == "open":
            mouse(w)
            click(w, 385, 391)
        elif action == "copy":
            bind(w)
            w.key(30, 4)
            publish(w)
            assert read_copy(request(w)) == b"hey " + url
        elif action == "delete":
            w.key(105)
            w.key(111)
        else:
            w.key(14)
            if action == "undo":
                w.key(44, 4)
        w.close()
    if action == "open":
        assert projects(program, db, "layout").splitlines()[-1] == b"2"
    else:
        expected = markdown if action in ("undo", "copy") else b"hey "
        assert saved(program, db, args).endswith(expected)


if __name__ == "__main__":
    for action in ("copy", "open", "backspace", "delete", "undo", "unknown"):
        with tempfile.TemporaryDirectory() as folder:
            check(Path(sys.argv[1]).resolve(), Path(folder), action)
            print("PASS thread paste and restore", action)
