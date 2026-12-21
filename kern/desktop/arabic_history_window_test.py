"""Check Arabic history and live reference editing on a private socket."""

from pathlib import Path
import sys
import tempfile

from clipboard_window_test import bind, publish, read_copy, request
from park_window_test import click, mouse, saved
from pixel_test import render
from reference_window_test import desk, projects, window
from thread_paste_window_test import paste
from forms.storage import decode, encode
from forms.table import Table


def fill(db):
    for name in ("threads", "messages"):
        path = db / (name + ".ktb")
        data = decode(path.read_bytes())
        if name == "threads":
            first, second, third = data.rows
            rows = [first[:3] + ("جميلة hello " * 9,) + first[4:], second,
                    third[:3] + ("مرحبا بالعالم",) + third[4:]]
        else:
            rows = [(1, 1, "user", "مرحبا hello " * 9, None),
                    (2, 1, "assistant", "مرحبا Fix the login form " * 6, None)]
        path.write_bytes(encode(Table(data.columns, tuple(rows))))


def interact(program, root, action):
    db, args, key = desk(program, root)
    fill(db)
    url = b"p3code://thread/" + key + b"/2"
    paste(program, root, args, "مرحبا ".encode() + url)
    with window(program, root, None, args=args) as w:
        if action == "shift":
            bind(w)
            selected = w.key(106, 1)
            publish(w)
            assert read_copy(request(w)) == url
            for x, changed in ((960, True), (1059, False)):
                at = (612 * w.size[0] + x) * 4
                assert (w.initial[at:at+4] != selected[at:at+4]) == changed
            assert w.initial[:600*w.size[0]*4] == selected[:600*w.size[0]*4]
        else:
            mouse(w)
            click(w, 960, 620)
        w.close()
    if action == "shift":
        row = saved(program, db, args).splitlines()[2]
        assert row.endswith(b"83 11 83"), row
    else:
        assert projects(program, db, "layout").splitlines()[-1] == b"2"


def frame(program, path, width, words):
    source = program.with_suffix(".scene").read_text()
    for key, text in zip(('7 1 ', '7 203 "user" ', '7 202 "assistant" '), words):
        start = source.index(key + '"') + len(key) + 1
        end = source.index('"', start)
        source = source[:start] + text + source[end:]
    path.write_text(source.replace("Keep this draft.", "مرحبا " * 16))
    return render(program, path, width)


def changed(a, b, width, regions):
    # Each region must contain a change, and nothing outside may change.
    left, right = bytearray(a), bytearray(b)
    for x0, y0, x1, y1 in regions:
        count = 0
        for y in range(y0, y1):
            span = slice(4 * (y * width + x0), 4 * (y * width + x1))
            if left[span] != right[span]:
                count += 1
                left[span] = right[span]
        assert count >= 5, (count, regions)
    assert left == right, regions


def history(program, path):
    # Same UTF-8 length, different Arabic letters. Changing only the
    # hidden title suffix must not alter the frame or its ellipsis.
    words = ["مرحبا " * 16] * 3
    other = "جميلة " * 16
    base = frame(program, path, 1120, words)
    assert base == frame(program, path, 1120, ["مرحبا " * 15 + "جميلة ", *words[1:]])
    changed(base, frame(program, path, 1120, [other, *words[1:]]), 1120,
            [(35, 323, 184, 344), (755, 75, 960, 95)])
    changed(base, frame(program, path, 1120, [words[0], other, words[2]]), 1120,
            [(760, 377, 1078, 396), (760, 396, 1078, 414)])
    changed(base, frame(program, path, 1120, [*words[:2], other]), 1120,
            [(720, 271, 1094, 290), (720, 290, 1094, 309)])
    narrow = frame(program, path, 768, words)
    changed(narrow, frame(program, path, 768, [other, *words[1:]]), 768,
            [(438, 75, 610, 95)])
    assert frame(program, path, 1120, words) == base


if __name__ == "__main__":
    exe = Path(sys.argv[1]).resolve()
    with tempfile.TemporaryDirectory() as directory:
        history(exe, Path(directory) / "scene.kn")
        print("PASS Arabic sidebar and pane title clipping and two wrapped history roles")
    for name in ("shift", "open"):
        with tempfile.TemporaryDirectory() as directory:
            interact(exe, Path(directory), name)
            print("PASS mixed history and thread reference", name)
