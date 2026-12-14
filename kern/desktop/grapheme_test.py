"""Replay the P3 Rune key capture through the live desktop editor."""
from hashlib import sha256
import os
from struct import pack
import sys

from host import connect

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


def replay(w):
    digest = sha256()
    count = 0
    for text, pos in key_rows():
        for key, shift in ((0, 0), (1, 0), (0, 1), (1, 1), (6, 0), (7, 0)):
            select(w, text, pos)
            w.send(key, shift)
            edited = prompt(w).text.encode()
            removed = len(text) - len(edited)
            assert edited == text[:w.focus] + text[w.focus + removed:], (text, pos, key, shift)
            digest.update(pack("<3i", w.anchor, w.focus, removed))
            count += 1
    assert count == 1368 and digest.hexdigest() == FROZEN[18][2], (count, digest.hexdigest())
    return count


with connect("empty-light") as window:
    count = replay(window)
print(f"desktop graphemes: {count} key actions match the Unicode 18 Rust capture")
