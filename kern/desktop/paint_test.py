"""Draw all scenes to memory. Never import GTK or open a native window."""
from pathlib import Path

import cairo

from host import connect
from paint import Painter

scenes = sorted(Path("reference").glob("*.boxes.kn"))
for path in scenes:
    name = path.name.removesuffix(".boxes.kn")
    with connect(name) as window:
        _, _, w, h = window.tree[0].rect
        surface = cairo.ImageSurface(cairo.FORMAT_ARGB32, int(w), int(h))
        Painter(name).draw(cairo.Context(surface), window)
        pixels = surface.get_data().cast("I")
        if len(set(pixels[::127])) < 8:
            raise SystemExit(f"empty frame for {name}")
print(f"desktop paint: drew {len(scenes)} offscreen frames")
