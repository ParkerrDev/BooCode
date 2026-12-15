"""Paired desktop and terminal handoffs compared with isolated Rust requests."""
from hashlib import sha256
import json
from pathlib import Path
import sys

DRAFT = "new request π\nsecond line"
CASES = ("rows", "bytes", "oversize", "errors")


def reference():
    path = Path(__file__).parent / "reference/transfer.out"
    rows = [line.split() for line in path.read_text().splitlines()]
    assert tuple(row[0] for row in rows) == CASES
    for case, count, size, files, digest in rows:
        assert files == "0" and len(digest) == 64
        yield case, int(count), int(size), digest


def seed(store, case):
    from forms.storage import decode, encode
    from forms.table import Table

    def replace(name, rows):
        path = store / (name + ".ktb")
        path.write_bytes(encode(Table(decode(path.read_bytes()).columns, tuple(rows))))

    assert case in CASES
    entries = [(1, 61, "user", "other thread", None)]
    for i in range(2, 47):
        role = "error" if i % 7 == 0 or case == "errors" else ("assistant" if i % 2 == 0 else "user")
        tail = "🦀"*40000 if case == "oversize" and i == 46 else "猫"*(1100 if case == "bytes" else 3)
        entries.append((i, 62, role, f"turn {i}\n{tail}", None))
    replace("messages", entries)
    for name in ("message_versions", "message_citations", "context_versions", "revisions",
                 "redo_edits", "organization_plans"):
        replace(name, [])
    replace("attachments", [(1, 46, "file", "report", "text/plain", 2, b"ok")])


def capture(root):
    child = root / "capture"
    child.write_text("""#!/usr/bin/env python3
from pathlib import Path
import sys
with Path(__file__).with_name("received").open("xb") as out:
    out.write(sys.stdin.buffer.read())
print('{"type":"result","subtype":"success","result":"received"}')
""")
    child.chmod(0o700)
    return child


def verify(root, digest):
    path = root / "received"
    data = path.read_bytes()
    assert data.endswith(DRAFT.encode()) and sha256(data).hexdigest() == digest
    path.unlink()


if __name__ == "__main__":
    for expected in CASES:
        case, counts, request = json.loads(next(sys.stdin))
        assert case == expected and request.endswith(DRAFT)
        print(case, *counts, sha256(request.encode()).hexdigest())
    assert not sys.stdin.read()
