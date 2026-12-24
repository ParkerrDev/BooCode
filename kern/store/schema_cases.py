"""Valid KTB1 images with columns the installed client understands or must refuse."""
from binascii import crc32
from contextlib import closing
from struct import pack
from pathlib import Path
import sqlite3

from forms.log import Delete, Put, record
from forms.storage import decode, encode
from forms.table import Table

OPTIONAL = {
    "retry_receipts": "thread provider tip receipt",
    "provider_args": "id value",
    "provider_choices": "thread version",
    "provider_profiles": "id version name command argc home usage_file usage_account",
    "send_tickets": "id ticket workspace client window thread token route predecessor binding prompt body turn",
}


def optional(name):
    return encode(Table(tuple(OPTIONAL[name].split()), ()))


def renamed(raw, index=-1):
    table = decode(raw)
    columns = list(table.columns)
    columns[index] = "future_field"
    result = encode(Table(tuple(columns), table.rows))
    assert decode(result).rows == table.rows
    return result


def swapped(raw):
    table = decode(raw)
    assert len(table.columns) > 1
    a, b, *others = table.columns
    return encode(Table((b, a, *others), table.rows))


# Only these five schemas are native to Slop. The masks follow the
# profile, assignment, retry and ticket writers, with bit zero for column one.
INTEGER_MASKS = {"retry_receipts": 5, "provider_args": 1, "provider_choices": 3,
                 "provider_profiles": 19, "send_tickets": 1145}
VALUES = {"INTEGER": 1, "TEXT": "x", "BLOB": b"x", "REAL": 0.5}


def declarations():
    # Use the actual Rust schema independently of the Slop signatures.
    with closing(sqlite3.connect(":memory:")) as conn:
        conn.executescript((Path(__file__).resolve().parents[2] / "src/schema.sql").read_text())
        names = [name for name, in conn.execute("SELECT name FROM sqlite_schema WHERE type='table'")
                 if name != "sqlite_sequence"]
        assert len(names) == 87
        result = {name: dict(conn.execute("SELECT name,type FROM pragma_table_info(?)", (name,)))
                  for name in names}
    for name, mask in INTEGER_MASKS.items():
        result[name] = {c: "INTEGER" if mask & 1 << i else "TEXT" for i, c in enumerate(OPTIONAL[name].split())}
    return result


def typed_tables():
    source = Path(__file__).resolve().parent / "reference/store"
    for name, fields in declarations().items():
        raw = optional(name) if name in OPTIONAL else (source / f"{name}.ktb").read_bytes()
        columns = decode(raw).columns
        if columns[0] == "rowid":
            fields = {"rowid": "INTEGER", **fields}
        assert tuple(fields) == columns, name
        yield name, fields


def future_files(db):
    # "threaxs" and "threads" share length, first and last bytes.
    # A name lookup must also compare the bytes between them.
    for name in ("a", "future_jobs", "threaxs", "x" * 64):
        yield db / (name + ".ktb"), encode(Table(("id", "phase"), ((1, "ready"),)))
    path = db / "log.ktl"
    prefix = path.read_bytes() if path.exists() else b"KTL1"
    for op in (Put("future_jobs", 1, (1, "ready")), Delete("threaxs", (1,)),
               Put("reply_usage", 1, (3, "x")), Delete("messages", (1, 2)),
               Put("reply_usage", 1, (1, 1, "model", "codex", 100, 4, 3, 2, 1, 0, "1.25"))):
        yield path, prefix + record([op])
    # Preserve complete checksum-valid frames even if a future codec adds
    # a cell tag. Check the last record and a record before a readable one.
    payload = record([Put("prompts", 1, (1, "ready"))])[12:]
    assert payload.endswith(b"\x02\x05ready")
    data = payload[:-7] + b"\x08\x05ready"
    header = pack("<II", len(data), crc32(data))
    changed = prefix + header + pack("<I", crc32(header)) + data
    yield path, changed
    yield path, changed + record([Delete("prompts", (1,))])


def changes():
    # Derive keys independently from SQLite's WITHOUT ROWID declarations.
    with closing(sqlite3.connect(":memory:")) as conn:
        conn.executescript((Path(__file__).resolve().parents[2] / "src/schema.sql").read_text())
        keys = {name: conn.execute("SELECT count(*) FROM pragma_table_info(?) WHERE pk>0",
                                  (name,)).fetchone()[0]
                for name, in conn.execute("SELECT name FROM pragma_table_list WHERE wr=1")}
    for name, fields in typed_tables():
        values = tuple(VALUES[kind] for kind in fields.values())
        width = keys.get(name, 1)
        yield Put(name, width, values), Delete(name, values[:width])


def wrong_last(raw, fields):
    kind = next(reversed(fields.values()))
    return retyped(raw, value=1 if kind != "INTEGER" else "one")


def retyped(raw, value="changed"):
    original = decode(raw)
    rows = original.rows or ((None,)*len(original.columns),)
    table = Table(original.columns, tuple((*row[:-1], value) for row in rows))
    data = encode(table)
    assert decode(data) == table
    return data


def span(mode, values, nullable=False):
    # Use a declared column of the requested kind so each valid span
    # reaches the next name. The only real column is at the end of t3_work.
    name, columns, index = {
        2: ("t3_unsupported", "scope key count", 0),
        6: ("preference_receipts", "sender pair request accepted_provider", 1),
        7: ("t3_work", "id thread source kind status detail child updated", 7),
    }.get(mode, ("provider_args", "id value", 0))
    fields = tuple(columns.split())
    blank = (None,)*len(fields)
    rows = tuple((*blank[:index], v, *blank[index+1:]) for v in values)
    table = Table(fields, rows)
    raw = encode(table)
    assert decode(raw) == table
    label = fields[index].encode()
    tag = raw.index(bytes([len(label)])+label) + 1 + len(label)
    assert raw[tag] == mode + 128*nullable, (mode, raw[tag])
    return name, raw


def spans():
    maximum = 2**63 - 1
    layouts = (
        (0, [None]), (1, [0, 2, -1, 4]), (2, ["hi", "hi", "π"]),
        (3, [-2**63, maximum]), (4, [2**54, 2**54+1, 2**54+3]),
        (5, list(range(500))), (6, [b"x"*16385, b"x"*16385, b"end"]),
        (7, [0.25, -3.5, 7.25]),
    )
    for mode, values in layouts:
        for nullable in (False, True):
            if mode == 0 and nullable:
                continue
            data = list(values)
            if nullable:
                data[1:1] = [None]*17
            yield span(mode, data, nullable)
    # Align lengths, names and encoded values on both sides of a page.
    for size in (*range(4072, 4099), 8192, 131072):
        yield span(2, ["a"*size])
    yield span(5, [None if i%3 else i for i in range(33000)], True)
    values = [str(i % 4096) for i in range(16000)]
    values[25] = "π"*33000
    yield span(2, values)
