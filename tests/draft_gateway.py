"""Run the same Mac client against alternating builds on the same Linux machine."""
import contextlib
import io
import json
import os
from pathlib import Path
import statistics
import sys
import tempfile

import paired_recovery as pair


def trial(host, app):
    pair.APP = app
    with tempfile.TemporaryDirectory() as folder:
        output = io.StringIO()
        with contextlib.redirect_stdout(output):
            pair.on_linux(pair.Workspace(Path(folder), "Linux"), host)
        return json.loads(output.getvalue())


def compare(host, previous):
    apps = {"previous": previous, "current": pair.APP}
    order = ["previous", "current", "current", "previous"] * 2
    runs = []
    for label in order:
        result = trial(host, apps[label])
        assert not runs or result["mac"] == runs[0]["mac"]
        runs.append(dict(result, gateway=label))
        print(f"Finished {label} trial {len(runs)}", file=sys.stderr, flush=True)
    summary = {}
    for label in apps:
        trials = [r for r in runs if r["gateway"] == label]
        assert all(t["linux"] == trials[0]["linux"] for t in trials)
        values = {k: [ms for t in trials for ms in t[k]["samples_ms"]] for k in ("primary", "fallback")}
        values["retry"] = [t["recovery_ms"] for t in trials]
        summary[label] = {k: statistics.median(ms) for k, ms in values.items()}
    assert runs[0]["linux"] != runs[1]["linux"]
    return {"date": "2026-12-12", "method": "Same installed Mac client over SSH on one LAN. "
            "ABBA twice with a new local and remote project each time. Median of 40 unchanged syncs "
            "per route and build and four first retries per build. Includes process startup.",
            "median_ms": summary, "runs": runs}


if __name__ == "__main__":
    if len(sys.argv) != 3 or not __debug__:
        sys.exit("usage: python3 -B tests/draft_gateway.py SSH_HOST PREVIOUS_CLI")
    os.umask(0o077)
    print(json.dumps(compare(sys.argv[1], Path(sys.argv[2]).resolve(strict=True)), indent=2))
