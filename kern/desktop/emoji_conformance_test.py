"""Exhaustive color atlas replay. Pass an earlier desktop as the second argument for comparison."""

from hashlib import sha256
from io import BytesIO
from pathlib import Path
from struct import unpack_from
import sys
import tempfile

from fontTools.ttLib import TTFont
from PIL import Image

from emoji_bank import checked, FONT
from pixel_test import render
from quote_comment_window_test import (bind, click, crop, fixture, mouse, offer, select, SIZE,
                                       transfer, window)

SIDES = (9, 10, 11, 12, 13, 14, 15, 16, 18, 20, 22, 24)


def unpack(program):
    bank = program.with_suffix(".glyphs").read_bytes()
    magic, a, b = unpack_from("<4sII", bank, len(bank)-12)
    assert magic == b"RGM1"
    end = len(bank)-12-8*(a+b)
    tag, count = unpack_from("<4sI", bank, end-8)
    assert tag == b"RGE1" and count == 1402
    keys = end-8-4*count
    codes = unpack_from(f"<{count}I", bank, keys)
    assert list(codes) == sorted(set(codes)) and 0x1FAE7 in codes
    total = 4*sum(side*side for side in SIDES)
    first = keys-total*count
    size, = unpack_from("<I", bank, 4)
    mapped = set(unpack_from(f"<{size}I", bank, 8))
    assert len(mapped.intersection(codes)) == 29
    return codes, mapped, bank[first:keys], bank[:first]+bank[end:]


def verify_pixels(codes, pixels):
    raw = checked("P3_RUNE_EMOJI", "/usr/share/fonts/noto/NotoColorEmoji.ttf", FONT)
    cells = {}
    offset = 0
    with TTFont(BytesIO(raw)) as font:
        strike = font["CBDT"].strikeData[0]
        cmap = font.getBestCmap()
        for c in codes:
            png = strike[cmap[c]].imageData
            with Image.open(BytesIO(png)) as image:
                padded = Image.new("RGBA", (136, 136))
                padded.paste(image.convert("RGBA"), (0, 4))
                for side in SIDES:
                    icon = padded.resize((side, side), Image.Resampling.LANCZOS)
                    stop = offset+side*side*4
                    assert pixels[offset:stop] == icon.tobytes("raw", "BGRA"), (hex(c), side)
                    offset = stop
                    if side == 14:
                        back = Image.new("RGBA", (14, 14), (24, 24, 24, 255))
                        cells[c] = Image.alpha_composite(back, icon).tobytes("raw", "BGRA")
    assert offset == len(pixels) and len(set(cells.values())) == len(codes)
    print("PASS source PNGs", len(codes)*len(SIDES), "sprites", sha256(pixels).hexdigest())
    return cells


def replay(program, codes, mapped, cells):
    for start in range(0, len(codes), 40):
        chunk = codes[start:start+40]
        text = "".join(chr(c)+("\ufe0f" if c in mapped else "") for c in chunk)
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            _, args = fixture(program, root)
            with window(program, root, None, args=args, size=SIZE) as w:
                bind(w)
                mouse(w)
                select(w, 439, 470)
                click(w, 466, 177)
                click(w, 1074, 717)
                offer(w)
                transfer(w, text.encode())
                frame = w.frame()
                w.close()
            for i, c in enumerate(chunk):
                assert crop(frame, 344+14*i, 109, 14, 14) == cells[c], hex(c)
    print("PASS all", len(codes), "quote cells including 29 explicit emoji selectors")


def compare(program, earlier, legacy):
    assert legacy == earlier.with_suffix(".glyphs").read_bytes(), "prior glyph bytes"
    scenes = sorted(Path(__file__).with_name("reference").glob("*.boxes.kn"))
    assert len(scenes) >= 17
    for source in scenes:
        scene = source.with_name(source.name.removesuffix(".boxes.kn")+".kn")
        assert render(program, scene) == render(earlier, scene), scene.name
    print("PASS all", len(scenes), "reference frames and prior atlas", sha256(legacy).hexdigest())


if __name__ == "__main__":
    if not __debug__ or len(sys.argv) not in (2, 3):
        raise SystemExit("Use Python assertions and pass DESKTOP [EARLIER_DESKTOP].")
    app = Path(sys.argv[1]).resolve()
    keys, mono, data, old = unpack(app)
    if len(sys.argv) == 3:
        compare(app, Path(sys.argv[2]).resolve(), old)
    replay(app, keys, mono, verify_pixels(keys, data))
