"""Compare the boxes the Kern window lays out with the boxes Rune laid out.

usage: compare.py BINARY STATE BOXES [PREFIX...]

Runs BINARY on the STATE file, rebuilds each element's Rune path from the
parent, key and child index it prints, and checks every box under the given
path prefixes (all boxes without any) against BOXES, exactly, in thousandths
of a point, and each text width against the text size
Rune reported for it. A prefix starting with = names one path only. Prints
the differences and exits 1 if there are any."""

import json
import re
import subprocess
import sys
from pathlib import Path
from fractions import Fraction

ROLES = ("group", "button", "text", "icon", "separator", "textbox", "slider", "code", "image")
ROW = re.compile(r'^  (\d+) ("(?:[^"\\]|\\.)*") (?:"(?:[^"\\]|\\.)*"|~) "(\w+)" (-?\d+) (-?\d+) (-?\d+) (-?\d+) \d+ (?:"(?:[^"\\]|\\.)*"|~)$')
TEXT = re.compile(r'^  (\d+) (?:"(?:[^"\\]|\\.)*"|~)(?: -?\d+){4} (-?\d+) -?\d+ \d (\d)$', re.M)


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
    """Boxes by path, and each text width by path."""
    done = subprocess.run([binary, state], capture_output=True, timeout=60)
    if done.returncode != 0:
        sys.exit(f"{binary} failed ({done.returncode}): {done.stderr.decode(errors='replace')}")
    return parse_kern(done.stdout.decode())


def parse_kern(output):
    paths, children, boxes, widths = [], {}, {}, {}
    for line in output.splitlines():
        parent, role, key, x, y, w, h, tw = line.split("\t")
        parent = int(parent)
        if not (0 <= int(role) < len(ROLES)) or not (0 <= parent < len(paths) if paths else parent == -1):
            raise ValueError(f"invalid parent or role in {line}")
        index = children.get(parent, 0)
        children[parent] = index + 1
        name = segment(None if key == "~" else key, index)
        path = name if parent < 0 else paths[parent] + "/" + name
        if path in boxes:
            raise ValueError(f"duplicate Kern path {path}")
        paths.append(path)
        boxes[path] = (ROLES[int(role)], milli(int(x)), milli(int(y)), milli(int(w)), milli(int(h)))
        if int(tw) >= 0:
            widths[path] = milli(int(tw))
    return boxes, widths


def rune_boxes(path):
    return parse_rune(Path(path).read_text())


def rows(body, pattern):
    header, *lines = body.strip().splitlines()
    if not header.startswith("n ") or not lines:
        raise ValueError("empty reference table")
    for line in lines:
        match = pattern.fullmatch(line)
        if not match:
            raise ValueError(f"invalid reference row {line}")
        yield match


def parse_rune(source):
    _, body = source.split("table boxes {")
    head, tail = body.split("\n}\n\ntable texts {")
    if not tail.rstrip().endswith("}"):
        raise ValueError("unterminated reference")
    paths, boxes, widths = [], {}, {}
    for m in rows(head, ROW):
        p = json.loads(m.group(2))
        if p in boxes:
            raise ValueError(f"duplicate Rune path {p}")
        if int(m.group(1)) != len(paths):
            raise ValueError(f"out of sequence box {p}")
        paths.append(p)
        boxes[p] = (m.group(3), *(int(m.group(i)) for i in range(4, 8)))
    for m in rows(tail.rstrip()[:-1], TEXT):
        p = paths[int(m.group(1))]
        if p in widths:
            raise ValueError(f"duplicate Rune text {p}")
        widths[p] = int(m.group(2))
    return boxes, widths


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


def differ(ours, theirs, what):
    """Prints each difference; returns how many there are."""
    bad = 0
    for path, value in theirs.items():
        mine = ours.get(path)
        if mine != value:
            bad += 1
            print(f"  {path} {what}\n    rune {value}\n    kern {mine}")
    for path in ours.keys() - theirs.keys():
        bad += 1
        print(f"  {path} {what}\n    rune None\n    kern {ours[path]}")
    return bad


def main():
    binary, state, reference, *prefixes = sys.argv[1:]
    our_boxes, our_widths = kern_boxes(binary, state)
    their_boxes, their_widths = rune_boxes(reference)
    pick = lambda table: {p: v for p, v in table.items() if within(p, prefixes)}
    order = list(pick(our_boxes)) == list(pick(their_boxes))
    if not order:
        print("  element order differs")
    boxes = differ(pick(our_boxes), pick(their_boxes), "box")
    widths = differ(pick(our_widths), pick(their_widths), "text width")
    total = len(pick(their_boxes))
    texts = len(pick(their_widths))
    print(f"{reference}: {total - boxes} of {total} boxes and {texts - widths} of {texts} text widths match")
    sys.exit(1 if boxes or widths or not order else 0)


if __name__ == "__main__":
    main()
