"""Desktop layout and input only. Never import the GTK or Pango host."""
from itertools import product
from math import ceil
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


def frozen(name, count):
    path = Path("reference") / name
    labels = path.read_text().splitlines()[2:-1]
    assert len(labels) == count
    errors = []
    for row, metrics in zip(labels, measure(path), strict=True):
        width, lines, _, _, missing = metrics
        expected = tuple(map(int, row.rsplit(maxsplit=2)[1:]))
        if (milli(width), lines * 40000) != expected or missing:
            errors.append((row, milli(width), lines, missing))
    if errors:
        raise AssertionError((len(errors), errors[:6]))


def unicode_records():
    path = Path("reference/unicode.kn")
    labels = path.read_text().splitlines()[2:-1]
    assert len(labels) == 95
    for row, got in zip(labels, measure(path), strict=True):
        expected = tuple(map(int, row.split('"')[-2].split()))
        assert got == expected, (row, got)


def wrap_cases():
    # splitlines() treats U+2028 and U+2029 inside the text as row ends.
    source = Path("reference/linebreaks.kn").read_text().split("\n")
    assert source[1].split() == "style width wrap text anywhere tw th lines copies".split()
    cases = {}
    for row in source[2:-2]:
        prefix, sample, sizes, lines, copies = row.split('"')
        style, width, wrap = map(int, prefix.split())
        anywhere, tw, th = map(int, sizes.split())
        text = json.loads(f'"{sample}"') * int(copies)
        key = (style, width, anywhere, text)
        pairs = tuple(map(int, lines.split()))
        assert key not in cases and wrap == 1 and pairs[-2] == len(text.encode())
        assert len(pairs) % 2 == 0 and th == len(pairs) // 2 * 22000
        cases[key] = (pairs, tw, th)
    assert len(cases) == 386
    return cases


def wrapped(path, cases, reject=False):
    entries = [f'  {style} {width} 1 {json.dumps(text, ensure_ascii=False)} {mode} 0 0 ""'
               for style, width, mode, text in cases]
    path.write_text("table labels {\n  style width wrap text anywhere tw th lines\n"
                    + "\n".join(entries) + "\n}\n")
    return measure(path, reject)


def check_wraps(path, expected, keys):
    states = []
    for key, row in zip(keys, wrapped(path, keys), strict=True):
        states.append(row[0])
        pairs = tuple(milli(v) if i % 2 else v for i, v in enumerate(row[1:-2]))
        got = (pairs, milli(row[-2]), milli(row[-1]))
        assert got == expected[key], (key[:3], key[-1][:40], got, expected[key])
    return states


def live_wraps(expected):
    # The real second prompt in split-black is 780 points wide. Replacing
    # its text reuses arena offsets, including on the return to the first run.
    samples = [key for key in expected if key[1] == 780 and len(key[-1]) < 4096]
    assert len(samples) == 4
    with connect("split-black") as window:
        left = next(n for n in window.tree if n.key == "pane-1/prompt")
        for key in samples + samples[:1]:
            _, tw, th = expected[key]
            window.send(11, 2, value="a")
            window.send(14, value=key[-1])
            node = next(n for n in window.tree if n.key == "pane-2/prompt")
            line = next(r for r in window.layout.splitlines() if r.split("\t")[2] == node.key)
            assert node.text == key[-1] and node.rect[2] == key[1]
            assert (milli(int(line.split("\t")[-1])), node.rect[3] * 1000) == (tw, th)
            assert left == next(n for n in window.tree if n.key == "pane-1/prompt")


def line_breaks(path):
    cases = wrap_cases()
    states = check_wraps(path, cases, list(cases))
    assert states[-2:] == [1, 0]  # 65536 and 65540 bytes
    assert states[:10] == [1] + [2] * 9
    # Identical hash for Aa and BB. Recheck bytes, preserve surrounding
    # punctuation context on a reused Han run, and allow style changes.
    keys = [(1, 19, 0, s) for s in ("Aa-1", "BB-1", "Aa-1", "中（漢", "中、漢", "中（漢")]
    keys += [(5, 32, 1, "中（漢"), (1, 1, 0, "中（漢")]
    assert check_wraps(path, cases, keys) == [1, 1, 1, 1, 1, 2, 2, 2]
    edge = [(1, 780, 1, "é" * 128 + tail) for tail in ("", "", "x", "x", "")]
    limits = wrapped(path, edge)
    assert [row[0] for row in limits] == [1, 2, 1, 1, 2]
    assert limits[0][1:] == limits[1][1:] == limits[4][1:] and limits[2] == limits[3]
    # A dictionary request must not leave partial flags in the next run.
    # Even on the fallback path, emergency wraps cannot split graphemes.
    joined = "👩\u200d💻"
    groups = [joined, "🇫🇷", "e" + "\u0301" * 8]
    texts = ["ไทย", "漢字、", "ไทย", "漢字、", *groups, "", "x" * 65537 + "\r\n"]
    rows = wrapped(path, [(1, 1, 1, t) for t in texts])
    assert [r[0] for r in rows[:4]] == [0, 1, 0, 2]
    assert rows[0] == rows[2] and rows[1][1:] == rows[3][1:]
    for text, row in zip(groups, rows[4:7], strict=True):
        assert row[1:-2:2] == (len(text.encode()),)
    assert rows[7] == (1, 0, 0, 0, 22 * 64)
    assert rows[-1][0] == 0 and rows[-1][1:-2:2] == (*range(1, 65537), 65539, 65539)
    for mode in (-1, 2):
        wrapped(path, [(1, 19, mode, "a")], reject=True)
    live_wraps(cases)
    lines = sum(len(row[0]) // 2 for row in cases.values())
    print(f"desktop line breaks: {len(cases)} Rust layouts, {lines} line ends and widths, "
          "cache, long input, live prompts and refusals passed")


def colliding_runs(path, size, factor, slots):
    # Fill the final slot, wrap through zero and force two evictions.
    prefix = "w" * size
    start = 1
    for byte in prefix.encode():
        start = (start * factor + byte) % slots
    texts = []
    for a, b in product(range(35, 127), repeat=2):
        if ((start * factor + a) * factor + b) % slots == slots - 1:
            texts.append(prefix + chr(a) + chr(b))
        if len(texts) == 8:
            break
    assert len(texts) == 8
    expected = {s: probe(path, 1, [s])[0] for s in texts}
    assert len(set(expected.values())) > 1
    sequence = [*texts, *reversed(texts), *texts]
    assert probe(path, 1, sequence) == [expected[s] for s in sequence]


def long_runs(path):
    colliding_runs(path, 12, 31, 383)
    colliding_runs(path, 512, 37, 31)
    # A and the backtick differ by 31. The long-span hash maps these
    # equal-length strings to the same slot despite their different widths.
    a = "i" * 512 + "A"
    b = "i" * 512 + "`"
    assert probe(path, 1, [a])[0] != probe(path, 1, [b])[0]
    records = [(1, a), (1, b), (1, a), (1, a), (6, a), (1, b)]
    for size in (256, 257, 1024, 1025):
        records.extend([(1, "w" * size)] * 2)
    records.extend([(1, "e" * 1024 + "A\u0301" + "雪")] * 2)
    expected = [probe(path, style, [text], 233, 1)[0] for style, text in records]
    lines = [f"  {style} 233 1 {json.dumps(text, ensure_ascii=False)}" for style, text in records]
    path.write_text("table labels {\n  style width wrap text\n" + "\n".join(lines) + "\n}\n")
    assert measure(path) == expected


def boundaries(path):
    # The first two need another family. A marked Han base and a dotless
    # j with double acute have no complete face in this bank.
    marks = ["x\u030b", "ŉ", "漢\u0301", "ȷ\u030b", "ȷ", "e" + "\u0301" * 7,
             "e" + "\u0301" * 8, "e", "\u0301\u0301", " \u0301", "\n\u0301",
             "x\u030b", "x\u034f", "x", "𠀀", "\n"]
    rows = probe(path, 1, marks)
    assert [row[-1] for row in rows] == [1, 1, 1, 1, 0, 0, 1, 0, 1, 0, 0, 1, 1, 0, 1, 0]
    assert [row[3] for row in rows] == [1] * 9 + [2, 2] + [1] * 5
    assert rows[0] == rows[11] and rows[2][0] == rows[14][0] == 588
    assert rows[3][0] == rows[4][0] and rows[6][0] == rows[7][0] and rows[12][0] == rows[13][0]
    assert rows[8][0] == rows[15][0] == 0 and rows[15][1] == 2

    # Liberation Mono covers every supported mark on x. Inter must
    # yield the whole cluster when it cannot compose or map one.
    marks = [*range(768, 789), 795, *range(803, 820), 834, 837]
    for style in (1, 5):
        records = probe(path, style, ("x" + chr(mark) for mark in marks))
        assert all(row[3] == 1 and row[0] > 0 for row in records)
        if style == 5:
            assert all(row[4] == 0 for row in records)
        else:
            assert any(row[4] == 1 for row in records)

    # Compare the UTF-8 stops and glyphs around the 1024-byte work
    # boundary with the same sequence well inside a run. Keep the
    # surrounding letters identical to exercise kerning at both edges.
    samples = ["AV", "A\u0301V", "x\u030b", "q\u0301\u0300", "é", "漢", "𠀀", "Ω", "Пр"]
    labels = [("0" * size + sample + "00") for sample in samples
              for size in (8, 1022, 1023, 1024, 4095)]
    entries = [f'  1 16384 0 "{text}" ""' for text in labels]
    path.write_text("table labels {\n  style width wrap text record\n" + "\n".join(entries) + "\n}\n")
    for label, record in zip(labels, measure(path), strict=True):
        prefix = len(label) - len(label.lstrip("0"))
        clusters = list(zip(*[iter(record[1:])] * 4, strict=True))
        tail = [(stop - prefix, *fields) for stop, *fields in clusters[prefix-1:]]
        if prefix == 8:
            expected = tail
        assert tail == expected, (label[-10:], prefix, tail, expected)
        assert clusters[-1][0] == len(label.encode())
    # A pathological sequence consumes one bounded cluster. Continue
    # shaping the next label and never send the excess marks to Rune.
    huge, after = probe(path, 1, ["e" + "\u0301" * 32000, "x\u030b"])
    assert huge[3:] == (1, 1) and after == rows[0]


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
    assert [row[-1] for row in rows] == [0, 1, 1, 2, 0, 0, 3, 1, 1, 1]
    assert [row[0] for row in rows] == [0, 588, 896, 1484, rows[4][0], rows[4][0], 1792, 896, 896, 896]
    long = probe(path, 1, ["é" * 32768, "漢" * 16000, "fi " * 3000], 84, 1)
    assert long[0][3:] == (32768, 0) and long[1][3:] == (16000, 16000)
    assert long[1][1] == 1778 and long[2][1] > 100 and long[2][4] == 0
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

        def prompt_width():
            row = next(row for row in window.layout.splitlines() if row.split("\t")[2] == "pane-2/prompt")
            return int(row.split("\t")[-1])

        left = prompt(1)
        # Match the actual live prompt width with a new Rust label. This
        # path reuses the same arena for edits between successive frames.
        rows = Path("reference/labels.kn").read_text().splitlines()
        sample = next(line for line in rows if line.startswith("  1 380 0 "))
        label, width, _ = sample.split(maxsplit=3)[3].rsplit(maxsplit=2)
        label = json.loads(label)
        window.send(11, 2, value="a")
        window.send(14, value=label)
        assert prompt(2).text == label and milli(prompt_width()) == int(width)

        # Deliver a fallback mark separately, then replace the selection
        # with a missing glyph and a complete mark in the same window.
        reference = Path("reference/unicode.kn").read_text().splitlines()[2:-1]
        for text in ["x\u030b", "中", "x\u0301", "x\u030b"]:
            row = next(r for r in reference if r.startswith(f'  1 380 0 "{text}" '))
            advance = value(int(row.split('"')[-2].split()[0]))
            window.send(11, 2, value="a")
            for char in text:
                window.send(14, value=char)
            assert prompt(2).text == text and window.focus == len(text.encode())
            assert prompt_width() == ceil((advance - .001) * 64)
            assert prompt(1) == left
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
    frozen("labels.kn", 77)
    frozen("marked.kn", 30)
    unicode_records()
    with TemporaryDirectory() as temp:
        path = Path(temp) / "runs.kn"
        bank_errors(path.parent)
        coverage(path)
        long_runs(path)
        boundaries(path)
        line_breaks(path)
        alphabet(path)
    caret()
    print("desktop fonts: 107 Rune labels, 95 Unicode runs, 108900 advances and pairs, 198 scalars per style, fallback and caret passed")
    timing()
