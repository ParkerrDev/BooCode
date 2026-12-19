"""Exercise native bidi layout with fallback emoji on an isolated Wayland socket."""
from pathlib import Path
import sys
import tempfile

from arabic_citation_window_test import check as cite
from emoji_window_test import SAMPLE, expected
from quote_comment_window_test import (bind, click, crop, fixture, mouse, offer, publish, read_copy,
                                       request, saved, select, SIZE, transfer, window)

# The Arabic word is on the right, even though it starts the source.
# The Hebrew example starts with Latin and therefore has an LTR base.
COMMENTS = (
    ("Arabic", "مرحبا hello ", "🫧", 1021, 1047, 1076),
    ("Hebrew", "hello שלום ", "😀", 415, 380, 410),
)
HISTORY = (
    ("strong", "مرحبا **hello 🫧z**", 1193, 1206, 210, "🫧"),
    ("Hebrew", "hello שלום 😀z", 509, 522, 210, "😀"),
    ("RTL", "مرحبا 🫧 بالعالم", 1201, 1214, 210, "🫧"),
    ("Latin accent", "مرحبا café 🫧z", 1193, 1206, 210, "🫧"),
    ("mark and selector", "שלום **Á ❤️**", 1184, 1197, 210, "❤️"),
)


def edit(program, root, case, icons):
    _, prefix, symbol, x, left, right = case
    db, args = fixture(program, root)
    with window(program, root, None, args=args, size=SIZE) as w:
        bind(w)
        mouse(w)
        select(w, 439, 470)
        click(w, 466, 177)
        click(w, 1074, 717)
        offer(w)
        transfer(w, (prefix+symbol+"z").encode())
        full = w.frame()
        assert crop(full, x, 112, 14, 14) == icons[symbol], "wrong color glyph or visual order"
        letters = crop(full, left, 108, right-left, 24)
        assert sum(v > 128 for v in letters[::4]) > 30, "missing RTL letters"
        before = click(w, x+1, 119)
        selected = w.key(106, 1)
        assert selected != before
        assert crop(selected, left, 108, right-left, 24) == letters, "highlight leaked"
        publish(w)
        assert read_copy(request(w)) == symbol.encode(), "wrong cluster selected"
        deleted = w.key(14)
        assert w.key(44, 4) == selected, "undo"
        assert w.key(44, 5) == deleted, "redo"
        w.key(28)
        w.close()
    body = saved(program, db, args).split(b"\n", 3)[-1]
    assert body == b"> Repl\n"+(prefix+"z").encode()+b"\n\n", "edited quote"


if __name__ == "__main__":
    app = Path(sys.argv[1]).resolve()
    sprites = dict(zip(SAMPLE, expected()))
    for item in COMMENTS:
        with tempfile.TemporaryDirectory() as folder:
            edit(app, Path(folder), item, sprites)
        print("PASS mixed emoji comment", item[0])
    for item in HISTORY:
        with tempfile.TemporaryDirectory() as folder:
            cite(app, Path(folder), item)
        print("PASS mixed emoji citation", item[0])
