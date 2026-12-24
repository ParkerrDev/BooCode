"""Compare the native snapshot to Rust and open it in the actual offscreen desktop."""
from contextlib import closing
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile

from report_oracle import build, HERE

NOW = 1893456000
REF = HERE / "reference"


def group(name, source, selector="-", enabled=1, signed=1):
    return [name, str(enabled), str(signed), selector, str(source)]


def save(work, name, data, age=0):
    path = work / name
    path.write_bytes(data if isinstance(data, bytes) else json.dumps(data).encode())
    os.utime(path, (NOW - age, NOW - age))
    return path


def cases(work):
    direct = save(work, "direct", (REF / "direct.json").read_bytes())
    shared = save(work, "shared", (REF / "shared.json").read_bytes())
    args = group("Café", direct)
    args += group("Hidden", shared, "id:north", enabled=0)
    args += group("Other", shared, "active", signed=0)
    for name, selector in (("Ambiguous", "-"), ("Missing", "id:missing"), ("Expired", "id:old"),
                           ("Offline", "id:gone"), ("Disconnected", "id:later")):
        args += group(name, shared, selector)
    args += group("Absent", "-")
    args += group("Signed out", "-", signed=0)
    for label, data, age in (
            ("Duplicate", {"accounts": [{"id": "a"}, {"id": "a"}]}, 0),
            ("Invalid", b"[", 0),
            ("Too old", {"resetCredits": {"available": 3}}, 3600),
            ("Fresh", {"tierLabel": "enterprise", "resetCredits": {"available": 1,
                       "nextExpiresAt": "2029-01-01T00:00:00Z"}}, 3599),
            ("Ahead", {"limits": [{"percent": 0}]}, -61),
            ("Allowed", {"limits": [{"percent": 1}]}, -60),
            ("Old fetch", {"limitsFetchedAt": (NOW-3600)*1000, "fetchedAt": NOW*1000}, 0),
            ("Future fetch", {"fetchedAt": (NOW+61)*1000}, 0),
            ("Flag", {"limitsStale": True, "tierLabel": "plus"}, 0),
            ("Fallback", {"limitsFetchedAt": None, "fetchedAt": 1, "tierLabel": "pro"}, 0),
            ("No credits", {"tierLabel": "business", "resetCredits": {"nextExpiresAt": "bad"}}, 0),
            ("Unknown", {"limits": [{"percent": None}, {"percent": "1"}]}, 0)):
        args += group(label, save(work, label, data, age))
    return args


def invoke(cmd, args, work, success=True):
    result = subprocess.run([*cmd, *args], cwd=work, input=b"", capture_output=True, timeout=10,
                            env={"HOME": str(work), "PATH": "", "TMPDIR": str(work)})
    if success:
        assert result.returncode == 0 and not result.stderr, result.stderr
        assert 0 < len(result.stdout) <= 262144
    else:
        assert result.returncode == 2 and result.stderr and not result.stdout, result
    return result.stdout


def exact(actual, expected):
    if actual != expected:
        import difflib
        diff = difflib.unified_diff(expected.decode().splitlines(), actual.decode().splitlines(),
                                    fromfile="Rust", tofile="Kern", lineterm="")
        raise AssertionError("\n".join(diff))


def rejection(cmd, work):
    normal = save(work, "valid", {"limits": [{"percent": 0.5}]})
    bad = save(work, "oversized", b" " * 262145)
    link = work / "alias"
    link.symlink_to(normal)
    pipe = work / "pipe"
    os.mkfifo(pipe)
    shared = work / "shared"
    for args in ([], ["partial"], group("A", normal, enabled=2), group("A", normal, signed=-1),
                 group("A", normal, "first"), group("A", normal, "id: a"), group("A", normal, "id:"),
                 group("A", normal, "id:" + "é"*65), group("A", "-", "active"),
                 group("", normal), group("bad\nname", normal), group("é"*25, normal),
                 group("A", normal) + group("A", shared, "id:north"),
                 group("A", normal) + group("B", normal),
                 group("A", shared, "id:south") + group("B", shared, "active"),
                 sum((group(str(i), "-") for i in range(33)), [])):
        invoke(cmd, args, work, False)
    for path in (link, pipe, bad, work, work / "missing"):
        invoke(cmd, group("A", normal) + group("B", path), work, False)
    for data in ({"limits": [{"percent": 1}]}, {"accounts": [], "resetCredits": {"available": 99}}):
        no_active = save(work, "no-active", data)
        actual = invoke(cmd, group("A", no_active, "active"), work)
        assert b'"Account unavailable" ~ ~' in actual and b"99" not in actual
    for clock in ("-1", "4294967296", "1e4"):
        invoke([cmd[0], clock], group("A", normal), work, False)


def edges(work):
    now = NOW * 1000
    streams = [
        ("-", b"[]"), ("-", b"null"), ("-", b'{"limits":"\\xff"}'),
        ("-", {"accounts": []}), ("-", {"accounts": None}),
        ("-", {"accounts": [{"id": " x"}]}), ("-", {"accounts": [{"id": "\u2002x"}]}),
        ("-", {"accounts": [{"id": "x\u00a0"}]}), ("-", {"accounts": [{"id": "x\n"}]}),
        ("id:b", {"accounts": [{"id": "b"}, {"id": "a"}, {"id": "a"}]}),
        ("active", {"accounts": [{"id": "a", "active": True}, {"id": "b", "active": True}]}),
        ("active", {"accounts": [{"id": "a", "active": 1}]}),
        ("id:b", {"offline": True, "accounts": [{"id": "b"}]}),
        ("id:b", {"ready": False, "accounts": [{"id": "b", "tierLabel": "free"}]}),
        ("id:b", {"accounts": [{"id": "b", "offline": True}], "limits": [{"percent": 1}]}),
        ("id:63", {"accounts": [{"id": str(i)} for i in range(64)]}),
        ("id:63", {"accounts": [{"id": str(i)} for i in range(65)]}),
        ("-", {"limitsFetchedAt": now+60999, "fetchedAt": 1, "tierLabel": "edu"}),
        ("-", {"limitsFetchedAt": now+61000}), ("-", {"fetchedAt": now-3600000}),
        ("-", {"limitsFetchedAt": 0, "fetchedAt": 1, "tierLabel": "plus"}),
        ("-", {"limitsFetchedAt": 1.5, "resetCredits": {"available": 0}}),
        ("-", {"limitsFetchedAt": 1, "limits": [{"percent": 0.2}]}),
        ("-", {"limits": [1, False, {"percent": 0.2, "label": "X\nY", "minutes": 1.5}]}),
        ("-", {"tierLabel": "a"*65, "resetCredits": {"available": "0"}}),
        ("-", {"limits": [{"percent": x} for x in [-1, -0.0, 0.0049, 0.005, 0.285, 0.575, 0.999, 2]]}),
        ("-", {"limits": [{"percent": 1, "resetsAt": x} for x in [
            "2030-01-01T00:00:00.999Z", "2030-01-01T00:00:01.9Z", "2030-01-01t01:00:01+01:00",
            "2030-01-01T00:00:01-08:30", "2030-02-29T00:00:00Z", "1960-01-01T01:00:00Z",
            "2106-02-07T06:28:15Z", "2106-02-07T06:28:16Z"]]}),
        ("-", {"limitsFetchedAt": 2**64-1}),
        ("-", {"limitsFetchedAt": 2**64}),
        ("-", b'{"limits":[{"percent":-1e-999},{"percent":1.23e-30},{"percent":-1e-30}]}'),
        ("-", {"limits": [{"percent": 0.2, "resetsAt": x} for x in [
            "2031-01-01 10:00:00Z", "2031-01-01x10:00:00Z", "2031-01-01T00:00:00+24:00",
            "2032-12-31T23:59:60Z", "2032-02-01T00:59:60+01:00", "2032-01-30T23:59:60Z"]]}),
    ]
    args = []
    for i, (selector, data) in enumerate(streams):
        name = f'Case {i}' if i else 'Quoted "name" \\ #'
        args += group(name, save(work, f"stream-{i}", data), selector)
    return args


def compare(cmd, work, oracle, args, filename):
    expected = (REF / filename).read_bytes()
    if oracle:
        exact(invoke([oracle], args, work), expected)
    actual = invoke(cmd, args, work)
    exact(actual, expected)
    return actual


def maximum(cmd, work):
    payload = {"limits": [{"label": "\\"*64, "percent": 0.99, "minutes": 525600}] * 8,
               "tierLabel": "T"*64, "resetCredits": {"available": 2**63 - 1}}
    report = json.dumps(payload).encode().ljust(262144)
    args = []
    for i in range(32):
        args += group(str(i).rjust(48, "A"), save(work, f"input-{i}", report))
    result = invoke(cmd, args, work)
    assert result.count(b'"Current"') == 32 and result.count(b' 99 525600 ~ 0') == 256
    overflow = save(work, "overflow", {"resetCredits": {"available": 2**63}})
    assert b'"Invalid reading" ~ ~' in invoke(cmd, group("A", overflow), work)


def desktop(work, result, args):
    sys.path.insert(0, str(HERE.parent / "desktop"))
    from limits import Reports, limits_page
    from limits_test import frame, has
    from panes_test import fixture, image
    from statistics_test import labels, redraw

    scene = fixture(work, "ktb")
    before = image(scene)
    path = save(work, "snapshot.kn", result)
    source = Reports(tuple(tuple(args[i:i+5]) for i in range(0, len(args), 5)))
    with closing(limits_page(scene, source, now=NOW)) as page:
        assert page.snapshot == result and page.window.action(7) == ("limits", ())
        assert "Codex · 5h" in labels(page.window)
        # A later refresh recalculates freshness. It cannot mutate a page already open.
        with closing(limits_page(scene, source, now=NOW + 3600)) as fresh:
            assert b'"Caf\xc3\xa9" 1 1 ~ "Stale" ~ ~' in fresh.snapshot
            assert "Codex · 5h" not in labels(fresh.window)
        (work / "direct").unlink()
        try:
            limits_page(scene, source, now=NOW)
        except ValueError:
            pass
        else:
            raise AssertionError("A missing report must fail the refresh")
        assert page.snapshot == result and "Codex · 5h" in labels(page.window)
        assert path.read_bytes() == result
    for size in ((480, 360), (1420, 900)):
        with closing(limits_page(scene, path, now=NOW)) as page:
            w = page.window
            w.send(16, 0, *size)
            frame(scene, w)
            assert "Codex · 5h" in labels(w)
            redraw(w, "limits-member-1")
            assert {"Pro Lite", "No reset credits banked", "67% left"} <= set(labels(w))
            redraw(w, "limits-back")
            redraw(w, "limits-accounts")
            redraw(w, "limits-linked-2")
            assert {"Reported hidden", "Team", "2 reset credits banked · next expires in 5d 0h"} <= set(labels(w))
            assert not has(w, "limits-visibility")
            redraw(w, "limits-back")
            redraw(w, "limits-profile-1")
            assert has(w, "limits-visibility") and not has(w, "limits-use-reset")
    assert image(scene) == before


def main():
    with tempfile.TemporaryDirectory(dir="/var/tmp") as folder:
        work = Path(folder)
        cmd = [Path(sys.argv[1]).resolve(), str(NOW)]
        oracle = build(work) if "--rust" in sys.argv else None
        args = cases(work)
        result = compare(cmd, work, oracle, args, "reports.kn")
        compare(cmd, work, oracle, edges(work), "report_edges.kn")
        rejection(cmd, work)
        maximum(cmd, work)
        desktop(work, result, args)
    print("limits reports: selection, freshness, credits, resets, bounds and Ctrl+L passed")


if __name__ == "__main__":
    main()
