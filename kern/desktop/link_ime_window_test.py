"""Check provisional input next to an atomic local reference."""
import sys
import tempfile
from pathlib import Path

from reference_window_test import desk, window, saved
from thread_paste_window_test import paste
from ime_window_test import Input, mark, commit, text


class Composer(Input):
    def __init__(self, w, content):
        self.window = w
        self.peer = w.peer
        self.manager(71)
        self.enable(content)


def check(program, root, action):
    db, args, key = desk(program, root)
    url = b"p3code://thread/" + key + b"/2"
    prompt = b"hey [Fix the login form](" + url + b")"
    paste(program, root, args, b"hey " + url)
    expected = prompt
    with window(program, root, None, args=args) as w:
        ti = Composer(w, prompt)
        if action == "erase":
            ti.run(text(4, 1, 0) + text(5, ti.serial))
            assert ti.state == prompt, ti.state
        elif action == "whole":
            ti.run(text(4, len(prompt)-4, 0) + text(5, ti.serial))
            expected = b"hey "
            assert ti.state == expected
        else:
            start = ti.rect
            marked = ti.run(mark(b"x", ti.serial))
            assert marked and ti.state == prompt
            assert start[0] < ti.rect[0] < start[0]+20 and start[1:] == ti.rect[1:], (start, ti.rect)
            if action == "commit":
                expected += b"x"
                assert ti.run(commit(b"x", ti.serial))
                assert ti.state == expected
            else:
                assert ti.run(mark(b"", ti.serial)) == w.initial
        w.close()
    assert saved(program, db, args).endswith(expected)


if __name__ == "__main__":
    for action in ("cancel", "commit", "erase", "whole"):
        with tempfile.TemporaryDirectory() as d:
            check(Path(sys.argv[1]).resolve(), Path(d), action)
            print("PASS input method and local thread", action)
