"""Valid KTB1 images with columns the installed client understands or must refuse."""
from forms.storage import decode, encode
from forms.table import Table

OPTIONAL = {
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


def spans():
    # Two-column images let the probe check the final name beyond every
    # supported encoding without requiring a row decoder on this path.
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
            table = Table(("id", "value"), tuple((v, None) for v in data))
            raw = encode(table)
            assert decode(raw) == table
            tag = raw.index(b"\x02id") + 3
            assert raw[tag] == mode + 128*nullable, (mode, raw[tag])
            yield raw
    # Align lengths, names and encoded values on both sides of a page.
    for size in (*range(4072, 4099), 8192, 131072):
        yield encode(Table(("id", "value"), (("a"*size, None),)))
    yield encode(Table(("id", "value"), tuple((None if i%3 else i, i) for i in range(33000))))
    values = [str(i % 4096) for i in range(16000)]
    values[25] = "π"*33000
    yield encode(Table(("id", "value"), tuple((v, None) for v in values)))
