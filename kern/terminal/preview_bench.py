"""Compare one terminal preview handoff per poll on identical UTF-8 deltas."""
from contextlib import closing
from pathlib import Path
from statistics import median
from struct import pack
import sys
from time import perf_counter_ns

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "desktop"))
from delivery_preview import Preview

TURN = "a"*32
PROOF = b"b"*64 + TURN.encode()


def replay(ordered, batches):
    with closing(Preview(ordered, decoder=Path(__file__).parent / ".build/preview-wire")) as reader:
        return consume(reader, ordered, batches)


def consume(reader, ordered, batches):
    reader.ordered = ordered
    reader._consume(TURN, reader.magic + TURN.encode())
    sent = 0
    for batch in batches:
        prefix = reader._consume(TURN, batch)
        data = PROOF + (reader.events if ordered else prefix.encode())
        sent += len(data)
    assert reader.size == 65536 and reader.frames == 512
    return sent


def compare(width):
    # 512 frames of 128 bytes each. Time only framing and serialization.
    parts = [pack("<II", i*128, 128) + ("π"*64).encode() for i in range(512)]
    batches = [b"".join(parts[i:i+width]) for i in range(0, 512, width)]
    samples = [[], []]
    lengths = [replay(False, batches), replay(True, batches)]
    for run in range(100):
        for mode in (run % 2, 1 - run % 2):
            start = perf_counter_ns()
            sent = replay(bool(mode), batches)
            samples[mode].append(perf_counter_ns() - start)
            assert sent == lengths[mode]
    for label, series, amount in zip(("cumulative", "ordered"), samples, lengths, strict=True):
        print(f"{len(batches)} polls {label}: {amount} bytes, {median(series)/1e6:.3f} ms median")


if __name__ == "__main__":
    for group in (1, 16, 64):
        compare(group)
