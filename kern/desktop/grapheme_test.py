"""Replay the P3 Rune key capture through the live desktop editor."""
from hashlib import sha256
import os
from pathlib import Path
from struct import pack
from tempfile import TemporaryDirectory
from unittest.mock import patch
import sys

from host import connect, HERE

sys.path.insert(0, os.environ["KERN_TREE"])
from rune.grapheme.cases import FROZEN, key_rows


def prompt(w):
    return next(node for node in w.tree if node.role == 5)


def select(w, text, pos):
    if prompt(w).text.encode() != text:
        w.send(11, 2, 0, 0, "a")
        w.send(14, 0, 0, 0, text.decode())
    x, y, width, height = prompt(w).rect
    w.send(19, pos, int(x + width / 2), int(y + height / 2))
    assert (w.anchor, w.focus, prompt(w).text.encode()) == (pos, pos, text)


def replay(w, logical=None):
    digest = sha256()
    actions = {}
    for text, pos in key_rows():
        for key, shift in ((0, 0), (1, 0), (0, 1), (1, 1), (6, 0), (7, 0)):
            select(w, text, pos)
            w.send(key, shift)
            edited = prompt(w).text.encode()
            removed = len(text) - len(edited)
            assert edited == text[:w.focus] + text[w.focus + removed:], (text, pos, key, shift)
            result = pack("<3i", w.anchor, w.focus, removed)
            actions[text, pos, key, shift] = result
            digest.update(result)
            if logical and (text != "أهْلاً".encode() or key >= 6):
                assert result == logical[text, pos, key, shift], (text, pos, key, shift)
    if not logical:
        assert digest.hexdigest() == FROZEN[18][2], digest.hexdigest()
    assert len(actions) == 1368
    return actions


def backspace(w):
    # Additional terminal fixtures replayed with Rune 30b9bd61 TextEdit on Linux.
    # Each pair gives the caret byte before and after Backspace.
    cases = (
        ("a猫é", ((1, 0), (4, 1), (7, 5))),
        ("́̈b", ((4, 2), (5, 4))),
        ("x\r\ny\r\n", ((1, 0), (3, 1), (4, 3), (6, 4))),
        ("👋🏿🇬🇷🇮🇳🇨", ((8, 0), (16, 8), (24, 16), (28, 24))),
        ("a\u200d💻", ((4, 1), (8, 4))),
        ("ক্কക്ഷ", ((9, 6), (18, 15))),
        ("ご日本語", ((6, 3), (9, 6), (12, 9), (15, 12))),
        ("각각", ((9, 6), (15, 12))),
    )
    for text, stops in cases:
        data = text.encode()
        for pos, start in stops:
            select(w, data, pos)
            w.send(6)
            assert (w.anchor, w.focus) == (start, start), (text, pos)
            assert w.record()[1] == data[:start] + data[pos:], (text, pos)


def check():
    # The grapheme oracle is a logical field with no directional layout.
    # Run it unchanged on the original four faces. With Arabic enabled,
    # mixed_test compares the 28 directional arrows to Rust TextEdit.
    bank = (HERE/"build/desktop.faces").read_bytes()
    with TemporaryDirectory() as folder:
        root = Path(folder)
        build = root/"build"
        build.mkdir()
        (build/"desktop").symlink_to(HERE/"build/desktop")
        (root/"reference").symlink_to(HERE/"reference")
        pos = 4
        for _ in range(4):
            pos += 4 + int.from_bytes(bank[pos:pos+4], "little")
        (build/"desktop.faces").write_bytes(pack("<I", 4)+bank[4:pos])
        with patch("host.HERE", root), connect("empty-light") as window:
            original = replay(window)
            backspace(window)
    print(f"desktop graphemes: {len(original)} logical actions match Unicode 18")
    if pos < len(bank):
        with connect("empty-light") as window:
            replay(window, original)
            backspace(window)
        print("desktop graphemes: 1340 unchanged actions with the Arabic face")


if __name__ == "__main__":
    check()
