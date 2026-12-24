"""Deliver a pull request update to Claude exactly once: through its tool hook during a turn,
or with the next turn when Claude ends before reading it. The scripted Claude and gh run offline."""
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile

GH = '''
import json, sys
from pathlib import Path
root = Path.home()
if sys.argv[1:6] == ["api", "--hostname", "github.com", "--method", "GET"]:
    print(json.dumps([dict(number=7, title="PR", detail="", status="open", head="a"*40)]))
    sys.exit()
assert sys.argv[1:] == ["api", "graphql", "--hostname", "github.com", "--input", "-"]
json.load(sys.stdin)
print((root/"reply").read_text())
'''

# Claude's stream-json protocol as P3 Code drives it. The case file decides whether a pull request
# update arrives during the turn and whether Claude reads the hook's context before it finishes.
CLAUDE = '''
import json, os, subprocess, sys
from pathlib import Path
root = Path.home()
case = (root/"case").read_text()

def send(**message):
    print(json.dumps(message), flush=True)

def read():
    return json.loads(sys.stdin.readline())

setup = read()
assert setup["request"]["subtype"] == "initialize", setup
assert setup["request"]["hooks"]["PostToolBatch"][0]["hookCallbackIds"] == ["p3-github"], setup
send(type="control_response", response=dict(subtype="success", request_id=setup["request_id"]))
prompt = read()
with (root/"prompts").open("a") as log:
    print(json.dumps(prompt["message"]["content"]), file=log)
send(type="system", subtype="init", session_id="main")
if case != "quiet":
    subprocess.run([os.environ["P3_TEST_APP"], "github", "check-watches"], check=True, capture_output=True)
send(type="control_request", request_id="batch", request=dict(subtype="hook_callback", callback_id="p3-github",
     input=dict(hook_event_name="PostToolBatch", session_id="main", tool_calls=[dict(name="Bash")])))
reply = read()
assert reply["response"]["request_id"] == "batch", reply
with (root/"hooks").open("a") as log:
    print(json.dumps(reply["response"]["response"]), file=log)
if case == "read":
    send(type="stream_event", session_id="main", parent_tool_use_id=None,
         event=dict(type="message_start", message=dict(usage=dict(input_tokens=1))))
send(type="stream_event", event=dict(delta=dict(type="text_delta", text="Done")))
send(type="result", subtype="success", is_error=False, result="Done")
'''


def page(*rows):
    return dict(totalCount=len(rows), nodes=rows)


def exercise(app, root):
    project = root/"project"
    project.mkdir()
    data = root/"data"
    env = dict(os.environ, HOME=str(root), TASTO_HOME=str(data), PBRAINCODE_HOME=str(data),
               OMARCHYCODE_HOME=str(data), PATH=f"{root}:/usr/bin:/bin", P3_TEST_APP=str(app))
    for name, script in (("gh", GH), ("claude", CLAUDE)):
        (root/name).write_text(f"#!{sys.executable}\n" + script)
        (root/name).chmod(0o700)
    url = "https://github.com/demo/repo/pull/7"

    def cli(*args):
        proc = subprocess.run([app, *map(str, args)], cwd=project, env=env, capture_output=True,
                              text=True, timeout=20)
        assert proc.returncode == 0, (args, proc.stderr)
        return json.loads(proc.stdout or "null")

    commit = dict(oid="a"*40, statusCheckRollup=dict(contexts=page()))
    pr = dict(number=7, title="Fix", state="OPEN", isDraft=False, headRefOid=commit["oid"],
              mergeable="MERGEABLE", mergeQueueEntry=None, comments=page(), reviews=page(),
              reviewThreads=page(), commits={"nodes": [dict(commit=commit)]})

    def publish(**change):
        pr.update(change)
        repo = dict(nameWithOwner="demo/repo", pullRequest=pr)
        (root/"reply").write_text(json.dumps(dict(data=dict(repository=repo, viewer=dict(id="owner")))))

    def turn(case, text):
        (root/"case").write_text(case)
        proc = subprocess.run([app, "send", str(thread), text], cwd=project, env=env, capture_output=True,
                              text=True, timeout=20)
        assert proc.returncode == 0, proc.stderr
        prompt = json.loads((root/"prompts").read_text().splitlines()[-1])
        for note in ("<task-list>", "<around-you>", "<extension "):
            prompt = prompt.split("\n\n" + note)[0]
        hook = json.loads((root/"hooks").read_text().splitlines()[-1])
        context = hook.get("hookSpecificOutput", {}).get("additionalContext", "")
        return prompt, context, [u["delivered"] for u in cli("github", "updates", thread)]

    cli("project", "Demo", project)
    thread = cli("new", 1, "Claude")
    cli("github", "link", thread, url)
    publish()
    cli("github", "watch", thread, url)

    publish(mergeable="CONFLICTING")
    prompt, context, delivered = turn("unread", "first")
    assert "conflict" in context and url in context, context
    assert delivered == [False], "Claude ended before reading the hook's context"
    prompt, context, delivered = turn("quiet", "second")
    assert prompt.count("Merge conflict") == 1 and prompt.endswith("Current request:\nsecond"), prompt
    assert context == "" and delivered == [True], "the next turn carries it once"
    prompt, context, delivered = turn("quiet", "third")
    assert "Merge conflict" not in prompt and context == "", prompt

    review = dict(id="approval", updatedAt="2", viewerDidAuthor=False, state="APPROVED")
    publish(reviews=page(review))
    prompt, context, delivered = turn("read", "fourth")
    assert "Merge conflict" not in prompt and "reviews" in context, context
    assert delivered == [True, True], "reading the context during the turn delivers it"
    prompt, context, delivered = turn("quiet", "fifth")
    assert "reviews" not in prompt and context == "", "a delivered update is not sent again"
    print("PASS Claude pull request updates: hook delivery, next-turn fallback and a single delivery")


with tempfile.TemporaryDirectory() as folder:
    exercise(Path(sys.argv[1]).resolve(strict=True), Path(folder))
