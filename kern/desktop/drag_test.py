"""Replay the Rust grid trace through the same live transport as GTK."""
from pathlib import Path
import struct
import subprocess

from compare import parse_kern, rune_boxes, milli
from host import connect


def positions(window):
    keyed = {n.key: n.rect for n in window.tree if n.role == 4}
    def at(key, axis):
        return milli(round(64 * keyed[key][axis])) if key in keyed else -1
    return (window.active, at("columns-top", 0), at("columns-bottom", 0),
            at("rows", 1), at("size-navigation", 0))


def check_frame(window, name):
    actual = parse_kern(window.layout)
    expected = rune_boxes(f"reference/{name}.boxes.kn")
    if actual != expected or list(actual[0]) != list(expected[0]):
        raise SystemExit(f"live drag differs from {name}")


trace = Path("reference/grid-light.drags.kn").read_text().splitlines()
if trace[:2] != ["table drags {", "  key clicks x y active top bottom rows rail"] or trace[-1] != "}" or len(trace) != 29:
    raise ValueError("invalid drag trace")
with connect("grid-light") as window:
    for step, row in enumerate(trace[2:-1], 1):
        key, clicks, x, y, *expected = map(int, row.split())
        if key == 21 and not window.divider(x, y):
            raise SystemExit(f"host missed divider at {row}")
        window.send(key, clicks, x, y)
        if positions(window) != tuple(expected):
            raise SystemExit(f"drag {step} expected {row}, got {positions(window)}")
        if step == 6:
            check_frame(window, "unequal-light")
        if step == 17:
            check_frame(window, "clamped-light")

with connect("grid-light") as window:
    for x, y in [(877, 62), (888, 62), (878, 60), (433, 531), (266, 490)]:
        if window.divider(x, y):
            raise SystemExit("host inflated a separator target")
        window.send(21, 1, x, y)
        window.send(23, 0, 10, 10)
        check_frame(window, "grid-light")
    window.send(21, 1, 879, 66)
    window.send(22, 0, 924, 740)
    window.send(16, 0, 620, 700)
    window.send(23, 0, 620, 700)
    window.send(13, 0, 32, 72)
    window.send(16, 0, 1500, 1000)
    if positions(window) != (1, 923000, 923000, 521000, 261000):
        raise SystemExit(f"lost share switching tabs: {positions(window)}")

down = (21, 1, 878, 62)
for events in ([(21, 0, 878, 62)], [down, down], [down, (22, 1, 10, 0)],
               [(23, 0, 65537, 0)], [(24, 0, 0, 1)]):
    data = b"".join(struct.pack("<5I", *event, 0) for event in events)
    result = subprocess.run(["build/desktop", "reference/grid-light.kn", "--live"],
                            input=data, capture_output=True, timeout=5)
    if result.returncode != 2 or b"divider" not in result.stderr:
        raise SystemExit(f"accepted invalid divider request {events}")
print("desktop dividers: 26 Rust events, two complete frames, misses, tab switch and five refusals passed")
