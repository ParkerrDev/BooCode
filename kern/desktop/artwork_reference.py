"""Rebuild icon fixtures with independent Rune probes.

The provider probe reads a little-endian u32 pixel side followed by an SVG document
from stdin and writes the straight RGBA bytes from rune_image::svg_rgba.
Use Rune 6310d14246e7dc3955f74990ef5604388c18e086 with its svg feature.
The controls probe reads the same size prefix followed by an SVG body.
It writes rune_text::OwnedIcon::from_parts("control", 24.0, body).coverage(side).
"""
from pathlib import Path
import re
from struct import iter_unpack, pack
from subprocess import check_output
import sys
from zlib import compress

HERE = Path(__file__).resolve().parent
SIZES = (13, 14, 16, 17, 18, 24, 30, 60, 120)


SIDES = (12, 13, 14, 15, 16, 17, 18, 19, 24, 26, 28, 30, 32, 34, 36, 38, 48, 60, 96)


def controls(probe):
    result = bytearray()
    source = (HERE.parents[1] / "desktop/src/controls.rs").read_text()
    paths = re.findall(r'^    \w+, "[^"]+", "([^"]+)";', source, re.M)
    if len(paths) != 63:
        raise ValueError("unexpected number of controls")
    for path in paths:
        body = (f'<path d="{path}" fill="none" stroke="currentColor" stroke-width="1.65" '
                'stroke-linecap="round" stroke-linejoin="round"/>')
        for side in SIDES:
            raw = check_output([probe], input=pack("<I", side) + body.encode(), timeout=10)
            if len(raw) != side * side:
                raise ValueError("wrong Rune mask size")
            result.extend(raw)
    return compress(result, 9)


def reference(probe):
    result = bytearray()
    for file in sorted((HERE.parents[1] / "desktop/providers").glob("*.svg")):
        doc = file.read_text()
        root, body = doc.split(">", 1)
        view = re.search(r'viewBox="([^"]+)"', root)[1]
        for side in SIZES:
            # rune-text fits the viewBox into a square before calling rune-image.
            svg = (f'<svg xmlns="http://www.w3.org/2000/svg" width="{side}" '
                   f'height="{side}" viewBox="{view}">{body}')
            raw = check_output([probe], input=pack("<I", side) + svg.encode(), timeout=10)
            if len(raw) != 4 * side * side:
                raise ValueError(f"wrong Rune dimensions for {file.name} at {side}")
            for r, g, b, a in iter_unpack("4B", raw):
                result.extend(((b*a+127)//255, (g*a+127)//255, (r*a+127)//255, a))
    return compress(result, 9)


if __name__ == "__main__":
    generate = controls if sys.argv[2:] == ["controls"] else reference
    sys.stdout.buffer.write(generate(sys.argv[1]))
