"""Compare pointer targets with Rune's ordered tree, including misses."""
from pathlib import Path
import subprocess
import tempfile

from compare import rune_boxes


def check(scene, state):
    paths = list(rune_boxes(scene.with_suffix(".boxes.kn"))[0])
    lines = scene.with_suffix(".hits.kn").read_text().splitlines()
    if lines[:2] != ["table hits {", "  x y node"] or lines[-1] != "}":
        raise ValueError(f"invalid hit table for {scene}")
    probes = [tuple(map(int, line.split())) for line in lines[2:-1]]
    if not probes or not any(n == -1 for x, y, n in probes):
        raise ValueError(f"missing hit probes for {scene}")
    queries = "".join(f"  {x} {y}\n" for x, y, _ in probes)
    state.write_text(scene.read_text() + "\ntable probes {\n  x y\n" + queries + "}\n")
    result = subprocess.run(["build/desktop", state], capture_output=True, timeout=10, check=True)
    matches = 0
    for (x, y, expected), actual in zip(probes, map(int, result.stdout.splitlines()), strict=True):
        if expected == actual:
            matches += 1
        else:
            want = paths[expected] if expected >= 0 else None
            got = paths[actual] if actual >= 0 else None
            print(f"{scene.stem} ({x}, {y}) Rune {want}, Kern {got}")
    return matches, len(probes)


with tempfile.TemporaryDirectory() as tmp:
    counts = [check(path.with_suffix("").with_suffix(".kn"), Path(tmp) / "test.kn")
              for path in sorted(Path("reference").glob("*.boxes.kn"))]
    good = sum(n for n, _ in counts)
    total = sum(n for _, n in counts)
    print(f"desktop hit tests: {good} of {total} picks match")
    if not total or good != total:
        raise SystemExit(1)
