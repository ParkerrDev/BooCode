"""The list an agent keeps with its own tool shows as the thread's tasks while it works.
The scripted Claude and Codex run offline."""
import json
import os
from pathlib import Path
import sqlite3
import subprocess
import sys
import tempfile

# What the store holds at a moment of the turn, as another window would read it.
SEEN = '''
import json, os, sqlite3, sys
def seen():
    db = sqlite3.connect("file:"+os.environ["PBRAINCODE_HOME"]+"/state.db?mode=ro", uri=True)
    rows = db.execute("SELECT title,state FROM tasks WHERE away=0 ORDER BY place").fetchall()
    with open(os.environ["HOME"]+"/seen", "a") as log:
        print(json.dumps(rows), file=log)
def send(**message):
    print(json.dumps(message), flush=True)
'''

CLAUDE = SEEN + '''
assert os.environ["CLAUDE_CODE_ENABLE_TODO_TOOLS"] == "1"
prompt = sys.stdin.read()
assert "<task-list>" in prompt and "your own to-do" in prompt, prompt
def call(n, name, **given):
    send(type="assistant", message=dict(content=[dict(type="tool_use", id=n, name=name, input=given)]))
def answer(n, **result):
    send(type="user", message=dict(content=[dict(type="tool_result", tool_use_id=n, content="ok")]),
         tool_use_result=result)
for n, title in (("1", "Read the parser"), ("2", "Fix the bug")):
    call("make"+n, "TaskCreate", subject=title, description="x")
    answer("make"+n, task=dict(id=n, subject=title))
call("a", "TaskUpdate", taskId="1", status="in_progress")
answer("a", success=True)
call("run", "Bash", command="true")
answer("run", exitCode=0)
import time
time.sleep(0.4)
seen()
for n in "12":
    call("done"+n, "TaskUpdate", taskId=n, status="completed")
    answer("done"+n, success=True)
send(type="result", subtype="success", is_error=False, result="Fixed")
'''

CODEX = SEEN + '''
if sys.argv[1:2] != ["app-server"]:
    sys.exit()
tried = 0
for line in sys.stdin:
    ask = json.loads(line)
    n, method, given = ask.get("id"), ask.get("method"), ask.get("params") or {}
    if method == "thread/start":
        config = given.get("config") or {}
        tried += 1
        if tried == 1:
            assert config["tools.update_plan.enabled"] is True, config
            send(id=n, error=dict(code=-32600, message="unknown setting"))
            continue
        assert "tools.update_plan.enabled" not in config, config
        send(id=n, result=dict(thread=dict(id="t"), model="m"))
    elif method == "turn/start":
        send(id=n, result=dict(turn=dict(id="u")))
        about = dict(threadId="t", turnId="u")
        plan = [dict(step="Measure", status="inProgress"), dict(step="Report", status="pending")]
        send(method="turn/plan/updated", params=dict(about, plan=plan))
        import time
        time.sleep(0.4)
        seen()
        text = dict(type="agentMessage", id="m", text="Which one do you want?")
        send(method="item/completed", params=dict(about, item=text))
        send(method="turn/completed", params=dict(threadId="t", turn=dict(id="u", status="completed")))
    elif n is not None:
        send(id=n, result={}) if method == "initialize" else send(id=n, error=dict(code=1, message="no"))
'''


def exercise(app, root):
    project = root/"project"
    project.mkdir()
    data = root/"data"
    env = dict(os.environ, HOME=str(root), TASTO_HOME=str(data), PBRAINCODE_HOME=str(data),
               OMARCHYCODE_HOME=str(data), PATH=f"{root}:/usr/bin:/bin")
    for name, script in (("claude", CLAUDE), ("codex", CODEX)):
        (root/name).write_text(f"#!{sys.executable}\n" + script)
        (root/name).chmod(0o700)

    def run(*args):
        proc = subprocess.run([app, *map(str, args)], cwd=project, env=env, capture_output=True,
                              text=True, timeout=20)
        assert proc.returncode == 0, (args, proc.stderr)
        return proc

    def rows(sql):
        return sqlite3.connect(f"file:{data}/state.db?mode=ro", uri=True).execute(sql).fetchall()

    run("project", "Demo", project)
    thread = json.loads(run("new", 1, "Claude").stdout)
    work = run("send", thread, "Fix the parser").stderr
    assert "TaskCreate" not in work and "TaskUpdate" not in work, work
    first = json.loads((root/"seen").read_text().splitlines()[-1])
    assert first == [["Read the parser", "doing"], ["Fix the bug", "todo"]], first
    assert rows("SELECT DISTINCT state FROM tasks") == [("done",)]
    assert rows("SELECT count(*) FROM task_runs WHERE due IS NOT NULL") == [(0,)]

    other = json.loads(run("new", 1, "Codex").stdout)
    run("send", other, "Measure it")
    second = json.loads((root/"seen").read_text().splitlines()[-1])
    assert second[-2:] == [["Measure", "doing"], ["Report", "todo"]], second
    # It asked something, so the list waits for the person.
    assert rows("SELECT count(*) FROM task_runs WHERE due IS NOT NULL") == [(0,)]


if __name__ == "__main__":
    with tempfile.TemporaryDirectory() as folder:
        exercise(Path(sys.argv[1]).resolve(), Path(folder).resolve())
    print("An agent's own list shows while it works.")
