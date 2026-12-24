#!/usr/bin/python3 -I
"""Report the actual launch and wire values. Only random staging paths vary."""
import json
import os
from pathlib import Path
import sys


def send(**event):
    print(json.dumps(event), flush=True)


def unique(pairs):
    fields = dict(pairs)
    assert len(fields) == len(pairs)
    return fields


def observe(key, value):
    if isinstance(value, dict) and value:
        for child in sorted(value):
            observe(f"{key}.{child}", value[child])
    elif isinstance(value, list) and value:
        for i, child in enumerate(value):
            observe(f"{key}[{i}]", child)
    else:
        if isinstance(value, str):
            if staged:
                value = value.replace(staged, "$FILES")
            value = value.replace(base, "$BASE")
        trace.append(f"{key} {value!r}")


def request(key):
    packet = json.loads(input(), object_pairs_hook=unique)
    observe(key, packet)
    return packet


base = str(Path.cwd().parent)
trace = []
staged = None
manifest = os.getenv("OMARCHYCODE_ATTACHMENTS")
if manifest:
    files = json.loads(manifest, object_pairs_hook=unique)
    folder = Path(files[0]["path"]).parent
    assert folder.parent == Path(base) and folder.name.startswith("tasto-files-")
    staged = str(folder)
    for item in files:
        path = Path(item["path"])
        assert path.parent == folder and path.stat().st_size == item["bytes"]

observe("cwd", os.getcwd())
observe("argv", sys.argv[1:])
for name in ("OMARCHYCODE_ROOTS", "OMARCHYCODE_THREAD", "OMARCHYCODE_ATTACHMENTS",
             "CODEX_HOME", "CLAUDE_CONFIG_DIR"):
    observe(name, os.getenv(name))

if sys.argv[1:3] == ["agent", "--no-leader"]:
    observe("GROK_HOME", os.getenv("GROK_HOME"))
    request("init")
    send(id=1, result=dict(protocolVersion=1))
    request("new")
    sid = 'test"π\\id'
    send(id=2, result=dict(sessionId=sid))
    request("prompt")
    send(method="session/update", params=dict(sessionId=sid, update=dict(
        sessionUpdate="agent_message_chunk", content=dict(type="text", text="\n".join(trace)))))
    send(id=3, result=dict(stopReason="end_turn"))
elif sys.argv[1:2] == ["run"]:
    observe("prompt", sys.stdin.buffer.read().decode())
    send(type="text", part=dict(text="\n".join(trace)))
    send(type="step_finish", part=dict(reason="stop"))
elif sys.argv[1:] == ["app-server"]:
    request("init")
    send(id=1, result={})
    request("ready")
    thread = request("thread")["params"]
    assert thread["approvalPolicy"] == "never" and thread["sandbox"] == "workspace-write"
    tid = 'test"π\\id'
    answer = dict(thread=dict(id=tid))
    if thread["model"] == "override":
        answer["model"] = "reported"
    send(id=2, result=answer)
    request("turn")
    send(id=3, result=dict(turn=dict(id="run")))
    send(id=77, method="item/commandExecution/requestApproval", params=dict(threadId=tid))
    assert request("approval")["error"]["code"] == -32601
    send(method="item/completed", params=dict(threadId=tid, turnId="run",
         item=dict(type="agentMessage", text="\n".join(trace))))
    send(method="turn/completed", params=dict(threadId=tid, turn=dict(id="run", status="completed")))
else:
    observe("prompt", sys.stdin.buffer.read().decode())
    if "override" in sys.argv:
        send(type="system", subtype="init", model="reported")
    send(type="result", subtype="success", result="\n".join(trace), usage=dict(input_tokens=1, output_tokens=2))
