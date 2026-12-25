"""Compare two local renderers on identical disposable histories, without GTK."""
from argparse import ArgumentParser
from contextlib import closing
from hashlib import sha256
import json
import os
from pathlib import Path
from random import Random
from statistics import median
import subprocess
from tempfile import TemporaryDirectory
from time import perf_counter_ns as clock
from unittest.mock import patch

import build
import host
import rewind
from catalog_test import click
from host import HERE, connect
from rewind_test import MESSAGES, replace, rows, sample
from search import Search


def corpus(kind, count):
    rng = Random(719)
    sentences = (
        "Review the parser after moving each buffer into a separate file.",
        "What happens if an offset exceeds the upper bound?",
        "Compare both paths, collect timings and check that all tests still pass.",
        "Try AV pairs, office affinity, 15:30 and (12.04) too.",
        "I saved the changes to src/layout.rs and removed the unused margin.",
        "The first entry is 0.5% wider. Keep the original width.",
        "Can you add a test for the last line and another for empty input?",
        "Check 0 <= x < 4096 before fetching the row.",
    )
    for i in range(count):
        text = f"{i:04d}: " + " ".join(rng.sample(sentences, len(sentences)))
        if kind == "ascii":
            assert len(text[:256].encode()) == 256
            yield text[:256]
            continue
        body = text[:rng.randrange(92, 313)]
        extra = rng.choice(("Café, é, 漢字。", "Пример 3.14 / κόσμος", "👩🏽‍💻 • résumé", "x = a + b;"))
        if i % 6 == 1:
            yield f"**Result {i}** for `file_{i}.rs` ({extra})\n\n{body}"
        elif i % 6 == 3:
            yield f"{body}\n\n```rust\nlet n = next({i}); // {extra}\n```"
        else:
            yield f"{body} {extra} [{i}]."


def history(root, kind, count):
    scene = sample(root, "workspace")
    replace(scene, "panes", ((0, 101),))
    prefix = tuple((i, 101, "assistant" if i % 2 == 0 else "user", text, None)
                   for i, text in enumerate(corpus(kind, count), 1))
    latest = list(MESSAGES)
    if kind == "mixed":
        latest[2] = (*latest[2][:3], "\n".join(corpus(kind, 32)), None)
    replace(scene, "messages", prefix + tuple(latest))
    return scene


def frame(window):
    return (window.layout, window.tree, window.active, window.scroll, window.anchor,
            window.focus, window.handover(), window.measured_rows())


def trial(root, binary, kind, count):
    # Only switch the renderer. Both runs use today's identical workspace,
    # native store, review command and controller.
    scene = history(root, kind, count)
    (root/"build").mkdir()
    for suffix in ("", ".faces", ".words"):
        (root/"build"/("desktop"+suffix)).symlink_to(Path(str(binary)+suffix))
    for path in ("workspace.kn", "build/store"):
        (root/path).symlink_to(HERE/path)
    owner = rewind.Rewind(Search(scene))
    timings = {}
    frames = []
    read = rewind.review

    def proof(*args):
        start = clock()
        result = read(*args)
        timings["read"] = clock() - start
        return result

    with patch.object(host, "HERE", root), patch.object(rewind, "review", proof):
        start = clock()
        with connect(scene) as source:
            timings["open"] = clock() - start
            frames.append(frame(source))
            assert frames[-1][-1]
            source.send(14, value="private é")
            source.send(17, 1, 510, 320)
            frames.append(frame(source))
            assert frames[-1][3] != frames[0][3]
            start = clock()
            source.send(16, 0, 770, 650)
            timings["resize"] = clock() - start
            frames.append(frame(source))
            assert frames[-1][-1] != frames[0][-1]
            start = clock()
            page = owner.open(source)
            timings["review"] = clock() - start
            timings["view"] = timings["review"] - timings["read"]
            try:
                frames.append((page.window.tree, page.window.layout, page.target))
                start = clock()
                name, target = click(page.window, "rewind-confirm")
                assert name == "confirm-rewind"
                with closing(owner.confirm(page, source, target)) as result:
                    timings["confirm"] = clock() - start
                    frames.append(frame(result.window))
            finally:
                owner.close(page)
    original = rows(scene, "messages", 101)
    branch = rows(scene, "messages", 103)
    assert len(original) == count + 4 and len(branch) == count + 2
    assert [r[1:3] for r in original[:-2]] == [r[1:3] for r in branch]
    return frames, timings


def control(root):
    binary = root / "desktop"
    path = root / "desktop.kn"
    path.write_text(build.source(cached=False))
    for suffix in (".faces", ".words"):
        binary.with_suffix(suffix).symlink_to(HERE / "build" / ("desktop" + suffix))
    subprocess.run([os.environ["KERN"], "build", path, "--io", "--spawn", "--opt", "--include", os.environ["KERN_TREE"],
                    "-o", binary], check=True, timeout=300)
    return binary


def check_labels(root, binaries, kind, count):
    # Check every row even when it never enters the live viewport. Vary
    # context across fresh strings while reusing glyphs, pairs and styles.
    samples = list(corpus(kind, count))
    assert len(set(samples)) == count
    for text in ("0:00 0.00 10:00 00:12:34 <=> -> >= !! ?! <-", "Ωéő字ȷ AV ÁV 漢字 👩🏽‍💻",
                 "0" * 1023 + "=>12:34", "é " * 350):
        samples.extend(f"{text} {i}" for i in range(11))
    path = root / "labels.kn"
    for columns in ("record", "anywhere tw th lines"):
        lines = ["table labels {", f"style width wrap text {columns}"]
        for i, text in enumerate(samples):
            tail = '""' if columns == "record" else f'{i % 2} 0 0 ""'
            lines.append(f"{i % 11} {71 + i % 679} 1 {json.dumps(text, ensure_ascii=False)} {tail}")
        path.write_text("\n".join(lines + ["}", ""]))
        before, after = (subprocess.check_output([exe, path, "--measure"], timeout=60)
                         for exe in binaries)
        assert before.count(b"\n") == len(samples) and before == after, (kind, columns)


def measure(root, args):
    binaries = (args.baseline.resolve() if args.baseline else control(root), HERE/"build/desktop")
    for binary in binaries:
        print(binary.name, sha256(binary.read_bytes()).hexdigest())
    for kind in ("ascii", "mixed"):
        check_labels(root, binaries, kind, args.rows)
        samples = [[], []]
        for i in range(args.pairs):
            expected = None
            for index in (i % 2, 1-i % 2):
                with TemporaryDirectory() as folder:
                    frames, ns = trial(Path(folder), binaries[index], kind, args.rows)
                if expected is not None:
                    assert frames == expected, (kind, i, index)
                expected = frames
                samples[index].append(ns)
                print(kind, i, index, ns, flush=True)
        for index, group in enumerate(samples):
            print(kind, index, "median ms",
                  {k: round(median(s[k] for s in group)/1e6, 2) for k in group[0]}, flush=True)


def main():
    parser = ArgumentParser(description=__doc__)
    parser.add_argument("baseline", nargs="?", type=Path, help="default builds a control with stock Rune")
    parser.add_argument("--pairs", type=int, default=6, choices=range(1, 31))
    parser.add_argument("--rows", type=int, default=1000)
    args = parser.parse_args()
    assert 32 <= args.rows <= 1000 and args.rows % 2 == 0
    with TemporaryDirectory() as folder:
        measure(Path(folder), args)


if __name__ == "__main__":
    main()
