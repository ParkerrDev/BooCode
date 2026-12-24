"""Measure the desktop reference alphabet without using its table for shaping."""
from hashlib import sha256
from itertools import product
from pathlib import Path
import os
import re
import shlex
from math import ceil
from struct import iter_unpack, pack, unpack

from desktop.compare import milli

from rune.font.fixture import bank, build, inter, reference, request, responses, value
from rune.harness import TARGETS

HERE = Path(__file__).resolve().parent
MONO = Path(os.environ.get("P3_RUNE_MONO", "/usr/share/fonts/liberation/LiberationMono-Regular.ttf"))
MONO_HASH = "47ed5b5fcfe6b3c9228937b05de9c769f5fa55b777d539af0f65172f0a24c90b"


def single(x):
    return unpack("<f", pack("<f", x))[0]


STYLES = [(12, 400, False), (14, 400, False), (14, 500, False),
          (20*single(.49), 700, False), (14, 600, False), (13, 400, True),
          (12, 400, True), (14, 670, False), (14*single(.9), 400, True),
          (27, 560, False), (26, 620, False)]


def records(name, source):
    for data in re.findall(r"list " + name + r" \{ ([0-9 ]+) \}", source):
        yield from map(int, data.split())


def check_table(command, faces, rust):
    source = (HERE.parent / "desktop/reference/fonts.kn").read_text()
    chars = list(map(chr, records("glyph_codes", source)))
    assert len(chars) == 99
    indexes = range(len(chars))
    for style, (size, weight, mono) in enumerate(STYLES):
        def measure(text):
            return request(text, size, weight, 3 if mono else 0, 1 if mono else 3, int(mono))

        widths = list(records(f"face_{style}_adv", source))
        assert len(widths) == len(chars)
        pairs = {(word >> 40, (word >> 32) & 255): value(word & 0xffffffff)
                 for word in records(f"face_{style}_pairs_[0-9]+", source)}
        data = bank(faces) + b"".join(map(measure, chars))
        data += b"".join(measure(x+y) for x, y in product(chars, repeat=2))
        rows = responses(command, data, timeout=120)
        def width():
            metrics, clusters = next(rows)
            bits = metrics[-1]
            if rust is not None:
                expected, = next(rust)
                assert bits == expected, (style, bits, expected)
            return bits, clusters

        errors = []
        for char, bits in zip(chars, widths, strict=True):
            got, clusters = width()
            if got != bits:
                errors.append((char, value(got), value(bits)))
            assert len(clusters) == 1 and clusters[0][:2] == (0, len(char.encode()))
        for i, j in product(indexes, repeat=2):
            got, _ = width()
            delta = single(single(value(got)-value(widths[i]))-value(widths[j]))
            if abs(delta) < 1e-4:
                delta = 0
            if delta != pairs.get((i, j), 0):
                errors.append((chars[i]+chars[j], delta, pairs.get((i, j), 0)))
        assert next(rows, None) is None
        if errors:
            raise AssertionError((style, len(errors), errors[:6]))


def check_labels(command, faces):
    cases = []
    for path in sorted((HERE.parent / "desktop/reference").glob("*.boxes.kn")):
        boxes, _, texts = path.read_text().partition("table texts {")
        labels = {}
        for line in boxes.splitlines():
            row = shlex.split(line)
            if len(row) == 10 and row[0].isdigit():
                labels[row[0]] = (row[-1], int(row[6]))
        for line in texts.split("}")[0].splitlines():
            row = shlex.split(line)
            if not row or not row[0].isdigit():
                continue
            ident, family, size, weight, _, tracking, width, _, truncate, wrap = row
            if wrap == "1":
                continue
            text, limit = labels[ident]
            assert family in ("Inter", "Liberation Mono") and tracking == "0" and text != "~"
            mono = family == "Liberation Mono"
            # The Rust text record stores the width after end truncation.
            candidates = [text]
            if truncate == "1":
                candidates += [text[:i].rstrip()+"…" for i in reversed(range(len(text)))]
            data = [request(candidate, int(size)/1000, int(weight)//1000,
                            3 if mono else 0, 1 if mono else 3, int(mono))
                    for candidate in candidates]
            cases.append((path.name, ident, data, int(width), limit))
    rows = responses(command, bank(faces) + b"".join(blob for case in cases for blob in case[2]))
    clipped = 0
    for scene, ident, data, expected, limit in cases:
        widths = [value(next(rows)[0][-1]) for _ in data]
        # end_truncated tests the unrounded first line with half a pixel of slack.
        fit = limit/1000 + .5
        width = widths[0]
        if len(widths) > 1 and width > fit:
            clipped += 1
            # Rune still lays out the ellipsis in a zero-width box.
            # The renderer clips it, but the reference keeps its advance.
            width = widths[-1] if limit == 0 else next(w for w in widths[1:] if w <= fit)
        got = milli(max(0, ceil((width - .001)*64)))
        assert got == expected, (scene, ident, got, expected, limit)
    assert next(rows, None) is None
    return len(cases), clipped


def check_fonts(folder, checkout, live):
    fonts = inter(checkout)
    mono = MONO.read_bytes()
    if sha256(mono).hexdigest() != MONO_HASH:
        raise ValueError(f"wrong desktop mono face in {MONO}")
    for arch, runner in TARGETS:
        command = [*runner, build(folder, arch)]
        assert reference(command, fonts) == 32
        rust = iter_unpack("<I", live) if live is not None else None
        check_table(command, [*fonts, mono], rust)
        assert rust is None or next(rust, None) is None
        count, clipped = check_labels(command, [*fonts, mono])
        assert (count, clipped) == (697, 41), (count, clipped)
        print(arch, "32 Rune runs, 1089 desktop glyphs, 107811 pairs and", count,
              "unwrapped desktop labels including", clipped, "ellipses", flush=True)
