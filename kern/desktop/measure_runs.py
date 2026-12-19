"""Compare two cache policies while checking every draft, frame and caret."""
from argparse import ArgumentParser
from contextlib import ExitStack
from math import ceil
import os
from pathlib import Path
from statistics import median
import subprocess
from tempfile import TemporaryDirectory
from time import perf_counter_ns
from unittest.mock import patch

from build import pack_faces, source
from host import HERE, connect

SAMPLES = 20
WARMUP = 3


def compile_pair(folder, probes):
    normal = source()
    limit = "let probes = 6;" if probes else "if n > 1056 { return -1; }"
    baseline = "let probes = 1;" if probes else "if n > 256 { return -1; }"
    if normal.count(limit) != 1:
        raise ValueError("Recheck the native run cache before measuring.")
    faces = pack_faces()
    for name, contents in (("base", normal.replace(limit, baseline)), ("new", normal)):
        out = folder / name / "build"
        out.mkdir(parents=True)
        task = out / "desktop.kn"
        task.write_text(contents)
        task.with_suffix(".faces").write_bytes(faces)
        subprocess.run([os.environ["KERN"], "build", task, "--io", "--spawn", "--include", os.environ["KERN_TREE"],
                        "-o", out / "desktop"], check=True, timeout=90)


def scenarios():
    yield "short", "Review these notes. "
    yield "repeated", "x" * 4096
    yield "stack", "".join(f"  #{i:03d} 0x{i*8549:08x} in parser::next at data.rs:{i+1}\n" for i in range(90))
    yield "mixed", "".join(f"Section {i} 🐈\nRead the café reports for day {i}.\n" for i in range(80))


def trial(folder, name, draft):
    with ExitStack() as group:
        clients = []
        for version in ("base", "new"):
            with patch("host.HERE", folder / version):
                client = group.enter_context(connect(HERE / "reference/split-black.kn"))
            client.send(11, 2, value="a")
            client.send(14, value=draft)
            clients.append((client, []))
        a, b = clients
        for i in range(WARMUP + SAMPLES):
            key = chr(97 + i % 26)
            draft += key
            size = len(draft.encode())
            observed = []
            for client, samples in clients:
                start = perf_counter_ns()
                client.send(12, value=key)
                geometry = client.geometry(0, size)
                elapsed = (perf_counter_ns() - start) / 1e6
                if i >= WARMUP:
                    samples.append(elapsed)
                assert client.record()[1] == draft.encode()
                assert geometry is not None and client.focus == size
                observed.append((client.tree, geometry))
            assert observed[0] == observed[1], (name, i)
            clients.reverse()
        for version, (_, samples) in (("base", a), ("new", b)):
            p95 = sorted(samples)[ceil(len(samples)*.95)-1]
            print(f"{name:10} {version:5} {len(samples):3} {median(samples):9.3f} {p95:9.3f}", flush=True)


if __name__ == "__main__":
    parser = ArgumentParser(description=__doc__)
    parser.add_argument("--probes", action="store_true", help="Compare one candidate with six at both span lengths")
    options = parser.parse_args()
    with TemporaryDirectory(dir=os.environ.get("TMPDIR", "/var/tmp")) as tmp:
        compile_pair(Path(tmp), options.probes)
        print("base vs new:", "1 vs 6 candidates" if options.probes else "256 vs 1056 bytes")
        print("workload   cache   n    median       p95 (ms)")
        for label, text in scenarios():
            trial(Path(tmp), label, text)
