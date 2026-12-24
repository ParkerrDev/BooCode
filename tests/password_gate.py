"""A password saved in keep never reaches a model or this app's store, on its way out or back."""
import json
from pathlib import Path
import sqlite3
import subprocess
import sys
import tempfile

VALUE = "SECRETVALUE99"

KEEP = f'''
import json, sys
from pathlib import Path
root, value, name = Path(__file__).parent, "{VALUE}", "[saved secret: wifi]"
asked = json.load(sys.stdin)
if asked["op"] == "hello":
    print(json.dumps(dict(ok=dict(protocol=1))))
elif (root / "locked").exists():
    print(json.dumps(dict(error="the keyring is locked")))
else:
    held = any(value in text for text in asked["texts"])
    if held and asked["place"]:
        with (root / "exposed").open("a") as f:
            print(json.dumps([asked["place"], asked["reached"]]), file=f)
    print(json.dumps(dict(ok=dict(found=[dict(name="wifi", label="Wi-Fi")] if held else [],
        texts=[text.replace(value, name) for text in asked["texts"]] if held else []))))
'''

CODEX = f'''
import json, os, sys
from pathlib import Path
root, value = Path.home(), "{VALUE}"
hooked = "features.hooks=true" in sys.argv

def send(**msg):
    print(json.dumps(msg), flush=True)

def item(**fields):
    send(method="item/completed", params=dict(threadId="native", turnId="turn", item=fields))

for line in sys.stdin:
    with (root / "sent").open("a") as f:
        f.write(line)
    request = json.loads(line)
    if request["method"] == "initialized":
        continue
    if request["method"] == "hooks/list":
        key = "/<session-flags>/config.toml:post_tool_use:0:0"
        send(id=request["id"], result=dict(data=[dict(hooks=[dict(key=key, currentHash="sha256:1")])]))
        continue
    if request["method"] != "turn/start":
        send(id=request["id"], result=dict(thread=dict(id="native")))
        continue
    send(id=request["id"], result=dict(turn=dict(id="turn")))
    item(type="commandExecution", id="c1", command="cat key", status="completed", exitCode=0, aggregatedOutput=value)
    item(type="agentMessage", text="The key is " + value)
    send(method="turn/completed", params=dict(threadId="native", turn=dict(id="turn", status="completed")))
    break
'''


def exercise(root, app):
    project, data = root / "project", root / "data"
    project.mkdir()
    for name, stub in [("codex", CODEX), ("keep", KEEP)]:
        (root / name).write_text(f"#!{sys.executable}\n" + stub)
        (root / name).chmod(0o700)
    env = dict(HOME=str(root), PATH=f"{root}:/usr/bin:/bin", OMARCHYCODE_HOME=str(data), OMARCHYCODE_KEEP=str(root / "keep"))

    def cli(*args, ok=True):
        child = subprocess.run([app, *map(str, args)], cwd=project, env=env, capture_output=True, text=True, timeout=20)
        assert (child.returncode == 0) == ok, (args, child.stderr)
        return child.stdout + child.stderr

    cli("project", "Demo", project)
    thread = json.loads(cli("new", 1, "Codex"))
    (project / "notes.txt").write_text(f"key={VALUE}\n")
    refused = cli("send-file", thread, project / "notes.txt", "read this", ok=False)
    assert "Nothing was sent" in refused and "Wi-Fi" in refused
    said = cli("send", thread, f"join with {VALUE}")
    assert "Took your saved Wi-Fi out" in said and VALUE not in said
    sent = (root / "sent").read_text()
    assert VALUE not in sent and "[saved secret: wifi]" in sent
    assert '"trusted_hash":"sha256:1"' in sent
    with sqlite3.connect(data / "state.db") as db:
        dump = "\n".join(db.iterdump())
        rows = db.execute("SELECT role,body FROM messages ORDER BY id").fetchall()
    # The refused file is still a draft of the person's, not part of a message.
    assert rows == [("user", "join with [saved secret: wifi]"), ("assistant", "The key is [saved secret: wifi]")], rows
    assert VALUE not in dump
    exposed = [json.loads(line) for line in (root / "exposed").read_text().splitlines()]
    assert exposed == [["a message", False], ["a reply", True]], exposed
    (root / "locked").touch()
    assert "Nothing was sent" in cli("send", thread, "hello", ok=False)
    assert (root / "sent").read_text() == sent


if __name__ == "__main__":
    with tempfile.TemporaryDirectory() as folder:
        exercise(Path(folder).resolve(), str(Path(sys.argv[1]).resolve()))
    print("Saved passwords stay out of requests, replies and the store")
