"""Report the first case where a Kern piece differs from the Rust reference.

Results are framed as a little-endian u32 length and that many bytes.
"""
import json
import struct
import sys


def frames(data):
    at = 0
    while at < len(data):
        if at + 4 > len(data):
            yield None
            return
        (n,) = struct.unpack_from("<I", data, at)
        if n == 0 or n > len(data) - at - 4:
            yield None
            return
        yield data[at + 4 : at + 4 + n]
        at += 4 + n


def main(argv):
    if argv[:1] == ["--count"]:
        with open(argv[1], "rb") as f:
            print(sum(1 for _ in frames(f.read())))
        return 0
    want_path, got_path, review_path = argv
    with open(want_path, "rb") as f:
        want = list(frames(f.read()))
    with open(got_path, "rb") as f:
        got = list(frames(f.read()))
    with open(review_path) as f:
        review = [json.loads(line) for line in f]
    for i, expected in enumerate(want):
        actual = got[i] if i < len(got) else b"<missing>"
        if actual != expected:
            case = review[i]["in"] if i < len(review) else "?"
            print(f"  case {i} input {json.dumps(case)[:300]}")
            print(f"  expected {expected[:200]!r}")
            print(f"  actual   {actual[:200]!r}")
            return 1
    if len(got) != len(want):
        print(f"  {len(got)} results for {len(want)} cases")
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
