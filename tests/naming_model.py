"""Compare the installed CLI's direct, reviewed and local-model naming paths."""
import hashlib
import json
from pathlib import Path
import shutil
import sys
import tempfile
import time
import urllib.request

from action_learning import Project
from action_naming import brain, FAMILIES, HELD_OUT, SKIP


INSTRUCTION = """Output only the requested name. The project uses these conventions.
Branch name = fix/ followed by lowercase words separated with hyphens.
Filename = lowercase words separated with underscores, followed by .md.
Identifier = lower camel case. Treat spaces, periods, hyphens and underscores as
word breaks. Retain numbers and accents. Normalize all acronyms like other words."""


def request(path, body=None):
    call = urllib.request.Request("http://127.0.0.1:8082/v1/"+path,
                                  headers={"Content-Type":"application/json"},
                                  data=None if body is None else json.dumps(body).encode())
    with urllib.request.build_opener(urllib.request.ProxyHandler({})).open(call, timeout=15) as r:
        return json.loads(r.read(1024*1024))


def provider():
    folder = Path.home()
    text = sys.stdin.read().strip()
    model = (folder/"model").read_text()
    reply = request("chat/completions", {
        "model": model, "max_tokens": 64, "temperature": 0, "stream": False,
        "chat_template_kwargs":{"enable_thinking":False},
        "messages":[{"role":"system","content":INSTRUCTION},{"role":"user","content":text}]
    })
    name = reply["choices"][0]["message"]["content"].strip()
    usage = reply["usage"]
    log = dict(prompt=text, text=name, input_tokens=usage["prompt_tokens"],
               output_tokens=usage["completion_tokens"])
    with (folder/"reports").open("a") as file:
        print(json.dumps(log), file=file)
    print(name)


def elapsed(start):
    return round((time.perf_counter_ns()-start)/1e6, 3)


def model_turn(p, prompt, expected):
    p.thread = p.cli("new", "1", "Demo").strip()
    start = time.perf_counter_ns()
    p.cli("send", p.thread, prompt)
    ms = elapsed(start)
    report = json.loads((p.root/"reports").read_text().splitlines()[-1])
    assert report.pop("prompt") == prompt
    return dict(**report, correct=report["text"] == expected, ms=ms)


def train(p):
    trials = []
    extra = {
        "branch": [("Branch name: Mobile View", "fix/mobile-view"),
                   ("Branch name: New Dashboard", "fix/new-dashboard")],
        "file": [("Filename: Daily Notes", "daily_notes.md"),
                 ("Filename: October Notes", "october_notes.md")],
        "identifier": [("Identifier: Show Sidebar", "showSidebar"),
                       ("Identifier: Edit Profile", "editProfile")],
    }
    for family, first, expected, second, answer in FAMILIES:
        accepted = 0
        for prompt, result in [(first, expected.strip("`")), (second, answer), *extra[family]]:
            response = model_turn(p, prompt, result)
            trials.append(dict(prompt=prompt, expected=result, **response))
            if response["correct"]:
                key = p.teach()["example"]["message"]
                p.teach("once", key)
                accepted += 1
            if accepted == 2:
                break
        assert accepted == 2, trials
    return trials


def local(p, prompt, number, expected, method):
    start = time.perf_counter_ns()
    if method == "direct":
        result = brain(p, "run", prompt)
        assert result["text"] == expected and result["inference"] == result["tokens"] == 0
        return dict(correct=True, ms=elapsed(start), program_ns=result["program_ns"])
    selection = brain(p, method, prompt)
    select_ms = elapsed(start)
    assert selection["selected"] in (0, number)
    matched = selection["selected"] == number
    if matched:
        result = brain(p, "pick", selection["menu"], number)
        assert result["text"] == selection["preview"] == expected
        assert result["inference"] == result["tokens"] == 0
    return dict(correct=matched, ms=elapsed(start), selection_ms=select_ms,
                input_tokens=selection["input_tokens"], output_tokens=selection["output_tokens"])


def compare(p, model):
    (p.root/"model").write_text(model)
    (p.root/"curl").symlink_to(Path(shutil.which("curl")).resolve(strict=True))
    p.provider.write_text(f"""#!{sys.executable}
import sys
sys.dont_write_bytecode=True
sys.path.insert(0, {str(Path(__file__).resolve().parent)!r})
from naming_model import provider
provider()
""")
    records = train(p)
    results = []
    for i, (prompt, number, expected) in enumerate(HELD_OUT):
        row = dict(prompt=prompt, expected=expected)
        order = ["model", "direct", "suggest", "consult"]
        for method in order[i%4:]+order[:i%4]:
            row[method] = (model_turn(p,prompt,expected) if method == "model"
                           else local(p,prompt,number,expected,method))
        results.append(row)
    for prompt in SKIP:
        assert brain(p, "consult", prompt)["inference"] == 0
    assert len((p.root/"reports").read_text().splitlines()) == len(records)+len(results)
    return dict(model=model, binary=hashlib.sha256(p.binary.read_bytes()).hexdigest(),
                teaching=records, comparison=results, unsupported_without_model=len(SKIP))


if __name__ == "__main__":
    model_id = request("models")["data"][0]["id"]
    with tempfile.TemporaryDirectory() as root:
        p = Project(root, Path(sys.argv[1]).resolve(strict=True), None)
        print(json.dumps(compare(p, model_id), indent=2))
