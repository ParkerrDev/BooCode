"""Pair the ordinary terminal before and after a change on identical local data."""
from pathlib import Path
from statistics import median
from tempfile import TemporaryDirectory
from time import perf_counter_ns
import sys

from compare import B, END, LEFT, MAGIC, PAGE_UP, RIGHT, client, synthetic
from preview_test import text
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


def captions(binary, store, count):
    ref.replace(store, "reply_context", [(i, i, (i//2)%2) for i in range(2, count+1, 2)])
    actions = (
        ("reload", b"\x12", f"First request · {count} tokens · Harness default"),
        ("open", B+b"h", f"Reply {count}   {count//2} of {count//2}"),
        ("previous", LEFT, f"First request · {count-2} tokens · P3 Code lean"),
        ("next", RIGHT, f"First request · {count} tokens · Harness default"),
    )
    elapsed = {name: [] for name, _, _ in actions}
    with client(binary, store, 1) as send:
        send()
        for _ in range(100):
            for name, key, expected in actions:
                start = perf_counter_ns()
                frame = send(key)
                elapsed[name].append(perf_counter_ns() - start)
                assert expected in text(frame), (name, frame)
            send(b"\x1b")
            assert actions[0][2] in text(send(None))
    for name, times in elapsed.items():
        print(f"{count//2} measured replies, {name}, 100 frames, median ms {median(times)/1e6:.3f}")


if __name__ == "__main__":
    if len(sys.argv) != 3 or sys.argv[2] == "--captions":
        raise SystemExit("usage: measure_history.py EARLIER_BINARY LATER_BINARY | --captions BINARY")
    paths = tuple(Path(arg).absolute() for arg in sys.argv[1:] if arg != "--captions")
    print("binary bytes", *(item.stat().st_size for item in paths))
    with TemporaryDirectory() as temp:
        for size in (128, 8192):
            store = fixture(Path(temp), size)
            if sys.argv[1] == "--captions":
                captions(paths[0], store, size)
            else:
                paired(paths, store, size)
