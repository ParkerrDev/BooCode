"""Compare first frame and repeated reloads using two built terminal directories."""
from importlib.util import module_from_spec, spec_from_file_location
from pathlib import Path
from statistics import median
import sys
from tempfile import TemporaryDirectory
from time import perf_counter_ns

from compare import QUIT, synthetic


def frontend(directory):
    # The fixture speaks the framed protocol directly for setup and reload.
    path = directory / "terminal.py"
    if not path.is_file():
        path = Path(__file__).parent / "test_host/terminal.py"
    spec = spec_from_file_location("bench", path)
    module = module_from_spec(spec)
    spec.loader.exec_module(module)
    module.TASK = directory / ".build/terminal"
    return module


def render(module, store, private):
    frames = []
    module.write = frames.append
    begin = perf_counter_ns()
    with module.launch(private, "1", [store]) as task:
        module.exchange(task, (120, 22))
        opened = perf_counter_ns() - begin
        assert frames[-1]
        begin = perf_counter_ns()
        module.exchange(task, (120, 22), b"\x12")
        reloaded = perf_counter_ns() - begin
        assert frames[-1]
        module.exchange(task, (120, 22), QUIT)
        assert task.wait(timeout=5) == 0
    return (opened, reloaded), frames


def compare(root, builds, mode):
    store = synthetic(root, mode)
    private = root / "private" if mode == "editor" else None
    for sample in range(36):
        results = [None, None]
        for index in (sample%2, 1-sample%2):
            results[index] = render(builds[index], store, private)
        assert results[0][1] == results[1][1], (mode, sample)
        if sample >= 4:
            yield sample-3, *results[0][0], *results[1][0]


def main():
    builds = [frontend(Path(arg).resolve()) for arg in sys.argv[1:]]
    if len(builds) != 2:
        raise SystemExit("usage: measure_opening.py BEFORE AFTER")
    with TemporaryDirectory() as folder:
        for mode in ("viewer", "editor"):
            rows = list(compare(Path(folder), builds, mode))
            print("table", mode, "{")
            print("sample before_ns reload_before_ns after_ns reload_after_ns")
            for row in rows:
                print(*row)
            print("}")
            for field, samples in enumerate(list(zip(*rows))[1:], 1):
                print(mode, field, "median", median(samples), "p95", sorted(samples)[30], file=sys.stderr)


if __name__ == "__main__":
    main()
