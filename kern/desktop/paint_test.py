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
with connect("split-black") as window:
    painter = Painter("split-black")
    surface = cairo.ImageSurface(cairo.FORMAT_ARGB32, 2240, 550)
    window.send(14, 0, 0, 0, "\nlast line" * 12)
    painter.draw(cairo.Context(surface), window)
    if painter.offsets["pane-2/prompt"] <= 0 or painter.offsets["pane-1/prompt"] != 0:
        raise SystemExit("caret reveal moved the wrong editor")
    window.send(11, 2, 0, 0, "a")
    window.send(0)
    painter.draw(cairo.Context(surface), window)
    if window.focus != 0 or painter.offsets["pane-2/prompt"] != 0:
        raise SystemExit("caret did not return to the first line")
print(f"desktop paint: drew {len(scenes)} offscreen frames and revealed a multiline caret")
