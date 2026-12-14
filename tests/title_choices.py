"""Compare explicit local selection with a loopback model confirming one menu digit."""
import hashlib
import json
from pathlib import Path
import shutil
import sys
import tempfile

from action_learning import Project
from action_naming import HELD_OUT, brain, fit
from branch_actions import provider_calls
from naming_model import local, request
from title_actions import CASES, FIT, PROMPT, SKIP


def exercise(p):
    model = request("models")["data"][0]["id"]
    (p.root/"curl").symlink_to(Path(shutil.which("curl")).resolve(strict=True))
    fit(p, {"approve_ms": [], "teach_ms": []})
    for phrase, answer, _ in FIT[:2]:
        p.teach("once", p.review(PROMPT+phrase, answer))
    assert provider_calls(p, None) == 8
    cases = [*HELD_OUT, *((PROMPT+phrase, 4, expected) for phrase, expected, _ in CASES)]
    rows = []
    for index, (prompt, digit, expected) in enumerate(cases):
        row = dict(prompt=prompt, digit=digit, expected=expected)
        order = ["suggest", "consult"]
        if index % 2:
            order.reverse()
        for method in order:
            row[method] = local(p, prompt, digit, expected, method)
        assert row["suggest"]["correct"]
        assert row["suggest"]["input_tokens"] == row["suggest"]["output_tokens"] == 0
        assert row["consult"]["input_tokens"] > 0 and row["consult"]["output_tokens"] > 0
        rows.append(row)
    for phrase in SKIP:
        rejected = brain(p, "consult", PROMPT+phrase)
        assert rejected["selected"] == rejected["inference"] == 0
        assert rejected["menu"] is None
    assert provider_calls(p, None) == 8
    return dict(binary=hashlib.sha256(p.binary.read_bytes()).hexdigest(),
                model=model, cases=rows, skipped=list(SKIP))


if __name__ == "__main__":
    if not __debug__ or len(sys.argv) != 2:
        raise SystemExit("Pass the CLI executable and enable assertions")
    with tempfile.TemporaryDirectory() as folder:
        project = Project(folder, Path(sys.argv[1]).resolve(strict=True), None)
        print(json.dumps(exercise(project), ensure_ascii=False, indent=2))
