"""Render a frame through Kern's CPU renderer and compare it with Rune's.

usage: render.py PAINT DIR SCENE [--linear] [--within N] [--records FILE] [-o OUT.png]

PAINT is the Kern renderer built from rune/paint in the Kern tree. DIR holds
what desktop/src/samples/kern_reference.rs wrote for SCENE: the paint
instances, the glyph and image atlases, the clear color and Rune's own GPU
frame. The records drawn are Rune's instances, or with --records a file of
records in the same 128-byte layout (the Kern window's own). Writes the
frame as a PNG and prints how many pixels differ from Rune's frame, how
many by more than 2 and the largest difference.

Rune blends in encoded sRGB on the desktop's 8-bit targets and Kern's
renderer in linear light only, so by default the instances' colors are
moved into linear light first: solid colors then match, edges and glyphs
do not. With --linear the scene is the one the generator laid out and drew
blended in linear light, which Kern's renderer should match. With --within
it fails when a pixel differs by more than N.

The renderer bounds its work at width * height * records <= 2^26, which a
whole desktop frame passes many times over, so the frame is drawn in tiles:
each tile gets the records whose box (with a margin for soft edges) meets
it, moved by the tile's origin."""

import argparse
import struct
import subprocess
import sys
import zlib
from pathlib import Path

RECORD = 128
TILE = 128
MARGIN = 48
WORK = 1 << 26
BOUND = 1000000.0


def sized(path):
    data = path.read_bytes()
    w, h = struct.unpack_from("<II", data)
    if len(data) - 8 not in (w * h, w * h * 4):
        sys.exit(f"{path}: expected {w} by {h} pixels")
    return w, h, data[8:]


def atlases(scene_dir, scene):
    aw, ah, glyphs = sized(scene_dir / f"{scene}.glyphs")
    iw, ih, images = sized(scene_dir / f"{scene}.images")
    words = (scene_dir / f"{scene}.clear").read_text().split()
    clear = [struct.unpack("<f", struct.pack("<I", int(w)))[0] for w in words]
    return aw, ah, glyphs, struct.pack("<II", iw, ih) + images, linear(clear)


def decode(c):
    """Linear light of one encoded sRGB channel."""
    return c / 12.92 if c <= 0.04045 else ((c + 0.055) / 1.055) ** 2.4


def linear(rgba):
    """Premultiplied linear color of a premultiplied encoded sRGB color."""
    r, g, b, a = rgba
    if a <= 0:
        return [0.0, 0.0, 0.0, 0.0]
    return [decode(min(c / a, 1.0)) * a for c in (r, g, b)] + [a]


def relit(record):
    """A record whose colors Rune encoded for sRGB blending, in linear light.

    Rune blends in encoded sRGB on 8-bit targets; Kern's renderer blends in
    linear light only. Solid colors then match, edges and glyphs do not."""
    v = list(struct.unpack("<28f4I", record))
    if v[17] in (0, 1, 2, 3, 4, 5, 6):
        v[8:12] = linear(v[8:12])
        v[12:16] = linear(v[12:16])
    return struct.pack("<28f4I", *v)


def moved(record, dx, dy):
    """A record drawn from a tile at (dx, dy): its box and clip moved."""
    v = list(struct.unpack("<28f4I", record))
    v[0] -= dx
    v[1] -= dy
    # An unclipped record's clip is the renderer's bound itself, so keep
    # the moved clip inside it.
    for i, d in ((24, dx), (25, dy), (26, dx), (27, dy)):
        v[i] = max(-BOUND, min(BOUND, v[i] - d))
    return struct.pack("<28f4I", *v)


def meets(record, x, y, w, h):
    rx, ry, rw, rh = struct.unpack_from("<4f", record)
    cx0, cy0, cx1, cy1 = struct.unpack_from("<4f", record, 96)
    x0, y0 = max(rx, cx0) - MARGIN, max(ry, cy0) - MARGIN
    x1, y1 = min(rx + rw, cx1) + MARGIN, min(ry + rh, cy1) + MARGIN
    return x0 < x + w and x1 > x and y0 < y + h and y1 > y


def tile(paint, parts, records, x, y, w, h):
    """RGBA rows of one tile of the frame."""
    aw, ah, glyphs, images, clear = parts
    mine = [moved(r, x, y) for r in records if meets(r, x, y, w, h)]
    if w * h * max(len(mine), 1) > WORK:
        sys.exit(f"a {w} by {h} tile at {x}, {y} meets {len(mine)} records, past the renderer's bound")
    head = struct.pack("<4s5I4f", b"KRI3", w, h, len(mine), aw, ah, *clear)
    stream = head + glyphs + images + b"".join(mine)
    done = subprocess.run([paint], input=stream, capture_output=True, timeout=60)
    if done.returncode != 0 or len(done.stdout) != w * h * 4:
        sys.exit(f"paint failed on the tile at {x}, {y} ({done.returncode})")
    return done.stdout


def frame(paint, scene_dir, scene, records, width, height):
    """The whole frame, drawn tile by tile."""
    parts = atlases(scene_dir, scene)
    out = bytearray(width * height * 4)
    for y in range(0, height, TILE):
        for x in range(0, width, TILE):
            w, h = min(TILE, width - x), min(TILE, height - y)
            rgba = tile(paint, parts, records, x, y, w, h)
            for row in range(h):
                at = ((y + row) * width + x) * 4
                out[at:at + w * 4] = rgba[row * w * 4:(row + 1) * w * 4]
    return bytes(out)


def png_size(path):
    data = path.read_bytes()
    return struct.unpack(">II", data[16:24])


def read_png(path):
    """RGBA8 rows of an 8-bit RGBA, non-interlaced PNG."""
    data = path.read_bytes()
    pos, chunks = 8, []
    w = h = 0
    while pos < len(data):
        n, kind = struct.unpack_from(">I4s", data, pos)
        body = data[pos + 8:pos + 8 + n]
        if kind == b"IHDR":
            w, h, depth, color = struct.unpack(">IIBB", body[:10])
            if depth != 8 or color != 6:
                sys.exit(f"{path}: expected 8-bit RGBA")
        elif kind == b"IDAT":
            chunks.append(body)
        pos += 12 + n
    raw = zlib.decompress(b"".join(chunks))
    stride = w * 4
    out = bytearray()
    prev = bytearray(stride)
    for y in range(h):
        f = raw[y * (stride + 1)]
        line = bytearray(raw[y * (stride + 1) + 1:(y + 1) * (stride + 1)])
        for i in range(stride):
            a = line[i - 4] if i >= 4 else 0
            b = prev[i]
            c = prev[i - 4] if i >= 4 else 0
            if f == 1:
                line[i] = (line[i] + a) & 255
            elif f == 2:
                line[i] = (line[i] + b) & 255
            elif f == 3:
                line[i] = (line[i] + (a + b) // 2) & 255
            elif f == 4:
                p = a + b - c
                pa, pb, pc = abs(p - a), abs(p - b), abs(p - c)
                line[i] = (line[i] + (a if pa <= pb and pa <= pc else b if pb <= pc else c)) & 255
        out += line
        prev = line
    return w, h, bytes(out)


def write_png(path, w, h, rgba):
    def chunk(kind, body):
        return struct.pack(">I", len(body)) + kind + body + struct.pack(">I", zlib.crc32(kind + body))

    rows = b"".join(b"\0" + rgba[y * w * 4:(y + 1) * w * 4] for y in range(h))
    path.write_bytes(
        b"\x89PNG\r\n\x1a\n"
        + chunk(b"IHDR", struct.pack(">IIBBBBB", w, h, 8, 6, 0, 0, 0))
        + chunk(b"IDAT", zlib.compress(rows, 9))
        + chunk(b"IEND", b"")
    )


def main():
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("paint", type=Path)
    cli.add_argument("dir", type=Path)
    cli.add_argument("scene")
    cli.add_argument("--linear", action="store_true")
    cli.add_argument("--within", type=int)
    cli.add_argument("--records", type=Path)
    cli.add_argument("-o", type=Path)
    args = cli.parse_args()
    kind = ".linear" if args.linear else ""
    data = (args.records or args.dir / f"{args.scene}{kind}.instances").read_bytes()
    if len(data) % RECORD:
        sys.exit("records are not whole 128-byte instances")
    records = [data[i:i + RECORD] for i in range(0, len(data), RECORD)]
    if not args.linear:
        records = [relit(r) for r in records]
    rune = args.dir / f"{args.scene}{kind}.png"
    w, h = png_size(rune)
    ours = frame(args.paint, args.dir, args.scene, records, w, h)
    if args.o:
        write_png(args.o, w, h, ours)
    _, _, theirs = read_png(rune)
    worst, count, far = 0, 0, 0
    for i in range(0, len(ours), 4):
        d = max(abs(ours[i + k] - theirs[i + k]) for k in range(4))
        count += d > 0
        far += d > 2
        worst = max(worst, d)
    print(f"{args.scene}{kind}: {count} of {w * h} pixels differ from Rune's frame, "
          f"{far} by more than 2, by at most {worst}")
    if args.within is not None and worst > args.within:
        sys.exit(1)


if __name__ == "__main__":
    main()
