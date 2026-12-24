"""Record the first request's context and the turn's reported usage per reply and switch Codex and Claude between their own and P3 Code's lean launch."""
import json
from pathlib import Path
import sqlite3
import subprocess
import sys
import tempfile

CODEX = '''
import json, sys
from pathlib import Path
root = Path.home()

def send(**msg):
    print(json.dumps(msg), flush=True)

def usage(n):
    last = dict(inputTokens=n, cachedInputTokens=n // 2, outputTokens=9, reasoningOutputTokens=0, totalTokens=n + 9)
    send(method="thread/tokenUsage/updated", params=dict(threadId="native", turnId="turn",
         tokenUsage=dict(last=last, total=last, modelContextWindow=400000)))

assert sys.argv[1] == "app-server"
assert all(a == "-c" or a.startswith(("mcp_servers.boocode.", "hooks.", "features.hooks=")) for a in sys.argv[2:])
for line in sys.stdin:
    request = json.loads(line)
    if request["method"] == "initialized":
        continue
    if request["method"] == "thread/start":
        with (root / "codex-starts").open("a") as f:
            print(json.dumps(request["params"].get("config")), file=f)
    if request["method"] != "turn/start":
        send(id=request["id"], result=dict(thread=dict(id="native")))
        continue
    send(id=request["id"], result=dict(turn=dict(id="turn")))
    usage(18432)
    usage(26000)
    send(method="item/completed", params=dict(threadId="native", turnId="turn",
         item=dict(type="agentMessage", text="Done")))
    send(method="turn/completed", params=dict(threadId="native", turn=dict(id="turn", status="completed")))
    break
'''

CLAUDE = '''
import json, sys
from pathlib import Path
with (Path.home() / "claude-args").open("a") as f:
    print(json.dumps(sys.argv[1:]), file=f)
sys.stdin.read()

def send(**msg):
    print(json.dumps(msg), flush=True)

for fresh in (12, 40):
    usage = dict(input_tokens=fresh, cache_creation_input_tokens=3000, cache_read_input_tokens=9000, output_tokens=1)
    send(type="stream_event", event=dict(type="message_start", message=dict(usage=usage)))
send(type="stream_event", event=dict(delta=dict(type="text_delta", text="Done")))
spent = dict(inputTokens=40, outputTokens=7, cacheReadInputTokens=9000, cacheCreationInputTokens=3000, costUSD=0.02)
send(type="result", subtype="success", is_error=False, result="Done", total_cost_usd=0.02,
     usage=dict(input_tokens=40, cache_read_input_tokens=9000, cache_creation_input_tokens=3000, output_tokens=7),
     modelUsage={"claude-test": spent})
'''


def exercise(root, app):
    project = root / "project"
    project.mkdir()
    data = root / "data"
    for name, stub in [("codex", CODEX), ("claude", CLAUDE)]:
        (root / name).write_text(f"#!{sys.executable}\n" + stub)
        (root / name).chmod(0o700)
    env = dict(HOME=str(root), PATH=f"{root}:/usr/bin:/bin", OMARCHYCODE_HOME=str(data))

    def cli(*args):
        child = subprocess.run([app, *map(str, args)], cwd=project, env=env, capture_output=True,
                               text=True, timeout=20)
        assert child.returncode == 0, (args, child.stderr)
        return child.stdout

    def last_context(db, thread):
        return db.execute("""SELECT c.tokens, c.lean FROM reply_context c JOIN messages m ON m.id=c.message
            WHERE m.thread=? ORDER BY c.message DESC LIMIT 1""", (thread,)).fetchone()

    cli("project", "Demo", project)
    assert json.loads(cli("harness")) == {"claude": False, "codex": False}
    codex = json.loads(cli("new", 1, "Codex"))
    claude = json.loads(cli("new", 1, "Claude"))
    with sqlite3.connect(data / "state.db") as db:
        for lean in (False, True):
            cli("harness", "codex", "lean" if lean else "default")
            cli("harness", "claude", "lean" if lean else "default")
            cli("send", codex, "hello")
            assert last_context(db, codex) == (18432, int(lean)), last_context(db, codex)
            cli("send", claude, "hello")
            assert last_context(db, claude) == (12012, int(lean)), last_context(db, claude)
        usage = db.execute("""SELECT u.harness, u.model, u.input, u.cached, u.cache_write, u.output, u.cost_micros
            FROM reply_usage u JOIN messages m ON m.id=u.message WHERE m.thread IN (?,?)
            ORDER BY u.message""", (codex, claude)).fetchall()
    # Codex reports cached input inside input and no cost; Claude reports both, per model.
    assert usage == [("codex", "", 13000, 13000, 0, 9, None), ("claude", "claude-test", 40, 9000, 3000, 7, 20000)] * 2, usage
    starts = [json.loads(line) for line in (root / "codex-starts").read_text().splitlines()]
    # Codex's own launch keeps its settings; it is only asked for its to-do list.
    assert starts[0] == {"tools.update_plan.enabled": True}, starts
    assert list(starts[1]["mcp_servers"]) == ["boocode"] and starts[1]["features.plugins"] is False, starts
    args = [json.loads(line) for line in (root / "claude-args").read_text().splitlines()]
    assert "--strict-mcp-config" not in args[0] and "--disable-slash-commands" not in args[0], args
    assert "--strict-mcp-config" in args[1] and "--disable-slash-commands" in args[1], args
    assert subprocess.run([app, "harness", "opencode", "lean"], env=env, capture_output=True).returncode != 0
    print("PASS: first request sizes and turn usage saved per reply, Codex and Claude switch between their own and the lean launch")


with tempfile.TemporaryDirectory() as tmp:
    exercise(Path(tmp), Path(sys.argv[1]).resolve(strict=True))
