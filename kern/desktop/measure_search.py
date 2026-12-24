"""Match ordered thread IDs on the same snapshot before measuring process latency."""
from hashlib import sha256
import json
import os
from pathlib import Path
import platform
import shutil
import subprocess
from tempfile import TemporaryDirectory

from host import HERE
from measure_workspace import SAMPLES, WARMUP, report, timed
from panes_test import fixture
from search_reference import ROOT, cases
from search_test import results


def isolated(root):
    # The Rust reference edits its store after writing the answers. Restore
    # the checkpoint from just before those edits in a separate home.
    home, data, reference, project = (root / name for name in ("home", "data", "reference", "project"))
    home.mkdir()
    project.mkdir()
    target = ROOT / os.environ.get("CARGO_TARGET_DIR", "target")
    env = {"PATH": os.defpath, "HOME": str(home), "LC_ALL": "C.UTF-8"}
    subprocess.run([target / "debug/examples/store_reference", data, reference],
                   cwd=project, env=env, check=True, timeout=90)
    assert list(cases(reference)) == list(cases())
    store = root / "rust"
    store.mkdir(mode=0o700)
    shutil.copyfile(data / "initial.db", store / "state.db")
    env["TASTO_HOME"] = str(store)
    return target / "release/omarchycode", fixture(root, "native").directory, env


def compare(root):
    rust, directory, env = isolated(root)
    groups = ("empty", "needle", "emoji", "none", "512")
    methods = ("Rust CLI", "Kern CLI", "Kern desktop")
    samples = {(key, method): [] for key in groups for method in methods}

    def run(command, data):
        return subprocess.run(command, input=data, capture_output=True, cwd=root, env=env, timeout=10)

    for name, query, expected in cases():
        key = name.removeprefix("find-")
        calls = [
            (methods[0], [rust, "find", query.decode()], b""),
            (methods[1], [HERE / "build/store", directory, "find", query.decode()], b""),
            (methods[2], [HERE / "build/search", directory, "results", "lookup", "2", "11"], query),
        ]
        # Rotate the first process and reverse order on alternate passes.
        for n in range(WARMUP + SAMPLES if key in groups else 1):
            order = calls[n % 3:] + calls[:n % 3]
            for method, command, data in order[::-1] if n % 2 else order:
                task = timed(samples.get((key, method), []), n, run, command, data)
                if expected is None:
                    assert task.returncode and not task.stdout and b"512" in task.stderr, (name, method, task)
                    continue
                assert task.returncode == 0, (method, task.stderr)
                ids = list(map(int, expected.splitlines()[1:]))
                if method == methods[0]:
                    assert json.loads(task.stdout) == ids, name
                elif method == methods[1]:
                    assert task.stdout == expected, name
                else:
                    assert [row[0] for row in results(task.stdout)] == ids, name
    print("table executables {")
    print("method sha256 architecture kernel python")
    for method, path in zip(methods, (rust, HERE/"build/store", HERE/"build/search")):
        print(f'"{method}" "{sha256(path.read_bytes()).hexdigest()}" "{platform.machine()}" '
              f'"{platform.release()}" "{platform.python_version()}"')
    print("}")
    print("table search_samples {")
    print("query trial rust_ns kern_ns desktop_ns")
    for key in groups:
        for i in range(SAMPLES):
            print(f'"{key}"', i+1, *(round(samples[key, m][i]*1e6) for m in methods))
    print("}")
    print("process through output     n   median      p95 (ms)")
    for (key, method), rows in samples.items():
        report(f"{key} {method}", rows)


if __name__ == "__main__":
    with TemporaryDirectory() as temporary:
        compare(Path(temporary))
