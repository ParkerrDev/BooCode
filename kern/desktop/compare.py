"""Compare the boxes the Kern window lays out with the boxes Rune laid out.

usage: compare.py BINARY STATE BOXES [PREFIX...]

Runs BINARY on the STATE file, rebuilds each element's Rune path from the
parent, key and child index it prints, and checks every box under the given
path prefixes (all boxes without any) against BOXES, exactly, in thousandths
of a point. A prefix starting with = names one path only. Prints the
differences and exits 1 if there are any."""

import json
import re
import subprocess
import sys
from fractions import Fraction

ROLES = ("group", "button", "text", "icon", "separator", "textbox", "slider", "code")
ROW = re.compile(r'^  \d+ ("(?:[^"\\]|\\.)*") (?:"(?:[^"\\]|\\.)*"|~) "(\w+)" (-?\d+) (-?\d+) (-?\d+) (-?\d+) ', re.M)


def segment(key, index):
    """A path segment as Rune writes it (rune runtime/commit/path.rs)."""
    if key is None:
        return f"#{index}"
    plain = key and "/" not in key and not key.startswith("#!")
    plain = plain and not re.fullmatch(r"#\d+|#p\d*", key)
    if plain:
        return key
    return "#!" + key.replace("%", "%25").replace("/", "%2F")


def milli(sixty_fourths):
    """Thousandths of a point, rounded half away from zero as Rust rounds."""
    v = Fraction(sixty_fourths * 1000, 64)
    whole = abs(v).numerator // abs(v).denominator
    if abs(v) - whole >= Fraction(1, 2):
        whole += 1
    return whole if v >= 0 else -whole


def kern_boxes(binary, state):
    done = subprocess.run([binary, state], capture_output=True, timeout=60)
    if done.returncode != 0:
        sys.exit(f"{binary} failed ({done.returncode}): {done.stderr.decode(errors='replace')}")
    paths, children, boxes = [], {}, {}
    for line in done.stdout.decode().splitlines():
        parent, role, key, x, y, w, h = line.split("\t")
        parent = int(parent)
        index = children.get(parent, 0)
        children[parent] = index + 1
        name = segment(None if key == "~" else key, index)
        path = name if parent < 0 else paths[parent] + "/" + name
        paths.append(path)
        boxes[path] = (ROLES[int(role)], milli(int(x)), milli(int(y)), milli(int(w)), milli(int(h)))
    return boxes


def rune_boxes(path):
    text = open(path).read().split("table texts")[0]
    return {
        json.loads(m.group(1)): (m.group(2), *(int(m.group(i)) for i in range(3, 7)))
        for m in ROW.finditer(text)
    }


def within(path, prefixes):
    if not prefixes:
        return True
    for p in prefixes:
        if p.startswith("="):
            if path == p[1:]:
                return True
        elif path == p or path.startswith(p + "/"):
            return True
    return False


def main():
    binary, state, reference, *prefixes = sys.argv[1:]
    ours = {p: b for p, b in kern_boxes(binary, state).items() if within(p, prefixes)}
    theirs = {p: b for p, b in rune_boxes(reference).items() if within(p, prefixes)}
    bad = 0
    for path, box in theirs.items():
        mine = ours.get(path)
        if mine != box:
            bad += 1
            print(f"  {path}\n    rune {box}\n    kern {mine}")
    for path in ours.keys() - theirs.keys():
        bad += 1
        print(f"  {path}\n    rune None\n    kern {ours[path]}")
    print(f"{reference}: {len(theirs) - bad} of {len(theirs)} boxes match")
    sys.exit(1 if bad else 0)


if __name__ == "__main__":
    main()
