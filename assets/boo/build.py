"""Write Boo's head turn field from his four photographs.

Usage: uv run --with numpy --with opencv-contrib-python-headless \\
         python3 assets/boo/build.py

Reads website/images/boo.webp (a 2 by 2 sheet: front, three quarter, half and
full profile, 627 pixels each) and writes website/images/boo-turn.png. For
each neighbouring pair of poses the PNG holds the correspondence field both
ways (top row: this pose to the next, bottom row: the next pose back), red
and green for x and y, 127.5 meaning no motion and 0 or 255 meaning the
pair's range, which is printed and must match TURN_RANGE in website/boo.js.
Each tile is TILE by TILE samples, the first and last on the photograph's
edges, which is where the website places its mesh vertices.

Each field starts from a thin plate spline through landmarks placed by hand
(the eyes, nostrils, beak, forehead band and cheeks), refines it with dense
optical flow, drops matches that do not agree in both directions, smooths
what is left and finally bends it so every landmark lands exactly. The
website warps each photograph as a mesh along its field and lets the part
that moves left fastest, the part nearest the camera, cover the rest.
"""
import pathlib

import cv2
import numpy as np

ROOT = pathlib.Path(__file__).resolve().parents[2]
PHOTO = ROOT / "website/images/boo.webp"
FIELD = ROOT / "website/images/boo-turn.png"
CELL = 627
TILE = 128

# Landmarks in each pose's own 627 pixel frame: (this pose, next pose).
# A point the next pose hides (the far eye behind the forehead) is only used
# from this pose forward, never back from the pose that cannot see it.
SHARED = [
    [  # front to three quarter: the beak's ridge becomes its front profile
        ((414, 180), (338, 177)),  # near eye
        ((345, 203), (227, 196)),  # near nostril
        ((320, 182), (190, 184)),  # top of the cere
        ((365, 217), (260, 215)),  # cere line, near end
        ((320, 250), (178, 250)),  # beak ridge
        ((322, 300), (188, 300)),  # beak ridge, lower
        ((322, 357), (212, 347)),  # beak tip
        ((360, 250), (258, 250)),  # beak, near edge
        ((355, 300), (232, 300)),  # beak, near edge, lower
        ((405, 150), (305, 138)),  # forehead band, near end
        ((318, 150), (188, 148)),  # forehead band, middle
        ((405, 262), (350, 270)),  # near cheek
    ],
    [  # three quarter to half
        ((338, 177), (293, 177)),
        ((227, 196), (177, 198)),
        ((212, 347), (165, 342)),
    ],
    [  # half to profile
        ((293, 177), (205, 172)),
        ((177, 198), (113, 190)),
        ((165, 342), (107, 332)),
    ],
]
HIDDEN = [
    [
        ((224, 182), (190, 172)),  # far eye slides behind the forehead
        ((296, 203), (195, 200)),  # far nostril behind the cere
        ((277, 250), (182, 252)),  # beak, far edge
        ((290, 300), (190, 302)),  # beak, far edge, lower
        ((230, 262), (190, 266)),  # far cheek behind the beak
    ],
    [],
    [],
]
# Dense flow refines the landmark field where the photographs share enough
# texture. The front view sees the beak end on, so that pair keeps the
# landmark field alone.
REFINE = [False, True, True]
# The head's outline against the black background maps to the outline, row
# by row: the left side down to the forehead, the right side to the nape.
LEFT_ROWS = (60, 80, 100, 120, 140)
RIGHT_ROWS = (60, 80, 100, 120, 140, 170, 200, 230)
# Points that stay put: the shoulders, chest and corners of the frame.
STILL = [(0, 0), (626, 0), (0, 626), (626, 626), (60, 600), (566, 600),
         (313, 610), (150, 520), (476, 520)]


def poses():
    sheet = cv2.imread(str(PHOTO))
    if sheet is None or sheet.shape[:2] != (2 * CELL, 2 * CELL):
        raise SystemExit(f"{PHOTO} must be a {2 * CELL} pixel square sheet")
    return [sheet[(k // 2) * CELL:(k // 2 + 1) * CELL, (k % 2) * CELL:(k % 2 + 1) * CELL]
            for k in range(4)]


def gray(image):
    return cv2.cvtColor(image, cv2.COLOR_BGR2GRAY)


def bird(image):
    """The parrot against the black studio background, as weights 0 to 1."""
    seen = (gray(image) > 18).astype(np.uint8)
    seen = cv2.morphologyEx(seen, cv2.MORPH_CLOSE, np.ones((9, 9), np.uint8))
    return cv2.GaussianBlur(seen.astype(np.float32), (0, 0), 3)


def points():
    gx, gy = np.meshgrid(np.arange(CELL, dtype=np.float32), np.arange(CELL, dtype=np.float32))
    return np.dstack([gx, gy])


def sample(image, at):
    return cv2.remap(image, at[..., 0], at[..., 1], cv2.INTER_LINEAR, borderMode=cv2.BORDER_REPLICATE)


def spline(sources, moves, kernel):
    """Interpolate displacements at the sources over the frame, with an affine part."""
    src = np.asarray(sources, np.float64)
    count = len(src)
    gram = kernel(np.linalg.norm(src[:, None] - src[None], axis=2))
    poly = np.hstack([np.ones((count, 1)), src])
    system = np.zeros((count + 3, count + 3))
    system[:count, :count] = gram + 1e-6 * np.eye(count)
    system[:count, count:] = poly
    system[count:, :count] = poly.T
    rhs = np.zeros((count + 3, 2))
    rhs[:count] = moves
    weights = np.linalg.solve(system, rhs)
    grid = points().reshape(-1, 2).astype(np.float64)
    field = np.zeros_like(grid)
    for start in range(0, len(grid), 65536):
        part = grid[start:start + 65536]
        near = kernel(np.linalg.norm(part[:, None] - src[None], axis=2))
        field[start:start + 65536] = near @ weights[:count] + np.hstack(
            [np.ones((len(part), 1)), part]) @ weights[count:]
    return field.reshape(CELL, CELL, 2).astype(np.float32)


def plate(r):
    return np.where(r > 0, r * r * np.log(np.maximum(r, 1e-9)), 0.0)


def outline(image):
    seen = gray(image) > 22
    top = int(np.nonzero(seen[:, 250:420].any(axis=1))[0].min())
    points = [(float(np.nonzero(seen[top, 250:420])[0].mean() + 250), float(top))]
    points += [(float(np.nonzero(seen[y])[0].min()), float(y)) for y in LEFT_ROWS]
    points += [(float(np.nonzero(seen[y])[0].max()), float(y)) for y in RIGHT_ROWS]
    return points


def landmarks(images, pair, forward):
    edge = list(zip(outline(images[pair]), outline(images[pair + 1])))
    pairs = SHARED[pair] + edge + (HIDDEN[pair] if forward else [])
    pairs = [(a, b) if forward else (b, a) for a, b in pairs]
    return pairs + [(p, p) for p in STILL]


def flow(a, b, start):
    """Dense flow from a to b, refined around a starting field."""
    moved = cv2.remap(b, *np.moveaxis(points() + start, 2, 0), cv2.INTER_LINEAR)
    dis = cv2.DISOpticalFlow_create(cv2.DISOPTICAL_FLOW_PRESET_MEDIUM)
    dis.setFinestScale(0)
    dis.setPatchSize(12)
    dis.setVariationalRefinementIterations(10)
    rest = dis.calc(gray(a), gray(moved), None)
    rest = np.clip(rest, -40, 40)
    return rest + sample(start, points() + rest)


def agree(forward, backward, weight):
    """Keep matches that come back to where they started, then fill the rest smoothly."""
    back = sample(backward, points() + forward)
    trust = (np.linalg.norm(forward + back, axis=2) < 4).astype(np.float32) * weight
    trust = cv2.GaussianBlur(trust, (0, 0), 1)
    total = cv2.GaussianBlur(trust, (0, 0), 9)
    filled = np.dstack([cv2.GaussianBlur(forward[..., i] * trust, (0, 0), 9) for i in range(2)])
    filled /= np.maximum(total, 1e-4)[..., None]
    reach = np.clip(total / 0.05, 0, 1)[..., None]
    mix = trust[..., None] * forward + (1 - trust[..., None]) * filled * reach
    return cv2.GaussianBlur(mix, (0, 0), 2.5)


def pin(field, pairs):
    """Bend the field so each landmark lands exactly, changing little elsewhere."""
    misses = [np.subtract(b, a) - sample(field, np.float32([[a]]))[0, 0] for a, b in pairs]
    sources = [a for a, _ in pairs]
    return field + spline(sources, np.asarray(misses), lambda r: np.exp(-(r / 28.0) ** 2))


def fields(images, pair):
    a, b = images[pair], images[pair + 1]
    there, back = landmarks(images, pair, True), landmarks(images, pair, False)
    start_ab = spline([p for p, _ in there], np.subtract([q for _, q in there], [p for p, _ in there]), plate)
    start_ba = spline([p for p, _ in back], np.subtract([q for _, q in back], [p for p, _ in back]), plate)
    if not REFINE[pair]:
        return pin(start_ab, there), pin(start_ba, back)
    ab, ba = flow(a, b, start_ab), flow(b, a, start_ba)
    ab, ba = agree(ab, ba, bird(a)), agree(ba, ab, bird(b))
    return pin(ab, there), pin(ba, back)


def encode(field, reach):
    """Sample the field where the website puts its mesh vertices: TILE by TILE
    points spanning the whole photograph edge to edge."""
    soft = cv2.GaussianBlur(field, (0, 0), 0.5 * CELL / TILE)
    at = np.linspace(-0.5, CELL - 0.5, TILE, dtype=np.float32)
    gx, gy = np.meshgrid(at, at)
    small = cv2.remap(soft, gx, gy, cv2.INTER_LINEAR, borderMode=cv2.BORDER_REPLICATE)
    return np.clip(np.round(small / reach * 127.5 + 127.5), 0, 255).astype(np.uint8)


def main():
    images = poses()
    sheet = np.zeros((2 * TILE, 3 * TILE, 3), np.uint8)
    ranges = []
    for pair in range(3):
        ab, ba = fields(images, pair)
        reach = float(np.ceil(max(np.abs(ab).max(), np.abs(ba).max())))
        ranges.append(reach)
        for row, field in enumerate((ab, ba)):
            sheet[row * TILE:(row + 1) * TILE, pair * TILE:(pair + 1) * TILE, :2] = encode(field, reach)
    cv2.imwrite(str(FIELD), cv2.cvtColor(sheet, cv2.COLOR_RGB2BGR), [cv2.IMWRITE_PNG_COMPRESSION, 9])
    print("TURN_RANGE = [" + ", ".join(f"{r:.0f} / {CELL}" for r in ranges) + "]")
    print(f"{FIELD.relative_to(ROOT)}: {FIELD.stat().st_size} bytes")


if __name__ == "__main__":
    main()
