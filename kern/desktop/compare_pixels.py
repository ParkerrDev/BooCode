"""Measure the native preview against the existing offline painter, including ink pixels."""

import argparse
from pathlib import Path

import cairo
import numpy as np

from host import HERE, connect
from paint import Painter
from pixel_test import render


def compare(program, scene):
    native = render(program, HERE/"reference"/(scene+".kn"))
    with connect(scene) as window:
        window.send(16, 0, 1120, 740)
        surface = cairo.ImageSurface(cairo.FORMAT_ARGB32, 1120, 740)
        Painter(scene).draw(cairo.Context(surface), window)
        surface.flush()
        old = np.frombuffer(surface.get_data(), np.uint8).reshape(-1, 4)
        new = np.frombuffer(native, np.uint8).reshape(-1, 4)
        same = (old == new).all(axis=1)
        # Separate the palette's flat surface colors so a large background
        # cannot hide missing letters or antialiasing differences.
        flat = np.isin(old.view("<u4").ravel(), [0xff000000 + int(c) for c in window.palette[:3]])
        error = np.abs(old.astype(np.int16) - new).sum()
        return np.array([len(old), same.sum(), (~flat).sum(), (same & ~flat).sum(), error], np.int64)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("program", type=Path, default=HERE/"build/desktop", nargs="?")
    exe = parser.parse_args().program.absolute()
    total = np.zeros(5, np.int64)
    print("scene pixels exact nonflat exact_nonflat absolute_bgra_error")
    for sample in sorted((HERE/"reference").glob("*.boxes.kn")):
        scene = sample.name.removesuffix(".boxes.kn")
        counts = compare(exe, scene)
        print(scene, *counts)
        total += counts
    assert total[0] == 17*1120*740
    print("all", *total)


if __name__ == "__main__":
    main()
