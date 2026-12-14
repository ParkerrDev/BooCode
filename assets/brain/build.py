"""Draw the P3 Code brain and its name from the website's particle render.

Usage: python3 assets/brain/build.py

Writes into assets/brain:
  brain.png      the brain alone, 1024 wide
  brain-p3.png   the brain with P3 across it
  lockup.png     the brain with P3, then Code in white
  icon.png       the lettered brain on a 512 square, the alternate app icon
  mark.rgba, code.rgba, plain.rgba   raw RGBA for the desktop
and into website/images: mark.png (the lockup, with room above so its letters
sit at the middle of the picture) and icon.png (the tab icon).
The raw sizes and the height of the letters' middle are printed and must
match assets/brand.rs.

The letters are Geist Mono, the website's code face. P3 and Code are one line
of type: the same size and baseline, with the brain behind P3.
"""
import pathlib

import numpy as np
from PIL import Image, ImageDraw, ImageFilter, ImageFont

ROOT = pathlib.Path(__file__).resolve().parents[2]
OUT = ROOT / "assets/brain"
SITE = ROOT / "website/images"
FONT = ROOT / "website/fonts/geist-mono.woff2"
# Black on pink reads lighter than white on black, so Code is set one step lighter.
P3_WEIGHT, CODE_WEIGHT = 700, 600
# Type size as a share of the brain's height.
SIZE = 0.5
# The space between the brain and Code, in ems.
SPACE = 0.2
STOPS = np.array([[0.58, 0.06, 0.31], [0.95, 0.16, 0.50], [1.0, 0.58, 0.77]], np.float32)


def brain():
    """The particle render as one shaded shape, cropped to its outline."""
    im = Image.open(ROOT / "website/images/brain.webp").convert("RGB")
    # Silhouette: the lit surface, closed over the gaps between dots and folds.
    solid = im.convert("L").filter(ImageFilter.GaussianBlur(9)).point(lambda v: 255 if v > 26 else 0)
    solid = solid.filter(ImageFilter.MaxFilter(21)).filter(ImageFilter.MinFilter(31))
    solid = solid.filter(ImageFilter.MaxFilter(9))
    # What the outside cannot reach belongs to the brain, so a deep fold never opens a hole.
    outside = solid.copy()
    ImageDraw.floodfill(outside, (0, 0), 128)
    solid = outside.point(lambda v: 0 if v == 128 else 255)
    # Surface: merge the dots into continuous shading and keep the folds.
    t = np.asarray(im.filter(ImageFilter.GaussianBlur(7))).astype(np.float32).max(axis=2) / 255.0
    lo, hi = np.percentile(t[np.asarray(solid) > 0], [4, 99.2])
    x = (np.clip((t - lo) / (hi - lo), 0, 1) ** 0.8)[..., None]
    rgb = np.where(x < 0.62, STOPS[0] + (STOPS[1] - STOPS[0]) * (x / 0.62),
                   STOPS[1] + (STOPS[2] - STOPS[1]) * ((x - 0.62) / 0.38))
    img = Image.fromarray((np.clip(rgb, 0, 1) * 255).astype(np.uint8), "RGB").convert("RGBA")
    img.putalpha(solid.filter(ImageFilter.GaussianBlur(2.2)))
    return img.crop(solid.getbbox())


def face(size, weight):
    font = ImageFont.truetype(str(FONT), round(size))
    font.set_variation_by_axes([weight])
    return font


def ink(text, font):
    """The text's coverage on a canvas whose baseline is at two thirds of its height."""
    side = font.size * 3
    card = Image.new("L", (side * max(1, len(text)), side), 0)
    ImageDraw.Draw(card).text((font.size, side * 2 // 3), text, font=font, fill=255, anchor="ls")
    return card


def kerned(font):
    """P and 3 set so the narrowest gap between their strokes is half a stem.

    The monospaced advance leaves the pair loose under the bowl of the P.
    """
    p, three = (np.asarray(ink(ch, font)) > 127 for ch in "P3")
    rows = p.any(axis=1) & three.any(axis=1)
    right = p.shape[1] - 1 - p[:, ::-1].argmax(axis=1)
    left = three.argmax(axis=1)
    foot = p[np.flatnonzero(p.any(axis=1))[-1]].astype(np.int8)
    edges = np.flatnonzero(np.diff(np.concatenate(([0], foot, [0]))))
    stem = edges[1] - edges[0]
    shift = int((right - left)[rows].max() + 1 + round(stem * 0.5))
    pair = ink("P", font)
    pair = pair.crop((0, 0, pair.width + shift, pair.height))
    pair.paste(255, (shift, 0), ink("3", font))
    return pair


def bulk(shape):
    """The outline without its stem and thin rim, which the eye does not count as room."""
    small = shape.getchannel("A").resize((256, round(shape.height * 256 / shape.width)), Image.LANCZOS)
    opened = small.point(lambda v: 255 if v > 127 else 0).filter(ImageFilter.MinFilter(25)).filter(ImageFilter.MaxFilter(25))
    return np.asarray(opened.resize(shape.size, Image.NEAREST)) > 0


def middles(mask):
    """For each row that has any of the shape, the middle of its extent."""
    rows = mask.any(axis=1)
    first = mask.argmax(axis=1)
    last = mask.shape[1] - 1 - mask[:, ::-1].argmax(axis=1)
    return np.where(rows, (first + last) / 2, np.nan)


def centre(mask, width, height):
    """Where a box of this size has equal room on every side.

    The room is measured only along the rows and columns the box covers, so a
    lobe above or below it does not pull it sideways. Three passes settle it.
    """
    ys, xs = np.nonzero(mask)
    cx, cy = xs.mean(), ys.mean()
    for _ in range(3):
        top, left = int(cy - height / 2), int(cx - width / 2)
        cx = np.nanmean(middles(mask)[top:top + height])
        cy = np.nanmean(middles(mask.T)[left:left + width])
    return cx, cy


def lettered(shape):
    """The brain with P3 across it, and the baseline the letters sit on."""
    font = face(shape.height * SIZE, P3_WEIGHT)
    pair = kerned(font)
    ys, xs = np.nonzero(np.asarray(pair) > 127)
    box = (xs.min() + xs.max()) / 2
    cx, cy = centre(bulk(shape), xs.max() - xs.min(), ys.max() - ys.min())
    # Across, halfway between the letters' outline and their weight: the open
    # foot of the P would otherwise read as extra room on the right.
    x = round(cx - (box + xs.mean()) / 2)
    y = round(cy - (ys.min() + ys.max()) / 2)
    card = shape.copy()
    black = Image.new("RGBA", pair.size, (0, 0, 0, 255))
    card.paste(black, (x, y), pair)
    print("letters' middle, as a share of the height", round(cy / shape.height, 3))
    return card, y + pair.height * 2 // 3, cy


def code(shape, baseline):
    """Code in white on a clear card as tall as the brain, on the same baseline."""
    font = face(shape.height * SIZE, CODE_WEIGHT)
    word = ink("Code", font)
    left, _, right, _ = word.getbbox()
    lead = round(font.size * SPACE)
    card = Image.new("RGBA", (lead + right - left, shape.height), (255, 255, 255, 0))
    white = Image.new("RGBA", word.size, (255, 255, 255, 255))
    card.paste(white, (lead - left, baseline - word.height * 2 // 3), word)
    return card


def beside(mark, word):
    card = Image.new("RGBA", (mark.width + word.width, mark.height), (0, 0, 0, 0))
    card.alpha_composite(mark, (0, 0))
    card.alpha_composite(word, (mark.width, 0))
    return card


def scaled(picture, width):
    return picture.resize((width, round(picture.height * width / picture.width)), Image.LANCZOS)


def square(mark, side):
    mark = scaled(mark, round(side * 0.94))
    card = Image.new("RGBA", (side, side), (0, 0, 0, 0))
    card.alpha_composite(mark, ((side - mark.width) // 2, (side - mark.height) // 2))
    return card


def main():
    shape = scaled(brain(), 1024)
    mark, baseline, middle = lettered(shape)
    word = code(shape, baseline)
    lockup = beside(mark, word)
    # On a web page the picture's box is what gets centered, so the site's copy
    # carries the room above that puts its letters at the middle of the box.
    lead = round(shape.height - 2 * middle)
    padded = Image.new("RGBA", (lockup.width, lockup.height + lead), (0, 0, 0, 0))
    padded.alpha_composite(lockup, (0, lead))
    shape.save(OUT / "brain.png")
    mark.save(OUT / "brain-p3.png")
    lockup.save(OUT / "lockup.png")
    square(mark, 512).save(OUT / "icon.png")
    scaled(padded, round(padded.width * 112 / padded.height)).save(SITE / "mark.png")
    square(mark, 192).save(SITE / "icon.png")
    rows = 146
    for name, picture in (("mark", mark), ("code", word), ("plain", shape)):
        small = picture.resize((round(picture.width * rows / picture.height), rows), Image.LANCZOS)
        (OUT / f"{name}.rgba").write_bytes(small.tobytes())
        print(name, small.size)


if __name__ == "__main__":
    main()
