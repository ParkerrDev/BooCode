#!/usr/bin/env python3
"""Local provider protocol for desktop account and model tests."""
import json
import os
from pathlib import Path
import sys


def asked(text):
    """What the person wrote, without the note about the task list."""
    for note in ("<task-list>", "<around-you>", "<extension "):
        text = text.split("\n\n" + note)[0]
    return text


root = Path(os.environ["HOME"])
name = Path(sys.argv[0]).name
if name in ("agy", "grok"):
    if name == "agy":
        *given, flag, folder, own = sys.argv[1:-1]
        assert given == ["--disable-slash-commands", "--model", "test-id", "--effort", "low"]
        # BooCode's own tools come with a folder that holds only their entry.
        servers = json.loads((Path(folder)/".agents/mcp_config.json").read_text())["mcpServers"]
        assert (flag, own) == ("--add-dir", "--no-server") and servers["boocode"]["args"] == ["mcp"]
        assert sys.argv[-1].startswith("--print=") and not sys.stdin.read()
        prompt = sys.argv[-1]
    else:
        assert sys.argv[1:] == ["agent", "--no-leader", "--model", "test-id", "--reasoning-effort", "low", "stdio"]
        def request(method):
            data = json.loads(input())
            assert data["method"] == method
            return data
        def send(**data):
            print(json.dumps(dict(jsonrpc="2.0", **data)), flush=True)
        send(id=request("initialize")["id"], result=dict(protocolVersion=1))
        session = request("session/new")
        assert [s["name"] for s in session["params"]["mcpServers"]] == ["boocode"]
        send(id=session["id"], result=dict(sessionId="fresh"))
        turn = request("session/prompt")
        prompt = asked(turn["params"]["prompt"][0]["text"])
        def update(event, **fields):
            send(method="session/update", params=dict(sessionId="fresh",
                 update=dict(sessionUpdate=event, **fields)))
        def chunk(text, session="fresh"):
            send(method="session/update", params=dict(sessionId=session,
                 update=dict(sessionUpdate="agent_message_chunk", content=dict(type="text", text=text))))
        case = prompt.rsplit("Grok case ", 1)[-1]
        if case == "hold":
            import time
            chunk("Waiting for the sample")
            for _ in range(400):
                if (root/"release").exists():
                    break
                time.sleep(.025)
            else:
                sys.exit(4)
            case = "preamble"
        if case in ("complete", "preamble", "failed", "disconnected", "limit", "pending", "twice"):
            chunk("I'll read the file.")
            update("tool_call", toolCallId="read", title="Read sample.txt")
            update("tool_call_update", toolCallId="read", kind="read")
            if case != "pending":
                status = "failed" if case == "failed" else "completed"
                update("tool_call_update", toolCallId="read", status=status)
            chunk("incorrect", "elsewhere")
            if case in ("complete", "limit", "disconnected", "pending", "twice"):
                chunk("exact ")
                update("tool_call_update", toolCallId="read", kind="read")
                chunk("reply")
            else:
                chunk("  ")
            if case == "twice":
                update("tool_call_update", toolCallId="second", status="completed")
            if case == "disconnected":
                sys.exit(1)
            stop = "max_tokens" if case == "limit" else "end_turn"
            send(id=turn["id"], result=dict(stopReason=stop))
            sys.exit()
        if prompt.endswith("review tool"):
            if prompt.endswith("empty review tool"):
                chunk("I need to edit a file.")
            send(id=3, method="session/request_permission", params=dict(sessionId="fresh",
                 toolCall=dict(toolCallId="call",title="Edit sample.txt"),
                 options=[dict(kind=k,optionId=k) for k in ("allow_always","allow_once","reject_once")]))
            decision = json.loads(input())
            expected = "reject_once" if prompt.endswith("decline review tool") else "allow_once"
            assert decision["result"]["outcome"] == dict(outcome="selected", optionId=expected)
        if not prompt.endswith(("end early", "empty review tool")):
            send(method="session/update",params=dict(sessionId="fresh",
                 update=dict(sessionUpdate="agent_message_chunk",content=dict(type="text",text="received"))))
        send(id=turn["id"],result=dict(stopReason="end_turn"))
        sys.exit()
    assert "inspect --model fake" in prompt
    print("received")
    sys.exit()
assert not os.getenv("OPENAI_API_KEY") and not os.getenv("ANTHROPIC_API_KEY")
if name == "pbrain":
    assert Path.cwd() == root / "registered"
    if sys.argv[1:] == ["protocol"]:
        print(json.dumps(dict(version=1, capabilities=["actions", "history", "inspect"])))
        sys.exit()
    assert sys.argv[1:] == ["rpc"]
    req = json.loads(sys.stdin.readline())
    assert req["version"] == 1
    op = req["op"]
    assert set(req) == {"op", "version", "id"} | ({"revision"} if op == "inspect" else set())
    current = dict(action="count-lines", revision=2, status="active", source="Codex",
                   created=1797000000, author="test user")
    if op == "inspect":
        assert req["revision"] == 2
        body = dict(op="lines", samples=["one", "two"],
                    shape=dict(nodes=[{"reduce": "arbitrary"}, {"reduce": "lines"}]))
        data = dict(name="count-lines", revision=2, body=body)
    else:
        assert op in {"actions", "history"}
        older = dict(action="count-lines", revision=1, status="candidate", source="Claude")
        data = {op: [current] if op == "actions" else [older, current]}
    print(json.dumps(dict(version=1, id=req["id"], type="result", data=data)))
    sys.exit()

if name == "claude":
    assert Path(os.environ["CLAUDE_CONFIG_DIR"]) == root
    state = root / "claude-state"
    if sys.argv[1:] == ["auth", "login"]:
        state.touch()
    elif sys.argv[1:] == ["auth", "logout"]:
        state.unlink()
    else:
        assert sys.argv[1:] == ["auth", "status", "--json"]
        reply = json.dumps(dict(loggedIn=state.exists(), email="test@example.org"))
        case = root / "account-output"
        if not case.exists():
            print(reply)
        elif case.read_text() == "exact":
            sys.stdout.buffer.write(reply.encode().ljust(65_536))
            sys.stderr.buffer.write(b"x" * 65_536)
        else:
            import time
            stream = {"stdout": sys.stdout, "stderr": sys.stderr}[case.read_text()]
            stream.buffer.write(b"x" * 65_537)
            stream.flush()
            # Keep the other pipe open beyond the account deadline.
            time.sleep(20)
    sys.exit()

separate = os.environ.get("EXPECTED_HOME")
assert name == "codex" and Path(os.environ["CODEX_HOME"]) == (Path(separate) if separate else root)
assert all(key not in os.environ for key in ["OPENAI_API_KEY", "ANTHROPIC_API_KEY", "CODEX_API_KEY"])
assert sys.argv[1] == "app-server"
assert all(a == "-c" or a.startswith(("mcp_servers.boocode.", "hooks.", "features.hooks=")) for a in sys.argv[2:])
# An agent with our tools also hears the others while it works.
assert any("mcp_servers" in a for a in sys.argv) == any("overheard" in a for a in sys.argv)
state = root / "codex-state"


def send(**fields):
    print(json.dumps(fields), flush=True)


def complete(login, success):
    send(method="account/login/completed", params=dict(loginId=login, success=success))


for line in sys.stdin:
    data = json.loads(line)
    method = data["method"]
    if method == "initialized":
        continue
    result = {}
    if method == "thread/start":
        assert data["params"]["model"] == (None if separate else "test-one")
        result = dict(thread=dict(id="test-thread"))
    elif method == "turn/start":
        assert data["params"]["effort"] == (None if separate else "high") and data["params"]["threadId"] == "test-thread"
        assert data["params"].get("serviceTier") == (None if separate else "priority")
        send(id=data["id"], result=dict(turn=dict(id="test-turn")))
        send(method="item/completed", params=dict(threadId="test-thread", turnId="test-turn",
             item=dict(type="agentMessage", text=asked(data["params"]["input"][0]["text"]) if separate else "verified")))
        send(method="turn/completed", params=dict(threadId="test-thread", turn=dict(id="test-turn", status="completed")))
        break
    elif method == "hooks/list":
        key = "/<session-flags>/config.toml:post_tool_use:0:0"
        result = dict(data=[dict(hooks=[dict(key=key, currentHash="sha256:1")])])
    elif method == "model/list":
        second = data["params"].get("cursor") == "page-two"
        item = dict(model="test-two" if second else "test-one", displayName="Test",
                    hidden=False, defaultReasoningEffort="medium", isDefault=not second,
                    supportedReasoningEfforts=[dict(reasoningEffort="high")])
        result = dict(data=[item, dict(item, hidden=True, model="hidden")],
                      nextCursor=None if second else "page-two")
    elif method == "account/read":
        assert data["params"] == dict(refreshToken=False)
        result = dict(account=dict(type="chatgpt", email="test@example.org", planType="plus")
                      if state.exists() else None)
    elif method == "account/login/start":
        device = data["params"]["type"] == "chatgptDeviceCode"
        complete("other", False)
        if not (root / "wait").exists():
            complete("ours", True)
            if not (root / "decline").exists():
                state.touch()
        link = "https://auth.openai.com/example"
        if (root / "redirect").exists():
            link = "https://auth.openai.com.invalid/example"
        result = dict(type=data["params"]["type"], loginId="ours")
        if device:
            result.update(verificationUrl=link, userCode="TEST-CODE")
        else:
            result.update(authUrl=link)
    elif method == "account/login/cancel":
        assert data["params"] == dict(loginId="ours")
        (root / "cancelled").touch()
    elif method == "account/logout":
        state.unlink()
    else:
        assert method == "initialize"
    send(id=data["id"], result=result)
