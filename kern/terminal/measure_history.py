"""Pair the ordinary terminal before and after a change on identical local data."""
from pathlib import Path
from statistics import median
from tempfile import TemporaryDirectory
from time import perf_counter_ns
import sys

from compare import END, MAGIC, PAGE_UP, client, synthetic
from saved_test import ref


def fixture(root, count):
    store = synthetic(root, f"history-{count}")
    (store / "log.ktl").write_bytes(MAGIC)
    ref.setup(store, ref.sample(70, ms=2718, issues=5))
    ref.replace(store, "messages", [(i, 1, "user" if i%2 else "assistant",
                                    f"message {i}  λ  猫  é", None)
                                   for i in range(1, count+1)])
    return store


def paired(binaries, store, count):
    elapsed = [[[], []] for _ in range(2)]
    with client(binaries[0], store, 1) as first, client(binaries[1], store, 1) as second:
        processes = (first, second)
        assert first() == second()
        for pair in range(100):
            for kind, key in enumerate((b"\x12", PAGE_UP if pair%2 == 0 else END)):
                order = (0, 1) if (pair//2)%2 == 0 else (1, 0)
                screens = []
                for index in order:
                    start = perf_counter_ns()
                    frame = processes[index](key)
                    elapsed[kind][index].append(perf_counter_ns() - start)
                    screens.append(frame)
                assert screens[0] == screens[1], (count, pair, key)
    for label, times in zip(("reload", "scroll"), elapsed, strict=True):
        print(f"{count} messages, {label}, 100 identical frames, median ms",
              *(f"{median(durations)/1e6:.3f}" for durations in times))


if __name__ == "__main__":
    paths = tuple(Path(arg).absolute() for arg in sys.argv[1:])
    if len(paths) != 2:
        raise SystemExit("usage: measure_history.py EARLIER_BINARY LATER_BINARY")
    print("binary bytes", *(item.stat().st_size for item in paths))
    with TemporaryDirectory() as temp:
        for size in (128, 8192):
            paired(paths, fixture(Path(temp), size), size)
