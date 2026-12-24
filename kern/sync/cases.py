"""Wire helpers and independent inspection of native images and replay."""
import os
from pathlib import Path
import struct
import subprocess
import sys

sys.path.insert(0, os.environ["KERN_TREE"])
from forms.log import apply, read
from forms.storage import decode, encode
from forms.table import Table, parse

WORK = Path(sys.argv[1])
HERE = Path(__file__).resolve().parent
CORE = HERE.parent / "core/reference"
SCHEMA = HERE.parent / "store/reference/store"
SYNC = WORK / "sync"
STORE = WORK / "store"
KEYS = {name: h.encode() for name, h in parse(
    (HERE / "reference/keys.kn").read_text().split("{")[1].split("}")[0]).rows}
A, B = KEYS["Alpha"], KEYS["Beta"]
DRAFTS, FAMILY = "project_drafts", "draft_families"
ID = b"0123456789abcdef0123456789ABCDEF"
LINK = b"b"*32


def manifest(*keys):
    return b"DSP1"+struct.pack("<I", len(keys))+b"".join(sorted(keys))


def field(data):
    if data is None:
        return b"\xff"*4
    return struct.pack("<I", len(data))+data


def page(scope, after, rows):
    out = bytearray(b"DSC1"+struct.pack("<q", after)+scope+struct.pack("<I", len(rows)))
    for seq, key, uid, body, family in rows:
        out += struct.pack("<q", seq)+key+field(uid)+field(body)+field(family)
    return bytes(out)


def unpack(data, scope, after):
    header = b"DSC1"+struct.pack("<q", after)+scope
    assert data.startswith(header)
    n, = struct.unpack_from("<I", data, len(header))
    pos = len(header)+4
    rows = []
    for _ in range(n):
        seq, key = struct.unpack_from("<q64s", data, pos)
        pos += 72
        row = [seq, key]
        for _ in range(3):
            size, = struct.unpack_from("<I", data, pos)
            pos += 4
            if size == 0xffffffff:
                row.append(None)
            else:
                row.append(data[pos:pos+size])
                pos += size
        rows.append(tuple(row))
    assert pos == len(data) and page(scope, after, rows) == data
    return rows


def log(db):
    path = db / "log.ktl"
    return path.read_bytes() if path.exists() else b""


def call(db, *args, data=b"", binary=SYNC, error=None):
    before = log(db)
    p = subprocess.run([binary, db, *map(str, args)], input=data, capture_output=True, timeout=8)
    if error is not None:
        assert p.returncode == 2 and p.stderr and not p.stdout and log(db) == before, (args, p)
        assert error.encode() in p.stderr, (args, error, p.stderr)
        return p.stderr.rstrip(b"\n")
    assert not p.returncode and not p.stderr, (args, p.returncode, p.stderr)
    return p.stdout


def write(db, name, rows):
    path = f"{name}.ktb"
    schema = decode((SCHEMA / path).read_bytes())
    (db / path).write_bytes(encode(Table(schema.columns, tuple(rows))))


def seed(db, rows=(), projects=("Alpha", "Beta")):
    db.mkdir(exist_ok=True)
    (db / "log.ktl").unlink(missing_ok=True)
    write(db, "projects", [(i, name, "private", None) for i, name in enumerate(projects, 1)])
    write(db, DRAFTS, [r[:4] for r in rows])
    links = [(uid, f) for _, _, uid, _, f in rows if f]
    write(db, FAMILY, [(i, uid, f) for i, (uid, f) in enumerate(links, 1)])


def state(db):
    tables = {name: decode((db / f"{name}.ktb").read_bytes()) for name in (DRAFTS, FAMILY)}
    data = log(db)
    if data:
        result = read(data)
        assert not result.torn and len(result.transactions) == 1
        tables = apply(tables, result.transactions, {name: 1 for name in tables})
    families = {uid: f for _, uid, f in tables[FAMILY].rows}
    result = bytearray()
    for seq, owner, uid, body in tables[DRAFTS].rows:
        result += f"\n{seq} {owner} {uid} {families.pop(uid, '-')} ".encode()
        result += b"-" if body is None else str(len(body.encode())).encode()+b":"+body.encode()
    assert not families
    return result


def frames(path):
    data = path.read_bytes()
    i = 0
    while i < len(data):
        size, = struct.unpack_from("<I", data, i)
        i += 4
        yield data[i:i+size]
        i += size
    assert i == len(data)


def cases(name, width):
    fields = frames(CORE / f"{name}.in")
    for result in frames(CORE / f"{name}.out"):
        row = [next(fields) for _ in range(width)]
        if result != b"!":
            yield row, result[1:]
    assert next(fields, None) is None
