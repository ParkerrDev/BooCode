"""Replay the fourth skill trial's conflicting duration proposal in private projects."""
import hashlib
import json
from pathlib import Path
import sys
import tempfile

from naming_model import request
from project_skills import ROOT, program, setup, teach
from skill_transfer import SUITES


RECORD = ROOT/"website/skill-transfer-fourth.json"
INSTRUCTION = "Answer only the requested item. No explanation or markdown."


def digest(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def replay(home, prior, proposal):
    # Return both recorded proposals. Only the rebuild uses a live local model.
    (home/"fixtures").write_text(json.dumps([prior, proposal]))
    program(home/"curl", f"""import sys, json
from pathlib import Path
sys.dont_write_bytecode = True
sys.path.insert(0, {str(ROOT/'tests')!r})
from naming_model import request
root = Path(__file__).parent
if sys.argv[-1].endswith('/models'):
    print(json.dumps(request('models')))
else:
    assert sys.argv[-1] == 'http://127.0.0.1:8082/v1/chat/completions'
    body = json.load(sys.stdin)
    sample = json.loads(body['messages'][1]['content'])
    log = root/'inputs'
    count = len(log.read_text().splitlines()) if log.exists() else 0
    with log.open('a') as out:
        print(json.dumps(sample), file=out)
    if count == 2:
        assert sample['existing'] is None
        print(json.dumps(request('chat/completions', body)))
    else:
        assert count < 2
        row = json.loads((root/'fixtures').read_text())[count]
        proposal = json.dumps(dict(name=row['name'],content=row['content']))
        print(json.dumps(dict(choices=[dict(message=dict(content=proposal))])))
""")


def answer(model, draft):
    response = request("chat/completions", dict(
        model=model, max_tokens=64, temperature=0, stream=False,
        chat_template_kwargs=dict(enable_thinking=False),
        messages=[dict(role="system", content=INSTRUCTION), dict(role="user", content=draft)]))
    return response["choices"][0]["message"]["content"].strip()


def exercise(home, binary, data, revised):
    [case] = [r for r in data["runs"] if r["project"] == "durations"]
    [(_, question, guidance, cases)] = [v for v in SUITES if v[0] == case["project"]]
    before, stale = [p["skill"] for p in case["phases"]]
    assert stale["content"].startswith(before["content"]+" ")
    project = setup(home, binary)
    replay(home, before, stale)
    name = before["name"]
    for i in range(2):
        reply = teach(project, guidance[i]+"\n\n"+question+cases[i][0], cases[i][i+1])
        args = () if i == 0 else (name, active["revision"])
        pending = project.brain("skill", "propose", reply, *args)["pending"]
        if i:
            assert pending["change"]["previous"] == active
            assert project.brain("skill", "status")["active"] == [active]
            old = active
        [active] = project.brain("skill", "approve", pending["ticket"])["active"]
    samples = [json.loads(line) for line in (home/"inputs").read_text().splitlines()]
    assert len(samples) == (3 if revised else 2)
    assert samples[1]["existing"] == old and old["content"] == before["content"]
    if revised:
        assert samples[2] == dict(samples[1], existing=None)
    else:
        assert active["content"] == stale["content"]
    revision = active["revision"]
    saved = project.brain("skill", "use", name, revision)["draft"]
    inputs = [(question+item, expected) for item, _, expected in cases[2:]]
    replies = [dict(prompt=text, expected=expected, answer=answer(data["model"], saved+text))
               for text, expected in inputs]
    assert project.brain("skill", "undo", name, revision)["active"] == [old]
    assert len(json.loads(project.cli("messages", project.tid))) == 4
    assert (project.root/"calls").read_text().splitlines() == ["provider"]*2
    return dict(binary=digest(binary), calls=pending["change"]["calls"], approved=active,
                restored=True, replies=replies, correct=sum(t["expected"] == t["answer"] for t in replies))


if __name__ == "__main__":
    if not __debug__ or len(sys.argv) != 4:
        raise SystemExit("Supply the prior CLI, revised CLI and an unused JSON path")
    previous, current, dest = map(Path, sys.argv[1:])
    source = json.loads(RECORD.read_bytes())
    assert source["model"] == request("models")["data"][0]["id"]
    results = dict(source=digest(RECORD), model=source["model"])
    for label, app in (("before", previous), ("release", current)):
        with tempfile.TemporaryDirectory() as folder:
            results[label] = exercise(Path(folder), app.resolve(strict=True), source, label == "release")
            print(label, results[label]["correct"], "of 3 correct after approval")
    with dest.open("x") as out:
        print(json.dumps(results, indent=2), file=out)
