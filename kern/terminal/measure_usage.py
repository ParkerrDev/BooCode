"""Time the same local report through both Slop frontends, without painting."""
from contextlib import closing
from pathlib import Path
from statistics import median
import sys
from tempfile import TemporaryDirectory
from time import perf_counter_ns

from usage_test import HERE, NOW, OPEN, RELOAD, ESC, TAB, d, fixed_report, fixture, overview, snapshot, visible

sys.path.insert(0, str(HERE.parent / "desktop"))
from forms import source
from host import Workspace
from usage import snapshot as read_report, usage_page


def terminal_sample(send, page):
    started = perf_counter_ns()
    view = send(OPEN)
    opened = perf_counter_ns() - started
    assert "Overview" in visible(view), visible(view)[:250]
    overview(view, page)
    started = perf_counter_ns()
    refreshed = send(RELOAD)
    reload_ns = perf_counter_ns() - started
    assert refreshed == view
    started = perf_counter_ns()
    providers = send(TAB)
    tab_ns = perf_counter_ns() - started
    assert "Providers" in visible(providers)
    send(ESC)
    send(None)
    return opened, reload_ns, tab_ns


def desktop_sample(scene, page):
    started = perf_counter_ns()
    with closing(usage_page(scene, 30, 0, now=NOW)) as result:
        elapsed = perf_counter_ns() - started
        window = result.window
        assert window.tree[0].key == "usage"
        labels = {node.text for node in window.tree if node.role == 2}
        total, = page["usage"]
        dollars, fraction = divmod(total[10], 1_000_000)
        assert {str(total[9]), f"${dollars}.{fraction:06}", "Processed tokens"} <= labels
    return elapsed


def samples(store):
    scene = Workspace(store, editable=True)
    report = read_report(scene, 30, now=NOW)
    assets, rest = source.parse(report.decode())
    assert not rest.strip()
    page = {k: asset.value.rows for k, asset in assets.items()}
    with fixed_report(store) as send:
        send()
        for i in range(36):
            if i % 2:
                desk = desktop_sample(scene, page)
            opened, refreshed, switched = terminal_sample(send, page)
            if not i % 2:
                desk = desktop_sample(scene, page)
            if i >= 4:
                yield i-3, opened, desk, refreshed, switched


def main():
    d.BIN = Path(sys.argv[1]).resolve() if len(sys.argv) == 2 else HERE / ".build"
    assert (d.BIN / "statistics").read_bytes() == (HERE.parent / "desktop/build/statistics").read_bytes()
    with TemporaryDirectory() as folder:
        store, _ = fixture(Path(folder), "usage")
        before = snapshot(store)
        rows = list(samples(store))
        assert snapshot(store) == before
    columns = "sample terminal_ns desktop_ns refresh_ns providers_ns"
    print("table usage_timings {")
    print(columns)
    for row in rows:
        print(*row)
    print("}")
    for key, values in zip(columns.split()[1:], list(zip(*rows))[1:], strict=True):
        print(key, "median", median(values), "p95", sorted(values)[30], file=sys.stderr)


if __name__ == "__main__":
    main()
