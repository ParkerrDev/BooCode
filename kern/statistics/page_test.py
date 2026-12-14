"""Compare native desktop tables with the Rust report for the same instant."""
from collections import defaultdict
from fractions import Fraction
from forms import source, table


def share_label(part, whole):
    """One decimal, with strict endpoint guards before ties-to-even rounding."""
    if part is None or not whole:
        return ""
    tenths = Fraction(1000 * part, whole)
    if 0 < tenths < 1:
        return "<0.1%"
    if 999 < tenths < 1000:
        return ">99.9%"
    integer, decimal = divmod(round(tenths), 10)
    return f"{integer}.{decimal}%"


def records(lines, tag, width):
    header = " ".join(f"f{i}" for i in range(width))
    return table.parse("\n".join([header, *lines[tag]])).rows


def compare_page(report, data):
    assets, rest = source.parse(data.decode())
    assert not rest.strip()
    page = {k: asset.value.rows for k, asset in assets.items()}
    assert set(page) == {"usage", "first_context", "timeline", "by_provider", "by_model"}
    lines = defaultdict(list)
    for row in report.decode().splitlines():
        tag, values = row.split(" ", 1)
        lines[tag].append(values)
    (version, periods, providers, models, _), = records(lines, "usage", 5)
    assert version == 1
    total, = records(lines, "total", 12)
    if models == 0:
        total = (*total[:4], *(None,) * 6, *total[-2:])
    assert page["usage"] == (total,)
    first = [(0, None), (0, None)]
    for lean, count, average in records(lines, "first", 3):
        first[lean] = count, average
    assert page["first_context"] == tuple(first)

    model_rows = records(lines, "model", 11)
    measured = {row[0] for row in model_rows}
    expected = records(lines, "provider", 12)
    assert providers == len(page["by_provider"]) == len(expected)
    for actual, rust in zip(page["by_provider"], expected, strict=True):
        name, _, replies, unknown, unpriced, *metrics = rust
        tokens, cost = metrics[-2:]
        if name not in measured and models < 256:
            assert tokens == 0 and unknown == replies
            tokens = None
        assert actual == (name, None, replies, tokens, cost, unpriced, unknown)
    assert models == len(page["by_model"]) == len(model_rows)
    for actual, rust in zip(page["by_model"], model_rows, strict=True):
        name, model, replies, unpriced, *metrics = rust
        assert actual == (name, model, replies, *metrics[-2:], unpriced, 0)

    points = records(lines, "point", 2)
    assert len(points) == providers * periods and len(page["timeline"]) == periods
    labels = records(lines, "period", 1)
    for i, (label, count, tokens, cost) in enumerate(page["timeline"]):
        assert (label,) == labels[i]
        assert (tokens or 0, cost or 0) == tuple(sum(p[j] for p in points[i::periods]) for j in (0, 1))
        if count == 0:
            assert tokens is cost is None
    return page
