"""Material from the disposable Rust store, shared by both native clients."""
from pathlib import Path

from forms.storage import decode, encode
from forms.table import Table, parse

REFERENCE = parse((Path(__file__).parent / "reference/rewind_material.kn").read_text()).rows


def files(thread):
    return [(file, message, source, name, mime, size,
             bytes.fromhex(content) if content != 'missing' else None)
            for owner, message, _, _, file, source, name, mime, size, content in REFERENCE
            if owner == thread]


def citations(thread):
    return sorted({(message, value) for owner, message, _, value, *_ in REFERENCE
                   if owner == thread and value})


def install(directory):
    bodies = {message: body for owner, message, body, *_ in REFERENCE if owner == 101}
    original = decode((directory/"messages.ktb").read_bytes()).rows
    messages = [(k, thread, role, bodies.get(k, text), source)
                for k, thread, role, text, source in original]
    for name, rows in (("attachments", files(101)), ("message_citations", citations(101)),
                       ("messages", messages)):
        path = directory / f"{name}.ktb"
        path.write_bytes(encode(Table(decode(path.read_bytes()).columns, tuple(rows))))


def verify(read):
    # The native reader emits binary cells as hex, outside the text table grammar.
    header, *lines = read("attachments").decode().splitlines()
    assert header == "id message source name mime bytes content"
    for line, expected in zip(lines, files(101)+files(103), strict=True):
        fields, blob = line.rsplit(" ", 1)
        row, = parse(header.removesuffix(" content")+"\n"+fields).rows
        assert row == expected[:-1]
        assert blob == ("~" if expected[-1] is None else "0x"+expected[-1].hex())
    assert list(parse(read("message_citations").decode()).rows) == citations(101)+citations(103)
    expected = sorted({(thread, message, body) for thread, message, body, *_ in REFERENCE})
    messages = parse(read("messages").decode()).rows
    assert sorted((thread, key, body) for key, thread, _, body, _ in messages
                  if thread in (101, 103)) == expected
