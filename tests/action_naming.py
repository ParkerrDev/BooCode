"""Test project naming conventions with scripted replies and held-out phrases."""
import argparse
import hashlib
import json
from pathlib import Path
import sqlite3
import tempfile

from action_learning import Project, timed

# Explicit oracles, independent of the learner's string transformations.
FAMILIES = [
    ("branch", "Make a branch for `Fix Mobile Sync`", "fix/fix-mobile-sync",
     "Branch name: Fix Login", "fix/fix-login"),
    ("file", "Make a filename for `Weekly Report`", "`weekly_report.md`",
     "File name: Monthly Budget", "monthly_budget.md"),
    ("identifier", "Make an identifier for `Close Window`", "closeWindow",
     "Variable name: Reopen Tab", "reopenTab"),
]
HELD_OUT = [
    ("Git branch name: Add Caching", 1, "fix/add-caching"),
    ("please suggest a branch name for `Save Café 2`?", 1, "fix/save-café-2"),
    ("Generate a branch for `Fix_API.Retry`", 1, "fix/fix-api-retry"),
    ("Filename: First Draft", 2, "first_draft.md"),
    ("Suggest a file name for `Account-Settings 3`.", 2, "account_settings_3.md"),
    ("Give me a filename for `MÉXICO CITY`", 2, "méxico_city.md"),
    ("Identifier: Add Caching", 3, "addCaching"),
    ("Suggest a variable name for `GET_new.id`", 3, "getNewId"),
    ("Generate an identifier for `Load API 2`", 3, "loadApi2"),
]
SKIP = [
    "Create a new Git branch for me", "Rename a file to First Draft",
    "Use a filename like this", "Identifier: 2 Versions", "Branch name: ../test",
    "filename for `A` and `B`", "branch name for `Test Task` and push it",
    "Variable name: One\nTwo", "filename: 123", "Calculate the tax",
]


def brain(p, op, *args, fail=False):
    result = p.cli("brain", op, p.thread, *args, "--consent", fail=fail)
    return result if fail else json.loads(result)


def fit(p, samples):
    for family, prompt, reply, question, answer in FAMILIES:
        key = p.review(prompt, reply)
        assert p.teach()["example"]["format"]["revision"] == 0
        assert p.db("select count(*) from name_formats where action='name-"+family+"'") == 0
        state = timed(lambda: p.teach("until-ready", key), samples["approve_ms"])
        assert state["learning"] == "name-"+family and state["remaining"] == 8
        assert brain(p, "suggest", question)["selected"] == 0
        timed(lambda: p.send(question, answer), samples["teach_ms"])
        assert not p.teach()["learning"]
    assert p.db("select count(*) from name_formats") == 6
    assert (p.root/"calls").read_text().splitlines() == ["call"] * 6


def score(p, samples):
    for prompt, number, expected in HELD_OUT:
        hit = timed(lambda: brain(p, "suggest", prompt), samples["selection_ms"])
        assert hit["selected"] == number and hit["preview"] == expected, (prompt, hit)
        assert hit["inference"] == hit["input_tokens"] == hit["output_tokens"] == 0
        result = timed(lambda: brain(p, "pick", hit["menu"], number), samples["pick_ms"])
        direct = timed(lambda: brain(p, "run", prompt), samples["dispatch_ms"])
        for reply in (result, direct):
            assert reply["text"] == expected and reply["revision"] == hit["revision"]
            assert reply["tokens"] == reply["inference"] == 0 and reply["examples"] == 2
        samples["program_ns"].append(direct["program_ns"])
    for prompt in SKIP:
        reply = brain(p, "suggest", prompt)
        assert reply["selected"] == 0 and not reply["menu"] and "preview" not in reply, reply
    assert (p.root/"calls").read_text().splitlines() == ["call"] * 6
    assert len(json.loads(p.cli("messages", p.thread))) == 12


def menus(p):
    items = brain(p, "actions")["actions"]
    assert len(items) == 3 and all(i["status"] == "active" and i["format"] for i in items)
    assert len(brain(p, "history")["history"]) == 6
    ticket = brain(p, "menu", "name", "Quiet", "Mode")["menu"]
    assert brain(p, "pick", ticket, 0)["skipped"]
    brain(p, "pick", ticket, 1, fail=True)
    ticket = brain(p, "menu", "name", "Quiet Mode")["menu"]
    assert brain(p, "pick", ticket, 2)["text"] == "quiet_mode.md"
    brain(p, "pick", ticket, 3, fail=True)
    prompt = "Branch name: Fix Audio"
    ticket = brain(p, "suggest", prompt)["menu"]
    brain(p, "pick", ticket, 2, fail=True)
    ticket = brain(p, "suggest", prompt)["menu"]
    with sqlite3.connect(p.root/"state/state.db") as db:
        db.execute("update brain_menus set created=unixepoch()-301")
    brain(p, "pick", ticket, 1, fail=True)
    p.cli("brain", "run", p.thread, prompt, fail=True)
    assert (p.root/"calls").read_text().splitlines() == ["call"] * 6


def correct(p):
    question = "branch name: Try Again"
    first = p.review("branch name: Try Once", "feat/try-once")
    proposal = p.teach()["example"]["format"]
    old = proposal["revision"]
    assert proposal["conflict"] and brain(p, "run", question)["text"] == "fix/try-again"
    p.teach("once", first, fail=True)
    p.teach("restart", first, old+1, fail=True)
    ticket = brain(p, "suggest", question)["menu"]
    p.teach("restart", first, old)
    brain(p, "pick", ticket, 1, fail=True)
    brain(p, "run", question, fail=True)
    brain(p, "undo", old, fail=True)
    second = p.review("branch name: New Audio", "feat/new-audio")
    p.teach("once", second)
    result = brain(p, "run", question)
    assert result["text"] == "feat/try-again"
    assert brain(p, "inspect", result["revision"])["body"]["program"]["prefix"] == "feat/"
    prior = brain(p, "undo", result["revision"])
    assert prior["status"] == "candidate"
    restored = brain(p, "undo", prior["revision"])
    assert restored["revision"] > prior["revision"] and restored["status"] == "active"
    assert brain(p, "run", question)["text"] == "fix/try-again"
    assert brain(p, "run", "filename: Try Again")["text"] == "try_again.md"


def grants(p):
    first = p.review("filename: One", "one.md")
    p.teach("once", first, env={"PBRAIN_RECORD": "off"}, fail=True)
    p.teach("until-ready", first)
    p.teach("once", first, fail=True)
    p.send("filename: Two", "two.md")
    p.send("filename: TWO", "two.md")
    assert p.teach()["remaining"] == 6 and p.db("select count(*) from name_formats") == 2
    p.send("filename: Bad Rule", "bad-rule.txt")
    state = p.teach()
    assert state["stopped"] and state["example"]["format"]["conflict"], state
    assert p.db("select count(*) from name_formats") == 2
    p.teach("until-ready", p.review("filename: Three", "three.md"))
    original = p.thread
    p.thread = p.cli("new", "1", "Demo").strip()
    p.teach("once", p.review("filename: Four Five", "four_five.md"))
    p.thread = original
    p.send("filename: Six Seven", "six_seven.md")
    assert p.teach()["stopped"] and p.db("select count(*) from name_formats") == 4
    assert brain(p, "run", "filename: Home Page")["text"] == "home_page.md"
    for question, reply in [("filename: First Page", "first_page.md is good"),
                            ("Rewrite this file", "rewrite_this_file.md")]:
        p.send(question, reply)
        assert not p.teach()["example"]


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("binary", type=Path)
    parser.add_argument("--engine", type=Path)
    parser.add_argument("--trials", type=int, default=1, choices=range(1, 51))
    args = parser.parse_args()
    binary = args.binary.resolve(strict=True)
    engine = args.engine.resolve(strict=True) if args.engine else None
    with tempfile.TemporaryDirectory() as root:
        grants(Project(root, binary, engine))
    samples = {key: [] for key in ("approve_ms", "teach_ms", "selection_ms", "pick_ms",
                                   "dispatch_ms", "program_ns")}
    for index in range(args.trials):
        with tempfile.TemporaryDirectory() as root:
            p = Project(root, binary, engine)
            before = sorted((file.name, file.read_bytes()) for file in p.project.iterdir())
            fit(p, samples)
            score(p, samples)
            if index == 0:
                menus(p)
                correct(p)
            assert before == sorted((file.name, file.read_bytes()) for file in p.project.iterdir())
    print(json.dumps(dict(binary=hashlib.sha256(binary.read_bytes()).hexdigest(),
                         projects=args.trials, positive=len(HELD_OUT), negative=len(SKIP),
                         provider_calls_per_fit=6, provider_calls_per_reuse=0, samples=samples)))


if __name__ == "__main__":
    main()
