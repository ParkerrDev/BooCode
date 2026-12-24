"""Test changing project title conventions, including replay in the terminal."""
import argparse
import hashlib
import json
from pathlib import Path
import subprocess
import sys
import tempfile

from action_learning import Project
from action_naming import FAMILIES, brain
from branch_actions import provider_calls, replay
from naming_model import model_turn, request
from terminal_learning import terminal


PROMPT = "Write a release title for "
CONVENTIONS = (
    "Use sentence case, a space and the original issue ID in parentheses at the end. No final period.",
    "Updated convention. Lead with the original issue ID in square brackets, a space and the title in sentence case. No final period.",
)
EXAMPLE = ("Save CSV (WEB-1)", "[WEB-1] Save CSV")
FIT = (
    ("UI-91 restore themes", "Restore themes (UI-91)", "[UI-91] Restore themes"),
    ("PDF-37 fix printing", "Fix printing (PDF-37)", "[PDF-37] Fix printing"),
    ("GH-43 show workspaces", "Show workspaces (GH-43)", "[GH-43] Show workspaces"),
    ("WEB-12 save templates", "Save templates (WEB-12)", "[WEB-12] Save templates"),
)
CASES = (
    ("SYNC-10 keep drafts", "Keep drafts (SYNC-10)", "[SYNC-10] Keep drafts"),
    ("MAC-306 resolve paths", "Resolve paths (MAC-306)", "[MAC-306] Resolve paths"),
    ("CLI-7 display usage", "Display usage (CLI-7)", "[CLI-7] Display usage"),
    ("P3-007 retry API", "Retry API (P3-007)", "[P3-007] Retry API"),
    ("OS-18 éditer le PDF", "Éditer le PDF (OS-18)", "[OS-18] Éditer le PDF"),
    ("APP-23 cache cache keys", "Cache cache keys (APP-23)", "[APP-23] Cache cache keys"),
    ("IO-404 update foo_bar.rs", "Update foo_bar.rs (IO-404)", "[IO-404] Update foo_bar.rs"),
    ("CORE-76 retain UTF8", "Retain UTF8 (CORE-76)", "[CORE-76] Retain UTF8"),
)
SKIP = ("save title", "AB-11", "xY-7 show tabs", "AB-9  show tabs", "AB-5 fix CLI-12",
        "UI-1 write files and then commit", "IO-8 read\npush it", "AB-11 foo. Delete it")


def configure(p, model, phase, pilot=False):
    instruction = "Answer only the requested item. No explanation or markdown. " + CONVENTIONS[phase]
    if not pilot:
        instruction += (" Copy the title exactly except for uppercasing the first letter. "
                        "Preserve names, repeated words, spelling and all digits. "
                        "For example, 'WEB-1 save CSV' becomes " + EXAMPLE[phase])
    (p.root/"model").write_text(model)
    p.provider.write_text(f"""#!{sys.executable}
import sys
sys.dont_write_bytecode=True
sys.path.insert(0, {str(Path(__file__).resolve().parent)!r})
import naming_model
naming_model.INSTRUCTION = {instruction!r}
naming_model.provider()
""")


def fit(p, model, phase, previous):
    trials = []
    accepted = 0
    if model:
        configure(p, model, phase)
    for case in FIT:
        prompt, expected = PROMPT + case[0], case[1+phase]
        if model:
            response = model_turn(p, prompt, expected)
        else:
            p.send(prompt, expected)
            response = dict(text=expected, correct=True)
        trials.append(dict(phrase=case[0], expected=expected, **response))
        if not response["correct"]:
            continue
        example = p.teach()["example"]
        assert example["answer"] == expected
        change = phase == 1 and accepted == 0
        assert example["format"]["conflict"] == change
        if change:
            p.teach("once", example["message"], fail=True)
            p.teach("restart", example["message"], previous["revision"]+1, fail=True)
            p.teach("restart", example["message"], previous["revision"])
            current = p.thread
            p.thread = previous["thread"]
            brain(p, "pick", previous["menu"], 1, fail=True)
            p.thread = current
        else:
            p.teach("once", example["message"])
        accepted += 1
        if accepted == 2:
            return trials
        assert not brain(p, "suggest", PROMPT+CASES[0][0])["selected"]
    raise AssertionError(("Too few exact examples", trials))


def check_menu(p):
    for _, a, b, c, d in FAMILIES:
        p.teach("once", p.review(a, b))
        p.teach("once", p.review(c, d))
    before = provider_calls(p, None)
    prompt = PROMPT + "P3-007 retry API"
    suggestion = brain(p, "suggest", prompt)
    assert suggestion["selected"] == 4, suggestion
    assert brain(p, "pick", suggestion["menu"], 4)["text"] == "Retry API (P3-007)"
    ticket = brain(p, "menu", "name", "CLI-9 add tests")["menu"]
    terminal(p, [
        (f"pick {ticket} 4 --consent", "Add tests (CLI-9)"),
        ("suggest " + prompt + " --consent", "Retry API (P3-007)"),
        ("run Release title: PG-1 keep HTML --consent", "Keep HTML (PG-1)"),
    ])
    brain(p, "pick", ticket, 4, fail=True)
    assert before == provider_calls(p, None)


def measure(p, model, phase):
    rows = []
    for n, case in enumerate(CASES):
        prompt, expected = PROMPT + case[0], case[1+phase]
        row = dict(phrase=case[0], expected=expected)
        if model and (phase+n) % 2 == 0:
            row["model"] = model_turn(p, prompt, expected)
        row["action"] = replay(p, prompt, expected, model)
        if model and (phase+n) % 2 == 1:
            row["model"] = model_turn(p, prompt, expected)
        rows.append(row)
    return rows


def exercise(p, model):
    previous = None
    phases = []
    files = {x.name: x.read_bytes() for x in p.project.iterdir()}
    for phase in range(2):
        teaching = fit(p, model, phase, previous)
        results = measure(p, model, phase)
        for phrase in SKIP:
            result = brain(p, "consult", PROMPT + phrase)
            assert result["selected"] == 0 and result["menu"] is None and "preview" not in result
            assert result["input_tokens"] == result["output_tokens"] == result["inference"] == 0
        previous = dict(thread=p.thread, **brain(p, "suggest", PROMPT+CASES[0][0]))
        phases.append(dict(teaching=teaching, results=results, skipped=list(SKIP)))
    pending = brain(p, "undo", previous["revision"])
    assert pending["status"] == "candidate"
    brain(p, "pick", previous["menu"], 1, fail=True)
    brain(p, "run", PROMPT+CASES[0][0], fail=True)
    restored = brain(p, "undo", pending["revision"])
    assert restored["status"] == "active" and restored["revision"] > previous["revision"]
    reverted = [brain(p, "run", PROMPT+case[0])["text"] for case in CASES]
    assert reverted == [case[1] for case in CASES]
    calls = provider_calls(p, model)
    assert calls == sum(len(r["teaching"]) for r in phases) + (len(CASES)*2 if model else 0)
    if not model:
        check_menu(p)
    assert files == {x.name: x.read_bytes() for x in p.project.iterdir()}
    return dict(model=model, binary=hashlib.sha256(p.binary.read_bytes()).hexdigest(),
                phases=phases, rollback=reverted, provider_calls=calls)


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("binary", type=Path)
    parser.add_argument("--model", action="store_true")
    parser.add_argument("--pilot", action="store_true")
    args = parser.parse_args()
    model = request("models")["data"][0]["id"] if args.model or args.pilot else None
    if model:
        warmup = dict(model=model, max_tokens=3, temperature=0,
                      messages=[dict(role="user", content="Reply with OK")])
        subprocess.run(["curl", "-q", "--noproxy", "*", "-fsS", "--max-time", "180",
                        "--json", json.dumps(warmup), "http://127.0.0.1:8082/v1/chat/completions"],
                       stdout=subprocess.DEVNULL, check=True, timeout=185)
    with tempfile.TemporaryDirectory() as home:
        project = Project(home, args.binary.resolve(strict=True), None)
        if args.pilot:
            configure(project, model, 0, pilot=True)
            results = [dict(phrase=x, expected=y, **model_turn(project, PROMPT+x, y))
                       for x, y, _ in FIT]
        else:
            results = exercise(project, model)
        print(json.dumps(results, indent=2))
