"""Replay verified Rune word bytes through the live editor and its undo stack."""
from hashlib import sha256
import os
from pathlib import Path
from struct import unpack_from
import subprocess
import sys
from unittest.mock import patch
from tempfile import TemporaryDirectory

from host import connect, HERE

TREE = Path(os.environ["KERN_TREE"])
sys.path.insert(0, str(TREE))
from rune.word.cases import FROZEN, samples
from rune.word.test_word import VOCAB, request, header


def place(w, data, anchor, focus):
    if w.record()[1] != data:
        w.send(11, 2, 0, 0, "a")
        w.send(14, 0, 0, 0, data.decode())
    editor = next(n for n in w.tree if n.role == 5)
    x, y, width, height = editor.rect
    height = min(height, w.tree[editor.parent].rect[3])
    where = (int(x + width/2), int(y + height/2))
    w.send(19, anchor, *where)
    if anchor != focus:
        w.send(20, focus, *where)
    assert (w.anchor, w.focus) == (anchor, focus)


def replay(binary, dictionary):
    complex_text = bool(dictionary)
    cases = list(samples(complex_text))
    raw = header(dictionary) + b"".join(request(data, a, b, 18, full) for data, a, b, full in cases)
    expected = subprocess.check_output([binary], input=raw, timeout=20)
    assert sha256(expected).hexdigest() == FROZEN[18][int(complex_text)]
    at = actions = selections = 0
    with connect("empty-light") as w:
        for data, a, b, full in cases:
            _, _, left, right = unpack_from("<4i", expected, at)
            at += 16
            if not full:
                continue
            if a == b:
                place(w, data, b, b)
                w.send(35)
                assert (w.anchor, w.focus) == (left, right), (data, b, left, right)
                selections += 1
            for index, key in enumerate((0, 1, 6, 7)*2):
                start, end, removed = unpack_from("<3i", expected, at)
                at += 12
                place(w, data, a, b)
                w.send(key, 10 + index//4)
                assert (w.anchor, w.focus) == (start, end), (data, a, b, key, index, w.anchor, w.focus, start, end)
                assert w.record()[1] == data[:end] + data[end+removed:]
                actions += 1
        assert at == len(expected)
    return actions, selections


def edge_cases(dictionary):
    with connect("empty-light") as w:
        place(w, b"foo.bar", 2, 2)
        w.send(1, 10)
        assert w.focus == 3
        w.send(1, 11)
        assert (w.anchor, w.focus) == (3, 4)
        w.send(6, 11)
        assert w.record()[1] == b"foobar"
        w.send(11, 2, 0, 0, "z")
        assert w.record()[1] == b"foo.bar" and (w.anchor, w.focus) == (3, 4)
        place(w, b"foo bar baz", 11, 11)
        w.send(6, 10)
        previous = w.record()
        w.send(6, 10)
        w.send(11, 2, 0, 0, "z")
        assert previous == w.record()
        text = "ตามที่กล่าวมาแล้ว".encode()
        place(w, text, 0, 0)
        w.send(1, 10)
        assert w.focus == (9 if dictionary else 0)
        assert w.action(19) == ("warning", (0 if dictionary else 2,))
        long = b"z"*65537
        place(w, long, 3, 3)
        w.send(6, 10)
        assert w.action(19) == ("warning", (1,)) and w.record()[1] == long
        assert (w.anchor, w.focus) == (3, 3)
        place(w, long, 3, 0)
        w.send(7, 10)
        assert w.record()[1] == long[3:]
        assert w.action(19) == ("warning", (0,))


with TemporaryDirectory(dir=os.environ.get("TMPDIR", "/var/tmp")) as folder:
    binary = Path(folder) / "word"
    subprocess.run([os.environ["KERN"], "build", TREE/"rune/word/word.kn", "--include", TREE/"rune",
                    "--io", "-o", binary], check=True, timeout=30)
    actions, selections = replay(binary, b"")
    words = HERE / "build/desktop.words"
    if words.exists():
        dictionary = words.read_bytes()
        assert sha256(dictionary).hexdigest() == VOCAB
        extra, more = replay(binary, dictionary)
        actions += extra
        selections += more
    edge_cases(words.exists())
    if words.exists():
        # The binary also runs without the optional vocabulary. Keep
        # the normal shared build intact for concurrent readers.
        isolated = Path(folder) / "build"
        isolated.mkdir()
        for file in ("desktop", "desktop.faces"):
            (isolated / file).symlink_to(HERE / "build" / file)
        (Path(folder) / "reference").symlink_to(HERE / "reference")
        with patch("host.HERE", Path(folder)):
            edge_cases(False)
print(f"desktop words: {actions} Ctrl actions, {selections} selections and undo matched Unicode 18")
