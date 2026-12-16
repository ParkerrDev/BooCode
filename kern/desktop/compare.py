"""Compare the boxes the Kern window lays out with the boxes Rune laid out.

usage: compare.py BINARY STATE BOXES [--rects RECTS --undrawn N] [--paint OUT] [PREFIX...]

Runs BINARY on the STATE file, rebuilds each element's Rune path from the
parent, key and child index it prints, and checks every box under the given
path prefixes (all boxes without any) against BOXES, exactly, in thousandths
of a point, and the widest line of each wrapping text against the text size
Rune reported for it. A prefix starting with = names one path only.

Where BOXES holds an inks table, also checks the color each text and icon
draws in, by path, to 3 millionths. Where BOXES holds a hits table, also checks the element that takes pointer
input at each point of its grid, by path; where it holds a palette table,
the palette the window chose for its theme.

With --rects, also checks the window's paint records against Rune's rect
instances in RECTS: each record must be the next of Rune's in paint order,
skipping only rects the window does not draw yet, exactly N of them.
Geometry must match to the millionth, colors to 3 millionths (Kern raises to
powers by Newton's method where Rune calls powf). With --paint, writes the
records as Rune instances (128 bytes each) for render.py --records. Prints
the differences and exits 1 if there are any."""

import argparse
import json
import re
import struct
import subprocess
import sys
from fractions import Fraction

ROLES = ("group", "button", "text", "icon", "separator", "textbox", "slider", "code")
ROW = re.compile(r'^  (\d+) ("(?:[^"\\]|\\.)*") (?:"(?:[^"\\]|\\.)*"|~) "(\w+)" (-?\d+) (-?\d+) (-?\d+) (-?\d+) ', re.M)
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


def kern_run(binary, state):
    """The element lines and the paint records the window prints."""
    done = subprocess.run([binary, state], capture_output=True, timeout=60)
    if done.returncode != 0:
        sys.exit(f"{binary} failed ({done.returncode}): {done.stderr.decode(errors='replace')}")
    lines = done.stdout.decode().splitlines()
    records, hits, palette = [], [], None
    for line in lines:
        if line.startswith("C\t"):
            palette = [int(v) for v in line.split("\t")[1:]]
        elif line.startswith("P\t"):
            bits = [int(v) for v in line.split("\t")[1:]]
            records.append([struct.unpack("<f", struct.pack("<I", b))[0] for b in bits])
        elif line.startswith("H\t"):
            hits.append([int(v) for v in line.split("\t")[1:]])
    elements = [l for l in lines if not l.startswith(("C\t", "P\t", "H\t", "T\t"))]
    return elements, records, hits, palette


def rune_palette(path):
    """The palette in BOXES, or None."""
    body = open(path).read().partition("table palette {")[2].partition("}")[0]
    rows = body.strip().splitlines()[1:]
    return [int(v) for v in rows[0].split()] if rows else None


def kern_paths(lines):
    """Each node's Rune path, in node order."""
    paths, children = [], {}
    for line in lines:
        parent, _, key = line.split("\t")[:3]
        parent = int(parent)
        index = children.get(parent, 0)
        children[parent] = index + 1
        name = segment(None if key == "~" else key, index)
        paths.append(name if parent < 0 else paths[parent] + "/" + name)
    return paths


def points(runs, paths):
    """The path (or None) at each grid point of a list of runs."""
    at = {}
    for y, x, count, n in runs:
        for i in range(count):
            at[(x + 8 * i, y)] = paths[n] if n >= 0 else None
    return at


def rune_hits(path):
    """Rune's hit runs and the path of each element number."""
    text = open(path).read()
    paths = {int(m.group(1)): json.loads(m.group(2)) for m in ROW.finditer(text)}
    body = text.partition("table hits {")[2].partition("}")[0].strip().splitlines()[1:]
    runs = [[int(v) for v in line.split()] for line in body]
    return runs, [paths.get(i) for i in range(max(paths) + 1)]


def check_hits(ours, theirs):
    """Prints the first differing points; returns how many differ."""
    bad = [p for p in theirs if ours.get(p, "missing") != theirs[p]]
    bad += [p for p in ours.keys() - theirs.keys()]
    for x, y in sorted(bad)[:12]:
        print(f"  hit at {x},{y}\n    rune {theirs.get((x, y))}\n    kern {ours.get((x, y))}")
    return len(bad)


def bits(v):
    return struct.unpack("<f", struct.pack("<I", int(v)))[0]


def kern_boxes(lines):
    """Boxes, the widest line of each wrapping text and inks, by path."""
    paths, children, boxes, widths, inks = [], {}, {}, {}, {}
    for line in lines:
        parent, role, key, x, y, w, h, tw, *ink = line.split("\t")
        parent = int(parent)
        index = children.get(parent, 0)
        children[parent] = index + 1
        name = segment(None if key == "~" else key, index)
        path = name if parent < 0 else paths[parent] + "/" + name
        paths.append(path)
        boxes[path] = (ROLES[int(role)], milli(int(x)), milli(int(y)), milli(int(w)), milli(int(h)))
        if int(tw) >= 0:
            widths[path] = milli(int(tw))
        if ink and ink != ["~"]:
            inks[path] = tuple(bits(v) for v in ink)
    return boxes, widths, inks


def rune_inks(path):
    """The color of each text and icon by path, in millionths."""
    text = open(path).read()
    if "table inks {" not in text:
        return None
    paths = {int(m.group(1)): json.loads(m.group(2)) for m in ROW.finditer(text)}
    body = text.partition("table inks {")[2].partition("}")[0].strip().splitlines()[1:]
    rows = [[int(v) for v in line.split()] for line in body]
    return {paths[r[0]]: tuple(r[1:]) for r in rows}


def check_inks(ours, theirs):
    """Prints the first differing colors; returns how many differ."""
    near = lambda a, b: a is not None and all(abs(round(x * 1e6) - y) <= 3 for x, y in zip(a, b))
    bad = [p for p in theirs if not near(ours.get(p), theirs[p])]
    bad += sorted(ours.keys() - theirs.keys())
    for p in bad[:12]:
        mine = ours.get(p)
        print(f"  {p} ink\n    rune {theirs.get(p)}\n    kern {mine and tuple(round(v * 1e6) for v in mine)}")
    return len(bad)


def rune_boxes(path):
    """Boxes by path, and the text width Rune reported for each wrapping text."""
    head, _, tail = open(path).read().partition("table texts")
    paths, boxes = {}, {}
    for m in ROW.finditer(head):
        p = json.loads(m.group(2))
        paths[m.group(1)] = p
        boxes[p] = (m.group(3), *(int(m.group(i)) for i in range(4, 8)))
    widths = {paths[m.group(1)]: int(m.group(2)) for m in TEXT.finditer(tail) if m.group(3) == "1"}
    return boxes, widths


def rune_rects(path):
    """Rune's rect instances, each 28 fields in millionths."""
    body = open(path).read().partition("table rects {")[2].partition("}")[0]
    return [[int(v) for v in line.split()] for line in body.strip().splitlines()[1:]]


COLORS = range(8, 16)


def same(mine, theirs):
    """Whether a record in floats matches one of Rune's in millionths."""
    for i, (a, b) in enumerate(zip(mine, theirs)):
        v = round(a * 1e6)
        if (abs(v - b) > 3) if i in COLORS else (v != b):
            return False
    return True


def show(fields):
    return " ".join(f"{v:g}" for v in fields)


def check_rects(records, rects, undrawn):
    """Matches records to Rune's rects in order; returns the problems."""
    bad, j, skipped = 0, 0, []
    for k, mine in enumerate(records):
        at = next((i for i in range(j, len(rects)) if same(mine, rects[i])), None)
        if at is None:
            bad += 1
            near = min(rects, key=lambda r: sum(abs(round(a * 1e6) - b) for a, b in zip(mine[:4], r[:4])))
            print(f"  paint record {k} matches no rect of Rune's\n    kern {show(mine)}\n"
                  f"    rune {show(v / 1e6 for v in near)}")
            continue
        skipped += range(j, at)
        j = at + 1
    skipped += range(j, len(rects))
    if len(skipped) != undrawn:
        bad += 1
        for i in skipped:
            print(f"  rect {i} not drawn: {show(v / 1e6 for v in rects[i])}")
    return bad, len(rects) - len(skipped)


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
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("binary")
    cli.add_argument("state")
    cli.add_argument("reference")
    cli.add_argument("--rects")
    cli.add_argument("--undrawn", type=int, default=0)
    cli.add_argument("--paint")
    cli.add_argument("prefixes", nargs="*")
    args = cli.parse_args()
    lines, records, our_hits, our_palette = kern_run(args.binary, args.state)
    if args.paint:
        with open(args.paint, "wb") as f:
            for r in records:
                f.write(struct.pack("<28f4I", *r, 0, 0, 0, 0))
    our_boxes, our_widths, our_inks = kern_boxes(lines)
    their_boxes, their_widths = rune_boxes(args.reference)
    pick = lambda table: {p: v for p, v in table.items() if within(p, args.prefixes)}
    boxes = differ(pick(our_boxes), pick(their_boxes), "box")
    widths = differ(pick(our_widths), pick(their_widths), "text width")
    total = len(pick(their_boxes))
    texts = len(pick(their_widths))
    report = f"{total - boxes} of {total} boxes and {texts - widths} of {texts} wrapped text widths match"
    inks = 0
    their_inks = rune_inks(args.reference)
    if their_inks is not None:
        inks = check_inks(pick(our_inks), pick(their_inks))
        report += f"; {len(pick(their_inks)) - inks} of {len(pick(their_inks))} text and icon colors match"
    hits = 0
    runs, rune_paths = rune_hits(args.reference)
    if runs:
        theirs = points(runs, rune_paths)
        hits = check_hits(points(our_hits, kern_paths(lines)), theirs)
        report += f"; {len(theirs) - hits} of {len(theirs)} hit points match"
    colors = 0
    their_palette = rune_palette(args.reference)
    if their_palette:
        colors = int(our_palette != their_palette)
        if colors:
            print(f"  palette\n    rune {their_palette}\n    kern {our_palette}")
        report += "; the palette " + ("differs" if colors else "matches")
    paint = 0
    if args.rects:
        rects = rune_rects(args.rects)
        paint, drawn = check_rects(records, rects, args.undrawn)
        report += f"; {drawn} of {len(rects)} rects drawn and matched"
    print(f"{args.reference}: {report}")
    sys.exit(1 if boxes or widths or inks or hits or colors or paint else 0)


if __name__ == "__main__":
    main()
