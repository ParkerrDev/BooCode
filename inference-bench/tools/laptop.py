"""Import the public 4060 laptop study from an existing local clone."""

import csv
import io
import json
import subprocess
import sys
from pathlib import Path

REV = "8fa86c48d9978e94796eeb568bdeaa081537b36b"
URL = f"https://github.com/ParkerrDev/qwen4-35b-rtx4060-laptop/blob/{REV}/"
FIELDS = [
    "mixed",
    "edit",
    "code",
    "prose",
    "table",
    "short",
    "sampled",
    "cold_s",
    "accept_pct",
]


def file(path):
    return subprocess.check_output(
        ["git", "-C", sys.argv[1], "show", f"{REV}:results/{path}"], text=True
    )


def records(path):
    return [json.loads(line) for line in file(path).splitlines()]


def rate(rows):
    ms = sum(r["dms"] for r in rows)
    tokens = sum(round(r["tps"] * r["dms"] / 1000) for r in rows)
    return round(1000 * tokens / ms, 2)


index = {r["name"]: r for r in records("policy/index.jsonl")}
runs = []
for r in csv.DictReader(io.StringIO(file("policy/runs.csv"))):
    key = r["run"]
    entry = {k: float(r[k]) for k in FIELDS}
    entry.update(
        id=key,
        checks=int(r["checks"].split("/")[0]) if r["checks"] else None,
        misses=r["misses"],
        error=index[key].get("projection_nmse"),
    )
    runs.append(entry)
assert len(index) == len(runs) == 12
prior = {"seenA", "seenB", "seenC"}
cases = [r for r in records("retune/requests.jsonl") if r["run"] in prior]
cold = [r["cold_wall"] for r in records("retune/starts.jsonl") if r["run"] in prior]
for path in ["lookup/chain3-observed", "policy/refA", "policy/refB2", "policy/gpuEnd"]:
    rows = records(path + ".jsonl")
    assert rows[0]["ok"] and rows[0]["case"] == "cold"
    cases.extend(rows)
    cold.append(rows[0]["wall"])
cold.append(records("policy/restartLive.jsonl")[0]["wall"])
cold.extend(r["wall"] for r in records("policy/coldpilot.jsonl") if not r["early"])
loader = list(csv.DictReader(io.StringIO(file("loader/runs.csv"))))
launch = records("loader/retention.jsonl")
assert [r["retained"] for r in launch] == [False, True]
assert len(loader) == 14
for r in loader:
    if r["reader"] == "control":
        rows = records("loader/" + r["run"] + ".jsonl")
        assert rows[0]["ok"] and rows[0]["wall"] == float(r["reply_s"])
        cold.append(rows[0]["wall"])
        cases.extend(rows)
validation = [
    r
    for r in csv.DictReader(io.StringIO(file("loader/thresholds.csv")))
    if r["panel"] == "validation"
]
assert [r["value"] for r in validation] == ["0.35", "0.85"]
windows = list(csv.DictReader(io.StringIO(file("windows/runs.csv"))))
assert len(windows) == 8
for r in windows:
    rows = records("windows/" + r["run"] + ".jsonl")
    assert rows[0]["ok"] and rows[0]["wall"] == float(r["reply_s"])
    if r["profile"] == "control":
        cold.append(rows[0]["wall"])
        cases.extend(rows)
mixed = [r for r in cases if r["case"] in FIELDS[1:6]]
sampled = [r for r in cases if r["case"].startswith("sample-")]
assert (len(cold), len(mixed), len(sampled)) == (21, 165, 88)
data = {
    "url": URL,
    "runs": runs,
    "loader": {r["run"]: float(r["reply_s"]) for r in loader},
    "launch": [r["wall"] for r in launch],
    "windows": [
        {
            k: r[k]
            for k in (
                "run",
                "profile",
                "reply_s",
                "first_three_s",
                "mixed",
                "sampled",
                "checks",
            )
        }
        for r in windows
    ],
    "validation": [
        {k: r[k] for k in ("value", "tok_s", "wall_s", "checks", "checks_wall_s")}
        for r in validation
    ],
    "starts": cold,
    "mixed": rate(mixed),
    "sampled": rate(sampled),
}
target = Path(__file__).resolve().parents[1] / "data/laptop.js"
target.write_text("const laptopData = " + json.dumps(data, indent=2) + "\n")
