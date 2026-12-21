"""Add the reviewed Noto Color Emoji single-scalar bitmap fallbacks to an RGM1 bank."""
from hashlib import sha256
from io import BytesIO
import os
from pathlib import Path
from struct import pack, unpack_from

from fontTools.ttLib import TTFont
from PIL import Image

SIZES = (*range(9, 17), 18, 20, 22, 24)
FONT = "15671215ab769fdc7162a045d56fd7d7e477c51b04e6b3c761d914d8fdd6cc44"
LICENSE = "500bb1ccf43df7bbb522112f9133a52b16e1c35e809632f5d8609b179152de5b"


def checked(key, default, digest):
    path = Path(os.environ.get(key, default))
    data = path.read_bytes()
    if sha256(data).hexdigest() != digest:
        raise ValueError(f"unexpected emoji input {path}")
    return data


def single(c):
    # Keep components of keycaps, flags, tags and skin tones out of the scalar bank.
    return (0x203C <= c <= 0x1FAFF and c != 0x20E3
            and not 0x1F1E6 <= c <= 0x1F1FF and not 0x1F3FB <= c <= 0x1F3FF)


def extend(bank, out):
    marker, a, b = unpack_from("<4sII", bank, len(bank) - 12)
    offset = len(bank) - 12 - 8 * (a+b)
    if marker != b"RGM1" or offset < 8:
        raise ValueError("expected mixed font directory")
    raw = checked("P3_RUNE_EMOJI", "/usr/share/fonts/noto/NotoColorEmoji.ttf", FONT)
    notice = checked("P3_RUNE_EMOJI_LICENSE", "/usr/share/licenses/noto-fonts-emoji/LICENSE", LICENSE)
    pixels = bytearray()
    with TTFont(BytesIO(raw)) as font:
        cmap = font.getBestCmap()
        strike = font["CBDT"].strikeData[0]
        codes = sorted(c for c in cmap if single(c))
        if not 1 <= len(codes) <= 1600:
            raise ValueError("invalid emoji repertoire")
        for c in codes:
            with Image.open(BytesIO(strike[cmap[c]].imageData)) as image:
                if image.size != (136, 128):
                    raise ValueError(f"unexpected strike for {c:#x}")
                square = Image.new("RGBA", (136, 136))
                square.paste(image.convert("RGBA"), (0, 4))
                for side in SIZES:
                    small = square.resize((side, side), Image.Resampling.LANCZOS)
                    pixels.extend(small.tobytes("raw", "BGRA"))
    directory = pack(f"<{len(codes)}I4sI", *codes, b"RGE1", len(codes))
    if len(bank)+len(pixels)+len(directory) >= 48*1024*1024:
        raise ValueError("color font bank exceeds 48 MiB")
    (out/"LICENSE.NotoEmoji").write_bytes(b"Copyright 2022 Google Inc.\n" + notice)
    return bank[:offset] + pixels + directory + bank[offset:]
