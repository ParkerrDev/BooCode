"""Compare the same live desktop events with two local Slop compiler builds."""
from contextlib import ExitStack
from hashlib import sha256
import os
from pathlib import Path
import shutil
from statistics import median
import subprocess
import sys
from tempfile import TemporaryDirectory
from time import perf_counter_ns
from unittest.mock import patch

import host
from preview_test import bind, labels, snapshot, toggle, tool, workspace

HERE = host.HERE


def build(folder, compiler, optimized):
    # Same private source, fonts and Rune includes for both runtime revisions.
    directory = folder / "build"
    directory.mkdir(parents=True)
    shutil.copyfile(HERE / "workspace.kn", folder / "workspace.kn")
    shutil.copyfile(HERE / "build/desktop.faces", directory / "desktop.faces")
    binary = directory / "desktop"
    flags = ["--opt"] if optimized else []
    subprocess.run([compiler, "build", HERE / "build/desktop.kn", "--io", "--spawn", *flags,
                    "--include", os.environ["KERN_TREE"], "-o", binary], check=True, timeout=120)
    print(folder.name, sha256(binary.read_bytes()).hexdigest(), binary.stat().st_size, "bytes")
    return folder


def compare(windows):
    first, second = windows
    assert first.tree == second.tree and first.layout == second.layout
    assert first.scroll == second.scroll and first.active == second.active
    assert (first.focus, first.anchor) == (second.focus, second.anchor)


def collect(samples, index, action, *args):
    start = perf_counter_ns()
    accepted = action(*args)
    elapsed = perf_counter_ns() - start
    assert accepted
    samples[index].append(elapsed)


def timings(kind, size, samples):
    assert len(samples[0]) == len(samples[1]) == 64
    values = [median(series)/1e6 for series in samples]
    unit = "message" if size == 1 else "messages"
    print(f"{size} {unit}, {kind}, 64 pairs, median {values[0]:.3f} and {values[1]:.3f} ms")


def run(scene, builds, size):
    windows, handles = [], []
    with ExitStack() as stack:
        for directory in builds:
            with patch.object(host, "HERE", directory):
                w = stack.enter_context(host.connect(scene, preview=snapshot(size)))
            windows.append(w)
            p = bind(w)
            handles.append(p)
            assert p.activity(w, 0, tool(1))
            toggle(w, "live-tools-61")
        compare(windows)
        offset = len(tool(1))
        status, updates = ([], []), ([], [])
        for i in range(64):
            start = 2 + i*63
            block = b"".join(tool(j) for j in range(start, start+63))
            block += b"".join(tool(j, 2, 275) for j in reversed(range(start, start+63)))
            order = (i % 2, 1 - i % 2)
            for k in order:
                collect(status, k, handles[k].status, windows[k], i+1, i % 7 == 0)
            compare(windows)
            for k in reversed(order):
                collect(updates, k, handles[k].activity, windows[k], offset, block)
            offset += len(block)
            compare(windows)
        assert labels(windows[0], "live-tools-61") == ["⌄", "4033 tool calls"]
        assert windows[0].editors() == windows[1].editors()
        timings("status", size, status)
        timings("126 tool events", size, updates)


if __name__ == "__main__":
    mode = sys.argv[3:] or ["--default"]
    if not __debug__ or len(sys.argv) < 3 or mode not in (["--default"], ["--opt"], ["--opt-second"]):
        raise SystemExit("usage: measure_activity.py FIRST SECOND [--opt|--opt-second]")
    with TemporaryDirectory(dir=os.environ.get("TMPDIR", "/var/tmp")) as tmp:
        root = Path(tmp)
        first, second = (Path(arg).resolve(strict=True) for arg in sys.argv[1:3])
        builds = [build(root / "before", first, mode == ["--opt"]),
                  build(root / "after", second, mode != ["--default"])]
        for count in (1, 2048):
            run(workspace(root, str(count)), builds, count)
