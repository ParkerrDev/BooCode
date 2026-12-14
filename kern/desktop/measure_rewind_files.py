"""Measure saved file handling in the native Rewind reader and writer."""
from pathlib import Path
from statistics import median
from tempfile import TemporaryDirectory
from time import perf_counter_ns

from panes_test import check_order
from rewind import review, staged
import rewind_material_test as material
from rewind_test import ARGS, replace, rows, sample


def trial(root, size):
    scene = sample(root, "review")
    material.install(scene.directory)
    data = bytes(range(256))*(size//256) + bytes(size%256)
    first, *rest = material.files(101)
    replace(scene, "attachments", ((*first[:-2], size, data), *rest))
    start = perf_counter_ns()
    proof = review(scene, ARGS)
    middle = perf_counter_ns()
    with staged(scene, ARGS, proof):
        pass
    end = perf_counter_ns()
    check_order(scene, 103, 102)
    assert len(rows(scene, "messages", 103)) == 2
    if data:
        assert (scene.directory/"log.ktl").read_bytes().count(data) == 1
    return middle-start, end-middle, len(proof)


if __name__ == "__main__":
    sizes = (0, 131073, 1048576)
    samples = {size: [] for size in sizes}
    for run in range(6):
        for size in sizes if run % 2 else reversed(sizes):
            with TemporaryDirectory() as root:
                result = trial(Path(root), size)
            if run:
                samples[size].append(result)
    assert len({n for group in samples.values() for _, _, n in group}) == 1
    print("bytes review_ms confirm_ms proof_bytes")
    for size, group in samples.items():
        read, write, length = map(median, zip(*group))
        print(size, f"{read/1e6:.3f}", f"{write/1e6:.3f}", length)
