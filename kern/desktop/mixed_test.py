"""Compare real desktop frames with unmodified Rune TextFlow and TextEdit."""
import argparse
from itertools import product
import os
from pathlib import Path
from shutil import copytree
from struct import iter_unpack, pack, unpack_from
import subprocess
from tempfile import TemporaryDirectory
from unittest.mock import patch

from geometry_test import caret, field, replace
from host import connect, Workspace
from navigation_reference import compile_probe, desktop_libraries, PIN, TREE
from navigation_test import select, visual
from paint import Painter, cairo, mixed_fonts
from rune.bidi_hit.test_hit import hit
from rune.grapheme.cases import key_rows
from rune.rtl_nav import cases as nav
from rune.rtl_wrap import cases as wrap

SAMPLES = (
    "سَلام AV.txt", "ab ب cd", "ب a/ب.rs", "abc سلام def", "بَxبِ", "x_1: ب ٣٤",
    "س «Yo»\n١٢", "aب\u2028ب", "س\r\nب\n\nx\n", "x\u2029ب\rAV.txt",
    "ب a/ب.rs "*8, "سَلام AV.txt\n"*6, "x ب\u200dب y", "abc ب " * 20,
)


def f32(v):
    return unpack_from("<f", pack("<f", v))[0]


def glyphs(layout, origin, view):
    status, rows, atoms, _ = unpack_from("<4I", layout)
    assert status == 0 and rows > 0
    order = 16 + 44*rows
    logical = order + 12*atoms
    data = logical + 24*atoms
    for row in range(rows):
        _, _, _, _, _, top, bottom, _ = unpack_from("<I7f", layout, 16+32*row)
        if top+origin >= view or bottom+origin <= 0:
            continue
        baseline, first, last = unpack_from("<fII", layout, 16+32*rows+12*row)
        for i in range(first, last):
            atom, start, pen = unpack_from("<IIf", layout, order+12*i)
            _, _, _, face, _, count = unpack_from("<4IfI", layout, logical+24*atom)
            for j in range(start, start+count):
                glyph, advance, x, y = unpack_from("<Ifff", layout, data+16*j)
                yield face, glyph, f32(pen+x), f32(baseline+y)
                pen = f32(pen+advance)


def compare_frame(w, case, exe):
    x, y, width, _, view = field(w)
    layout, = wrap.capture(exe, [case])
    size = len(case[0].encode())
    first = w.geometry(0, size)
    assert first and first.glyphs, case
    total = count = 0
    for offset in sorted({0, max(0, round(first.height*64)-view)}):
        frame = w.geometry(offset/64, size)
        expected = tuple(glyphs(layout, frame.origin, view/64))
        assert frame.scroll == offset/64 and frame.glyphs == expected, (case, frame, expected)
        total += len(expected)
        points = list(product((0, 960, 2288, width//2, width-320, width-1),
                              (0, view//3, view//2, view-1)))
        queries = [hit(dx/64, dy/64-frame.origin) for dx, dy in points]
        results = iter_unpack("<12i", wrap.rust(exe, [case], [queries]))
        for (dx, dy), reply in zip(points, results, strict=True):
            at, side = reply[:2]
            assert caret(w, x+dx, y+dy, offset) == at, (case, dx, dy, reply)
            previous = w.anchor
            key = 38 + count % 2
            w.send(key, offset, x+dx, y+dy)
            assert visual(w)[:3] == (at if key == 38 else previous, at, side), (
                case, dx, dy, offset, visual(w), reply)
            count += 1
    return total, count


def compare_motion(w, case, exe):
    stops = list(nav.stops(case[0]))
    mid, end = stops[len(stops)//2], stops[-1]
    starts = [(0, 0), (mid, mid), (end, end), (0, end), (end, 0)]
    rows = [(a, b, 0, nav.FREE, nav.SEQUENCES[i % len(nav.SEQUENCES)])
            for i, (a, b) in enumerate(starts*2)]
    records = nav.records(nav.capture(exe, [(case, rows)]))
    steps = boxes = 0
    for a, b, _, _, seq in rows:
        select(w, a, b)
        for key, mods in seq:
            w.send(key, mods)
            raw = next(records)
            expected = tuple(-1 if v == nav.FREE else v for v in unpack_from("<12I", raw))
            assert visual(w) == expected, (case, a, b, seq, key, mods, visual(w), expected)
            frame = w.geometry(0, end)
            expected = tuple(iter_unpack("<Iffff", raw[52:]))
            assert frame.boxes == expected, (case, frame.boxes, expected)
            boxes += len(expected)
            steps += 1
    assert next(records, None) is None and w.record()[1] == case[0].encode()
    return steps, boxes


def directional_arrows(exe):
    text = "أهْلاً"
    positions = [p for data, p in key_rows() if data == text.encode()]
    rows = [(p, p, 0, nav.FREE, ((key, shift),))
            for p, key, shift in product(positions, (0, 1), (0, 1))]
    assert len(rows) == 28
    with connect("empty-light") as w:
        replace(w, text)
        case = (text, 0, field(w, 1)[2]//64, 14, 5)
        snapshots = nav.records(nav.capture(exe, [(case, rows)]))
        for (a, b, _, _, seq), raw in zip(rows, snapshots, strict=True):
            select(w, a, b)
            w.send(*seq[0])
            assert (w.anchor, w.focus) == unpack_from("<II", raw)
            assert w.record()[1] == text.encode()
    print("mixed Rune desktop: 28 directional arrow steps including scalar placement")


def composition_boxes(root, exe):
    """Compare native preedit fragments to the pinned Rune range boxes."""
    from ime import Composition, clauses
    from math import floor

    scene = Workspace(copytree("../store/reference/store", root/"ime-workspace"), editable=True)
    count = 0
    with connect(scene) as w:
        replace(w, "")
        for width in (1420, 480):
            w.send(16, 0, width, 550)
            before = w.handover()
            mark = Composition.begin(w)
            for text, explicit in product(SAMPLES, (False, True)):
                end = min(len(text), 5)
                split = len(text[:end].encode())
                size = len(text.encode())
                parts = ((split, size, 1), (0, split, 0)) if split < size else ((0, size, 0),)
                assert mark.preedit(w, text, 0, end, clauses=parts if explicit else ())
                if explicit:
                    assert clauses(w) == parts
                _, _, limit, _, view = field(w, w.active)
                case = (text, 0, limit//64, 14, 5)
                frame = w.geometry(None, len(text.encode()))
                assert frame and frame.glyphs, case
                layout, = wrap.capture(exe, [case])
                assert frame.glyphs == tuple(glyphs(layout, frame.origin, view/64)), case
                expected = []
                for a, b, target in clauses(w):
                    weight = 1 + target
                    raw = wrap.rust(exe, [case], [[(2, a, b, 0)]])
                    assert unpack_from("<I", raw)[0] * 20 + 4 == len(raw)
                    for _, left, top, right, bottom in iter_unpack("<Iffff", raw[4:]):
                        x0, y0, x1, y1 = (floor(v*64+.5) for v in (left, top, right, bottom))
                        if x1 - x0 > 256:
                            x0, x1 = x0 + 64, x1 - 64
                        x0, x1 = max(0, x0), min(limit, x1)
                        y1 += round(frame.origin*64)
                        y0 = max(0, y0 + round(frame.origin*64), y1 - weight*64)
                        y1 = min(view, y1)
                        if x0 < x1 and y0 < y1:
                            expected.append((x0/64, y0/64, (x1-x0)/64, (y1-y0)/64))
                assert frame.underlines == tuple(expected), (case, frame.underlines, expected)
                assert w.handover() == before
                count += len(expected)
            assert mark.cancel(w)
    print(f"mixed Rune composition: {4*len(SAMPLES)} glyph layouts, {count} underline fragments")


def replay(root):
    checkout, = (Path.home()/".cargo/git/checkouts").glob(f"rune-*/{PIN[:7]}")
    assert subprocess.check_output(["git", "-C", checkout, "rev-parse", "HEAD"],
                                   timeout=10).decode().strip() == PIN
    os.environ["RUNE_ROOT"] = str(checkout)
    libraries = desktop_libraries()
    pointer, motion = (compile_probe(TREE/f"rune/{part}/oracle.rs", root/part, libraries)
                       for part in ("bidi_hit", "visual"))
    directional_arrows(motion)
    composition_boxes(root, pointer)
    totals = [0]*4
    with connect("split-black") as w:
        for width in (2240, 320):
            w.send(16, 0, width, 550)
            for text in SAMPLES:
                replace(w, text)
                case = (text, 0, field(w)[2]//64, 14, 5)
                counts = compare_frame(w, case, pointer) + compare_motion(w, case, motion)
                totals = [a+b for a, b in zip(totals, counts, strict=True)]
    print("mixed Rune desktop: %d glyphs, %d pointer hits, %d steps, %d highlights" % tuple(totals))


def painting():
    faces = mixed_fonts()
    assert faces and [face.text_to_glyphs(0, 0, char, False)[0][0]
                      for face, char in zip(faces, "مA", strict=True)] == [74, 2]
    painter = Painter("split-black")
    surface = cairo.ImageSurface(cairo.FORMAT_ARGB32, 2240, 550)
    ctx = cairo.Context(surface)
    with connect("split-black") as w:
        replace(w, "سَلام AV.txt")
        select(w, 0, 0)
        painter.draw(ctx, w)
        rtl = painter.native["pane-2/prompt"]
        assert rtl.caret == (778.5, 0, 1.5, 29) and painter.ime_cursor
        x, y, width, _, _ = field(w)
        # The explicit scalar API can target a mark. Never draw a guessed
        # native caret at this offset or accept the middle of a UTF-8 scalar.
        w.send(19, 2, x//64+1, y//64+1)
        assert w.focus == 2 and w.geometry(0, 17) is None
        w.send(19, 1, x//64+1, y//64+1)
        assert w.focus == 2
        select(w, 0, 0)
        w.send(29, 1)
        replace(w, "abc سلام def")
        select(w, 0, 6)
        painter.draw(ctx, w)
        second = painter.native["pane-2/prompt"]
        assert second.glyphs == rtl.glyphs and not any(second.caret) and not second.boxes
        first = painter.native["pane-1/prompt"]
        assert len(first.boxes) == 2
        a, b, *_ = field(w, 1)
        pixels = surface.get_data()

        def blue(dx):
            pos = (b//64+1)*surface.get_stride() + 4*(a//64+dx)
            return int.from_bytes(pixels[pos:pos+4], "little") == 0xff2f5aa4

        assert blue(5) and not blue(35) and blue(47)
        select(w, 6, 0)
        painter.draw(ctx, w)
        assert painter.native["pane-1/prompt"].boxes == first.boxes
        event = painter.pointer_event(w, (x+width-64)/64, y/64+5)
        assert event[0] == 38
        w.send(*event)
        assert w.active == 2 and w.focus == 0 and w.record()[1] == "سَلام AV.txt".encode()
        w.send(29, 1)
        assert (w.anchor, w.focus) == (6, 0)
        assert w.mixed_pane(5, 0) is None
        with patch("paint.mixed_fonts", return_value=None):
            painter.draw(ctx, w)
            assert "pane-1/prompt" not in painter.native
            assert painter.pointer_event(w, a/64+5, b/64+5)[0] == 19
        replace(w, "ب"*2048)
        assert w.geometry(0, 4096).glyphs
        replace(w, "سَلام AV.txt\nب\nABC")
        select(w, 4, 4)
        w.send(3, 1)
        assert visual(w)[3] > 0
        w.send(16, 0, 1400, 550)
        assert visual(w)[3] == -1


def transfer(root):
    scene = Workspace(copytree("../store/reference/store", root/"workspace"), editable=True)
    with connect(scene) as w:
        replace(w, "سَلام AV.txt\nب\nABC")
        select(w, 4, 4)
        w.send(3, 1)
        before = visual(w)
        assert before[3] > 0
        state = w.handover()
    with connect(scene, state=state) as w:
        assert visual(w) == before and w.handover() == state
        w.send(12, value="x")
        w.send(11, 2, value="z")
        assert visual(w)[:2] == before[:2]
    # Simulate a column left of zero carried over from a narrower pane.
    end = int.from_bytes(state[:4], "little")
    signed = bytearray(state)
    signed[end+19] |= 128
    with connect(scene, state=signed) as w:
        assert visual(w)[3] == before[3] | 0x80000000 and w.handover() == signed
        w.send(0)
        assert visual(w)[3] == -1
    signed[end+24:end+28] = bytes(4)
    try:
        with connect(scene, state=signed):
            raise AssertionError("accepted sign without a preferred column")
    except ValueError as error:
        assert "invalid signed column" in str(error)


def refusals():
    with connect("split-black") as w:
        for text in ("abc אב", "ب אב", "ب👍", "ب é", "س"*2049):
            replace(w, text)
            assert w.geometry(0, len(text.encode())) is None, text[:12]
            assert visual(w) == (-1,)
            x, y, *_ = field(w)
            assert caret(w, x, y) == -1
            assert w.record()[1] == text.encode()
        replace(w, "abc")
        assert w.geometry(0, 3).lines


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--rust", action="store_true")
    args = parser.parse_args()
    refusals()
    with Path("build/desktop.faces").open("rb") as file:
        if file.read(4) != pack("<I", 5):
            if args.rust:
                raise SystemExit("mixed replay needs the reviewed Noto Sans Arabic face")
            print("mixed desktop: fallback only, optional Arabic face unavailable")
            return
    with TemporaryDirectory() as tmp:
        root = Path(tmp)
        if args.rust:
            replay(root)
        painting()
        transfer(root)
    print("mixed desktop paint, pane switching, refusal and handover passed")


if __name__ == "__main__":
    main()
