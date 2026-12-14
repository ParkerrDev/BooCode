"""Desktop layout and input only. Never import the GTK or Pango host."""
from itertools import product
import json
from pathlib import Path
import re
from statistics import median
from struct import pack, unpack
import subprocess
from tempfile import TemporaryDirectory
from time import perf_counter

from compare import milli
from host import connect


def single(x):
    return unpack("<f", pack("<f", x))[0]


def value(bits):
    return unpack("<f", pack("<I", bits))[0]


def measure(path, reject=False):
    result = subprocess.run(["build/desktop", path, "--measure"], capture_output=True, timeout=30)
    if reject:
        assert result.returncode == 2 and result.stderr and not result.stdout, result
        return
    result.check_returncode()
    assert not result.stderr, result.stderr
    return [tuple(map(int, line.split())) for line in result.stdout.splitlines()]


def probe(path, style, texts, width=16384, wrap=0, reject=False):
    entries = [f"  {style} {width} {wrap} {json.dumps(text, ensure_ascii=False)}" for text in texts]
    path.write_text("table labels {\n  style width wrap text\n" + "\n".join(entries) + "\n}\n")
    rows = measure(path, reject)
    if not reject:
        assert len(rows) == len(entries)
    return rows


def frozen():
    path = Path("reference/labels.kn")
    labels = path.read_text().splitlines()[2:-1]
    assert len(labels) == 77
    errors = []
    for row, metrics in zip(labels, measure(path), strict=True):
        width, lines, _, _, missing = metrics
        expected = tuple(map(int, row.rsplit(maxsplit=2)[1:]))
        if (milli(width), lines * 40000) != expected or missing:
            errors.append((row, milli(width), lines, missing))
    if errors:
        raise AssertionError((len(errors), errors[:6]))


def alphabet(path):
    # Compare all four static faces through the desktop style selector,
    # including both fractional sizes and the two onboarding styles.
    source = Path("reference/fonts.kn").read_text()

    def records(name):
        for data in re.findall(r"list " + name + r" \{ ([0-9 ]+) \}", source):
            yield from map(int, data.split())

    chars = list(map(chr, records("glyph_codes")))
    assert len(chars) == 99
    indexes = range(len(chars))
    labels = chars + [x+y for x, y in product(chars, repeat=2)]
    for style in range(11):
        widths = list(records(f"face_{style}_adv"))
        pairs = {(word >> 40, word >> 32 & 255): value(word & 0xffffffff)
                 for word in records(f"face_{style}_pairs_[0-9]+")}
        rows = iter(probe(path, style, labels))
        for char, bits in zip(chars, widths, strict=True):
            assert next(rows)[2:] == (bits, 1, 0), (style, char)
        for i, j in product(indexes, repeat=2):
            _, _, bits, _, missing = next(rows)
            delta = single(single(value(bits) - value(widths[i])) - value(widths[j]))
            if abs(delta) < 1e-4:
                delta = 0
            assert not missing and delta == pairs.get((i, j), 0), (style, chars[i], chars[j], delta)


def coverage(path):
    codes = [*range(32, 127), *range(160, 173), *range(174, 256),
             8211, 8212, 8216, 8217, 8220, 8221, 8226, 8230]
    assert len(codes) == 198
    for style in range(11):
        for c, row in zip(codes, probe(path, style, map(chr, codes)), strict=True):
            assert row[0] > 0 and row[3:] == (1, 0), (style, c, row)
    cases = ["", "漢", "😀", "漢😀", "a", "a\u0301", "👩\u200d💻", "א", "\t", "\u00ad"]
    rows = probe(path, 1, cases)
    assert [row[-1] for row in rows] == [0, 1, 1, 2, 0, 1, 3, 1, 1, 1]
    assert [row[0] for row in rows] == [0, 896, 896, 1792, rows[4][0], rows[4][0], 1792, 896, 896, 896]
    long = probe(path, 1, ["é" * 32768, "漢" * 16000, "fi " * 3000], 84, 1)
    assert long[0][3:] == (32768, 0) and long[1][3:] == (16000, 16000)
    assert long[1][1] == 2667 and long[2][1] > 100 and long[2][4] == 0
    for style, limit, wrap in [(-1, 10, 0), (11, 10, 0), (1, -1, 0), (1, 16385, 1), (1, 12, 2)]:
        probe(path, style, ["x"], limit, wrap, reject=True)


def bank_errors(folder):
    # Exercise the executable's sibling lookup without changing the build.
    task = folder / "desktop"
    task.symlink_to(Path("build/desktop").resolve())
    faces = task.with_suffix(".faces")
    data = Path("build/desktop.faces").read_bytes()
    for damaged in [data[:2], pack("<i", 3), data[:4] + pack("<i", 8388609), data[:-1]]:
        faces.write_bytes(damaged)
        result = subprocess.run([task, "reference/labels.kn", "--measure"],
                                capture_output=True, timeout=5)
        assert result.returncode == 2 and result.stderr and not result.stdout, result
    faces.write_bytes(data)
    result = subprocess.run([task, "reference/labels.kn", "--measure"],
                            capture_output=True, timeout=5, check=True)
    assert len(result.stdout.splitlines()) == 77 and not result.stderr


def caret():
    with connect("split-black") as window:
        def prompt(pane):
            return next(n for n in window.tree if n.key == f"pane-{pane}/prompt")

        left = prompt(1)
        # Match the actual live prompt width with a new Rust label. This
        # path reuses the same arena for edits between successive frames.
        rows = Path("reference/labels.kn").read_text().splitlines()
        sample = next(line for line in rows if line.startswith("  1 380 0 "))
        label, width, _ = sample.split(maxsplit=3)[3].rsplit(maxsplit=2)
        label = json.loads(label)
        window.send(11, 2, value="a")
        window.send(14, value=label)
        line = next(row for row in window.layout.splitlines() if row.split("\t")[2] == "pane-2/prompt")
        assert prompt(2).text == label and milli(int(line.split("\t")[-1])) == int(width)
        draft = "Été office 漢😀"
        window.send(11, 2, value="a")
        window.send(14, value=draft)
        assert prompt(2).text == draft and window.focus == len(draft.encode())
        x, y, w, h = prompt(2).rect
        pos = int(x + w/2), int(y + h/2)
        window.send(19, 2, *pos)
        window.send(20, 4, *pos)
        assert (window.anchor, window.focus) == (2, 2)
        window.send(20, 5, *pos)
        assert (window.anchor, window.focus) == (2, 5)
        window.send(14, value="ñ")
        assert prompt(2).text == "Éñ office 漢😀" and window.focus == 4
        assert left == prompt(1)


def timing():
    samples = []
    for _ in range(5):
        start = perf_counter()
        subprocess.run(["build/desktop", "reference/split-black.kn"], check=True,
                       stdout=subprocess.DEVNULL, timeout=10)
        samples.append((perf_counter() - start) * 1000)
    frames = []
    with connect("split-black") as window:
        for i in range(21):
            start = perf_counter()
            window.send(16, 0, 2240 - i % 2, 550)
            frames.append((perf_counter() - start) * 1000)
    print(f"desktop native split medians: process and layout {median(samples):.2f} ms (5), "
          f"warm resize including pipe and Python decode {median(frames[1:]):.2f} ms (20)")


if __name__ == "__main__":
    frozen()
    with TemporaryDirectory() as temp:
        path = Path(temp) / "runs.kn"
        bank_errors(path.parent)
        coverage(path)
        alphabet(path)
    caret()
    print("desktop fonts: 77 Rune labels, 108900 advances and pairs, 198 scalars per style, fallback and caret passed")
    timing()
