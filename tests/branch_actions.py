"""Exercise real CLI approval, change of convention, stale choices and recovery.

Default runs offline with fixed provider replies. Pass --model for the loopback
model comparison. The provider only sees a clean thread and the current convention.
"""
import argparse
import hashlib
import json
from pathlib import Path
import subprocess
import sys
import tempfile
import time

from action_learning import Project
from action_naming import brain
from branch_workload import CASES, FIT, INSTRUCTIONS, SKIP
from naming_model import elapsed, model_turn, request


def ask(phrase):
    return "Branch name: " + phrase


def configure(p, model, phase):
    (p.root/"model").write_text(model)
    p.provider.write_text(f"""#!{sys.executable}
import subprocess
import sys
sys.dont_write_bytecode=True
sys.path.insert(0, {str(Path(__file__).resolve().parent)!r})
import naming_model
naming_model.INSTRUCTION = {INSTRUCTIONS[phase]!r}
naming_model.provider()
""")


def provider_calls(p, model):
    path = p.root/("reports" if model else "calls")
    return len(path.read_text().splitlines()) if path.exists() else 0


def fit(p, model, phase, prior):
    trials = []
    accepted = 0
    if model:
        configure(p, model, phase)
    for phrase, expected in FIT[phase]:
        prompt = ask(phrase)
        if model:
            response = model_turn(p, prompt, expected)
        else:
            text = f"**{expected}**" if not accepted else f"`{expected}`"
            p.send(prompt, text)
            response = dict(text=text, correct=False)
        example = p.teach()["example"]
        eligible = response["text"] in (expected, f"`{expected}`", f"**{expected}**", f"**`{expected}`**")
        assert eligible == (example is not None and example["answer"] == expected), (response, example)
        trials.append(dict(phrase=phrase, expected=expected, accepted=eligible, **response))
        if not eligible:
            continue
        change = phase == 1 and accepted == 0
        assert example["format"]["conflict"] == change
        message = example["message"]
        if change:
            assert example["format"]["revision"] == prior["revision"]
            p.teach("once", message, fail=True)
            p.teach("restart", message, prior["revision"]+1, fail=True)
            assert brain(p, "run", ask(CASES[0][0]))["text"] == CASES[0][1]
            p.teach("restart", message, prior["revision"])
            current = p.thread
            p.thread = prior["thread"]
            brain(p, "pick", prior["menu"], 1, fail=True)
            p.thread = current
        else:
            p.teach("once", message)
        accepted += 1
        if accepted == 2:
            return trials
        assert brain(p, "suggest", ask(CASES[0][0]))["selected"] == 0
    raise AssertionError(("Too few exact examples to teach", trials))


def replay(p, prompt, expected, model):
    before = provider_calls(p, model)
    start = time.perf_counter_ns()
    preview = brain(p, "suggest", prompt)
    preview_ms = elapsed(start)
    assert preview["selected"] == 1 and preview["preview"] == expected, preview
    assert preview["input_tokens"] == preview["output_tokens"] == preview["inference"] == 0
    chosen = brain(p, "pick", preview["menu"], 1)
    reviewed_ms = elapsed(start)
    start = time.perf_counter_ns()
    direct = brain(p, "run", prompt)
    ms = elapsed(start)
    for result in (chosen, direct):
        assert result["text"] == expected and result["tokens"] == result["inference"] == 0
        assert result["revision"] == preview["revision"]
    calls = provider_calls(p, model) - before
    assert calls == 0
    return dict(text=direct["text"], ms=ms, program_ns=direct["program_ns"],
                revision=direct["revision"], calls=calls, tokens=direct["tokens"],
                preview_ms=preview_ms, reviewed_ms=reviewed_ms)


def abstain(p, model):
    before = provider_calls(p, model)
    skips = []
    for phrase in SKIP:
        result = brain(p, "consult", ask(phrase))
        assert result["selected"] == 0 and result["menu"] is None and "preview" not in result, result
        assert result["input_tokens"] == result["output_tokens"] == result["inference"] == 0
        skips.append(dict(phrase=phrase, selected=result["selected"], inference=result["inference"]))
    assert provider_calls(p, model) == before
    return skips


def exercise(p, model):
    phases = []
    prior = None
    files = {x.name: x.read_bytes() for x in p.project.iterdir()}
    for phase in range(2):
        teaching = fit(p, model, phase, prior)
        results = []
        for index, case in enumerate(CASES):
            phrase, expected = case[0], case[phase+1]
            row = dict(phrase=phrase, expected=expected)
            order = ["model", "action"] if model else ["action"]
            if (phase+index) % 2:
                order.reverse()
            for method in order:
                row[method] = (model_turn(p, ask(phrase), expected) if method == "model"
                               else replay(p, ask(phrase), expected, model))
            results.append(row)
        prior = dict(thread=p.thread, **brain(p, "suggest", ask(CASES[0][0])))
        phases.append(dict(teaching=teaching, results=results, skipped=abstain(p, model)))
    before = provider_calls(p, model)
    pending = brain(p, "undo", prior["revision"])
    assert pending["status"] == "candidate"
    brain(p, "pick", prior["menu"], 1, fail=True)
    brain(p, "run", ask(CASES[0][0]), fail=True)
    restored = brain(p, "undo", pending["revision"])
    assert restored["status"] == "active" and restored["revision"] > prior["revision"]
    rolled_back = [brain(p, "run", ask(case[0]))["text"] for case in CASES]
    assert rolled_back == [case[1] for case in CASES]
    assert before == provider_calls(p, model) == sum(len(r["teaching"]) for r in phases) + (
        len(CASES)*2 if model else 0)
    assert files == {x.name: x.read_bytes() for x in p.project.iterdir()}
    return dict(model=model, binary=hashlib.sha256(p.binary.read_bytes()).hexdigest(),
                phases=phases, rollback=rolled_back, provider_calls=before)


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("binary", type=Path)
    parser.add_argument("--model", action="store_true")
    args = parser.parse_args()
    model = request("models")["data"][0]["id"] if args.model else None
    if model:
        # Loading the weights on a cold host can take longer than a timed turn.
        warmup = dict(model=model, max_tokens=3, temperature=0,
                      messages=[dict(role="user", content="Reply with OK")])
        subprocess.run(["curl", "-q", "--noproxy", "*", "-fsS", "--max-time", "180",
                        "--json", json.dumps(warmup), "http://127.0.0.1:8082/v1/chat/completions"],
                       stdout=subprocess.DEVNULL, check=True, timeout=185)
    with tempfile.TemporaryDirectory() as folder:
        p = Project(folder, args.binary.resolve(strict=True), None)
        print(json.dumps(exercise(p, model), indent=2))


if __name__ == "__main__":
    main()
