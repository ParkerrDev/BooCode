"""Exercise mixed-direction prompt painting and link hits on a private socket."""
from pathlib import Path
import sys
import tempfile

from clipboard_window_test import bind, publish, read_copy, request
from park_window_test import click, mouse, saved
from reference_window_test import desk, projects, window
from thread_paste_window_test import paste

ARABIC = "مرحبا ".encode()


def check(program, root, action):
    db, args, key = desk(program, root)
    link = b"p3code://thread/" + key + b"/2"
    label = b"[Fix the login form](" + link + b")"
    plain = ARABIC + link
    markdown = ARABIC + label
    if action == "ltr":
        plain = b"hey " + link + b" " + ARABIC
        markdown = b"hey " + label + b" " + ARABIC
    if action in ("left", "right"):
        other = link[:-1] + b"3"
        plain += b" " + ARABIC + other
        markdown += b" " + ARABIC + b"[Write the release notes](" + other + b")"
    paste(program, root, args, plain)
    assert saved(program, db, args).endswith(markdown)
    with window(program, root, None, args=args) as w:
        if action == "select":
            bind(w)
            selected = w.key(30, 4)
            # Both visual runs change at the top of the selection. The
            # Arabic letters are on the right and the reference on the left.
            for x in (960, 1059):
                pos = (386 * w.size[0] + x) * 4
                assert selected[pos:pos+4] != w.initial[pos:pos+4], ("missing selection", x)
            publish(w)
            assert read_copy(request(w)) == plain
        else:
            mouse(w)
            x = {"open": 960, "beside": 1059, "ltr": 385, "left": 774, "right": 969}[action]
            click(w, x, 391)
            if action == "beside":
                w.key(30)
                markdown = "مرaحبا ".encode() + label
        w.close()
    expected = {"select": b"1", "beside": b"1", "left": b"3"}.get(action, b"2")
    assert projects(program, db, "layout").splitlines()[-1] == expected, ("wrong thread", action)
    assert saved(program, db, args).endswith(markdown), action


if __name__ == "__main__":
    for name in ("select", "open", "beside", "ltr", "left", "right"):
        with tempfile.TemporaryDirectory() as directory:
            check(Path(sys.argv[1]).resolve(), Path(directory), name)
            print("PASS Arabic thread reference", name)
