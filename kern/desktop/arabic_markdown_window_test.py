"""Private-socket and frame checks for Arabic body text with inline Markdown."""

from hashlib import sha256
from pathlib import Path
import sys
import tempfile
from unittest.mock import patch

import arabic_history_window_test as history
from forms.storage import decode, encode
from forms.table import Table
from pixel_test import render


CASES = (
    "**مرحبا** hello",
    "مرحبا [example](https://example.com)",
    "مرحبا `hello` test",
    "مرحبا **hello** [الرابط](https://example.com) `world`!",
    "مرحبا `hello` **العالم** [انظر](https://example.com) " * 5,
    "Hello **مرحبا** `world` [help](https://example.com)",
    "[مرحبا](https://example.com)",
    "مرحبا *hello*",
    "مرحبا **Hello**",
    "مرحبا `path.to.file`",
    "مرحبا `git status`",
    "**مرحبا** [click](https://example.com) 123",
    "مرحبا [`hello`](https://example.com)",
    "مرحبا `Ctrl+A`",
    "**مرحبا** قَلَم",
    "مرحبا **علامة**\\n\\nالتالي **مرحبا**",
)


def sample(program, path, words, width=1120):
    data = program.with_suffix(".scene").read_text()
    key = '7 202 "assistant" "'
    start = data.index(key) + len(key)
    end = data.index('"', start)
    path.write_text(data[:start] + words + data[end:])
    return render(program, path, width)


def crop(image, width, left, right, top, bottom):
    return b"".join(image[(width*y+left)*4:(width*y+right)*4] for y in range(top, bottom))


def verify(program, path):
    digest = sha256()
    for i, text in enumerate(CASES):
        a = sample(program, path, text)
        b = sample(program, path, text.replace("مرحبا", "جميلة"))
        digest.update(a)
        digest.update(b)
        assert crop(a, 1120, 715, 1093, 260, 299) != crop(b, 1120, 715, 1093, 260, 299), i
        assert crop(a, 1120, 0, 700, 0, 740) == crop(b, 1120, 0, 700, 0, 740), i
        assert crop(a, 1120, 700, 1120, 590, 740) == crop(b, 1120, 700, 1120, 590, 740), i
        if i == 4:
            assert crop(a, 1120, 715, 1093, 297, 315) != crop(b, 1120, 715, 1093, 297, 315)
        if i in (1, 2, 3, 6, 9, 12):
            ink = crop(a, 1120, 715, 1093, 260, 299)
            assert any(r > 120 and r > 2*g for r, g in zip(ink[2::4], ink[1::4])), i
    short = sample(program, path, CASES[4], 768)
    other = sample(program, path, CASES[4].replace("مرحبا", "جميلة"), 768)
    assert crop(short, 768, 402, 744, 260, 320) != crop(other, 768, 402, 744, 260, 320)
    assert crop(short, 768, 0, 393, 0, 740) == crop(other, 768, 0, 393, 0, 740)
    digest.update(short)
    digest.update(other)
    print("PASS 16 Arabic Markdown pairs, wrapping, clipping and signal ink", digest.hexdigest())


def interact(program, root, action):
    previous = history.fill

    def rich(db):
        previous(db)
        path = db / "messages.ktb"
        data = decode(path.read_bytes())
        rows = list(data.rows)
        body = "مرحبا **hello** [الرابط](https://example.com) `Ctrl+A` `view.rs` " * 5
        rows[1] = (2, 1, "assistant", body, None)
        path.write_bytes(encode(Table(data.columns, tuple(rows))))

    with patch.object(history, "fill", rich):
        history.interact(program, root, action)


if __name__ == "__main__":
    exe = Path(sys.argv[1]).resolve()
    with tempfile.TemporaryDirectory() as directory:
        verify(exe, Path(directory) / "scene.kn")
    for name in ("shift", "open"):
        with tempfile.TemporaryDirectory() as directory:
            interact(exe, Path(directory), name)
            print("PASS mixed Markdown and prompt thread link", name)
