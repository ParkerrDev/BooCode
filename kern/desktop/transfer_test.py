"""Check Metal draft indexing and checkpoint packets against the editor wire format."""
import random
from pathlib import Path
import sys

import host


def refused(call, *args, **options):
    try:
        call(*args, **options)
    except ValueError as error:
        return str(error)
    raise AssertionError(f"{call.__name__} accepted invalid state")


def draft_rows():
    from contextlib import contextmanager
    from io import BytesIO
    from types import SimpleNamespace
    from delivery_editor import Editor, editors

    class Capture:
        revision = 9
        sent = None

        @contextmanager
        def request(self, verb, row):
            self.sent = (verb, row)
            yield SimpleNamespace(stdout=BytesIO(f"ok {self.revision+1} 0\n".encode()))

    rng = random.Random(7139)
    largest = (1 << 63)-1
    capture = Capture()
    for case in range(40):
        count = 1 + case % 4
        source = bytearray(f"{count}\n".encode())
        expected = []
        total = 0
        for pane in range(1, count+1):
            text = "".join(rng.choices("x β字💭\r\n", k=rng.randrange(64)))
            if case == 39:
                text = "字x"*16384
            raw = text.encode()
            total += len(raw)
            a, c = (len(text[:rng.randrange(len(text)+1)].encode()) for _ in range(2))
            owner = (largest, largest-pane, 0 if pane == 1 else largest, pane)
            source += (" ".join(map(str, (*owner, a, c, len(raw))))+"\n").encode()+raw
            expected.append((*owner, a, c, text))
        actual = editors(bytes(source))
        assert len(actual) == count
        for item, row in zip(actual, expected, strict=True):
            room = 262144-total+len(row[-1].encode())
            assert item == Editor(*row, room) and item.space == room
        item = actual[-1]
        prefix = " ".join(map(str, row[:4])).encode()
        for replacement in (None, "", "雪\n💭"):
            data = (item.text if replacement is None else replacement).encode()
            a, c = (item.anchor, item.caret) if replacement is None else (len(data),)*2
            expected_row = prefix + (f" {a} {c} {len(data)}".encode() if data else b"") + b"\n" + data
            rev = capture.revision
            item.checkpoint(capture, replacement)
            assert capture.sent == ("put" if data else "clear", expected_row)
            assert capture.revision == rev+1
    checkpoint = capture.sent, capture.revision
    refused(item.checkpoint, capture, "x"*(room+1))
    refused(item.checkpoint, capture, "x\0y")
    assert (capture.sent, capture.revision) == checkpoint
    print("editor transfer: 40 snapshots, 100 editor budgets and 120 exact recovery operations")


def invalid_drafts():
    from delivery_editor import editors

    row = b"1 2 0 1 0 0 0\n"
    glyph = "💭".encode()
    cases = [b"", b"0\n", b"5\n"+row*5, b"1\n"+row+b"x", b"2\n"+row,
             b"2\n"+row+b"1 2 0 2 0 0 0\n", b"1\n"+row[:-1],
             b"1\n1 2 0 1 0 0 1\n\0", b"1\n1 2 0 1 0 0 1\n\xff",
             b"1\n1 2 0 1 0 0 1\n", b"1\n1 2 0 1 0 0 262145\n"+b"x"*262145,
             b"2\n1 2 0 1 0 0 262144\n"+b"x"*262144+b"1 3 0 2 0 0 1\ny"]
    for i, bad in enumerate((0, 0, -1, 2, 5, 5, -1)):
        for value in (bad, 2**63, 10**180):
            fields = [1, 2, 0, 1, 0, 0, 4]
            fields[i] = value
            cases.append(b"1\n"+(" ".join(map(str, fields))+"\n").encode()+glyph)
    for a, c in ((1, 0), (0, 2), (3, 4)):
        cases.append(f"1\n1 2 0 1 {a} {c} 4\n".encode()+glyph)
    for source in cases:
        refused(editors, source)
    print("editor transfer:", len(cases), "malformed drafts refused")


if __name__ == "__main__":
    if len(sys.argv) == 2:
        host.TRANSFER = Path(sys.argv[1]).resolve()
    draft_rows()
    invalid_drafts()
