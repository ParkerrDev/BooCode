"""Test the bundled color fallback against the original Noto PNGs in a private quote editor."""
from hashlib import sha256
from io import BytesIO
from pathlib import Path
from struct import pack, unpack_from
import shutil
import subprocess
import sys
import tempfile

from fontTools.ttLib import TTFont
from PIL import Image

from emoji_bank import checked, FONT, LICENSE
from pixel_test import render
from quote_comment_window_test import (bind, click, crop, fixture, mouse, offer, select, SIZE,
                                       transfer, window)

# The fifth glyph crosses the current atlas reader's 64 KiB page boundary.
# Heart has an existing monochrome mapping and needs an explicit presentation selector.
SAMPLE = "🫧🚀😀🐢🆖❤"


def expected():
    raw = checked("P3_RUNE_EMOJI", "/usr/share/fonts/noto/NotoColorEmoji.ttf", FONT)
    with TTFont(BytesIO(raw)) as font:
        strike = font["CBDT"].strikeData[0]
        result = []
        for c in SAMPLE:
            png = strike[font.getBestCmap()[ord(c)]].imageData
            with Image.open(BytesIO(png)) as image:
                padded = Image.new("RGBA", (136, 136))
                padded.paste(image.convert("RGBA"), (0, 4))
                icon = padded.resize((14, 14), Image.Resampling.LANCZOS)
                back = Image.new("RGBA", (14, 14), (24, 24, 24, 255))
                result.append(Image.alpha_composite(back, icon).tobytes("raw", "BGRA"))
        return result


def quote(program, root):
    _, args = fixture(program, root)
    with window(program, root, None, args=args, size=SIZE) as w:
        bind(w)
        mouse(w)
        select(w, 439, 470)
        click(w, 466, 177)
        click(w, 1074, 717)
        offer(w)
        transfer(w, (SAMPLE+"\ufe0f").encode())
        frame = w.frame()
        w.close()
    for i, icon in enumerate(expected()):
        assert crop(frame, 344+14*i, 109, 14, 14) == icon, hex(ord(SAMPLE[i]))
    print("PASS quote comment matches six Noto sprites", sha256(crop(frame,344,109,84,14)).hexdigest())


def controls(program, root):
    bank = program.with_suffix(".glyphs").read_bytes()
    marker, a, b = unpack_from("<4sII", bank, len(bank)-12)
    assert marker == b"RGM1"
    end = len(bank)-12-8*(a+b)
    tag, n = unpack_from("<4sI", bank, end-8)
    assert tag == b"RGE1" and n == 1402
    keys = end-8-4*n
    codes = unpack_from(f"<{n}I", bank, keys)
    assert sorted(set(codes)) == list(codes) and 0x1FAE7 in codes
    notice = (program.parent/"LICENSE.NotoEmoji").read_bytes()
    assert sha256(notice.removeprefix(b"Copyright 2022 Google Inc.\n")).hexdigest() == LICENSE
    test = root/"desktop"
    shutil.copy2(program, test)
    for suffix in (".art", ".faces", ".keys", ".lex", ".scene", ".strokes", ".words", ".workspace"):
        test.with_suffix(suffix).symlink_to(program.with_suffix(suffix))
    scene = program.with_suffix(".scene")
    glyphs = test.with_suffix(".glyphs")
    glyphs.write_bytes(bank[:keys-12304*n]+bank[end:])
    assert render(test,scene) == render(program,scene)
    for offset, wrong in ((end-8,b"BAD!"),(end-4,pack("<I",n-1)),(keys,bank[keys+4:keys+8])):
        glyphs.write_bytes(bank[:offset]+wrong+bank[offset+4:])
        result = subprocess.run([test,scene,"--pixels","720","480"], env={},
                                timeout=12, capture_output=True)
        assert result.returncode > 0 and not result.stdout and b"invalid emoji" in result.stderr, result.stderr
    print("PASS legacy RGM1 and rejection of corrupt emoji header, count and ordering")


if __name__ == "__main__":
    app = Path(sys.argv[1]).resolve()
    with tempfile.TemporaryDirectory() as folder:
        quote(app,Path(folder))
    with tempfile.TemporaryDirectory() as folder:
        controls(app,Path(folder))
