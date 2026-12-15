#!/usr/bin/python3 -I
"""Synthetic child. Check the actual request before emitting any reply."""
import fcntl
import json
import os
from pathlib import Path
import sys
import time


def send(**event):
    print(json.dumps(event), flush=True)


def preview(text):
    send(type="stream_event", event=dict(delta=dict(type="text_delta", text=text)))


def claude():
    if sys.argv[1:] == ["-p"]:  # Rust's short, unwatched deadline
        assert sys.stdin.read() == 'timeout "π"\n'
        stall()
    lean = sys.argv[-2:] == ["--strict-mcp-config", "--disable-slash-commands"]
    assert (sys.argv[1:-2] if lean else sys.argv[1:]) == [
        "-p", "--output-format", "stream-json", "--verbose", "--include-partial-messages"]
    # This must drain concurrently with the prompt, even on a small pipe.
    sys.stderr.write("x" * 175999 + "\n")
    sys.stderr.flush()
    first = sys.stdin.readline()
    if first == 'earlyclose "π"\n':
        os.close(0)
        send(type="result", subtype="success", result="read enough")
        return
    prompt = first + sys.stdin.read()
    case = prompt.split(" ", 1)[0]
    assert prompt == case + ' "π"\n' + ("x" * 96000 if case == "pressure" else "")
    assert not lean or case == "paired"
    result = dict(type="result", subtype="success", result="final")
    if case in ("paired", "stopmeta", "laterefusal"):
        for n in [None, 0 if lean else 23, 901]:
            send(type="stream_event", event=dict(type="message_start", message=dict(
                usage={} if n is None else dict(input_tokens=n))))
        send(type="assistant", message=dict(content=[
            dict(type="tool_use", id="x", name="Read", input=dict(file_path="/hidden/a.rs"))]))
        if case == "stopmeta":
            preview("waiting")
            time.sleep(60)
            return
        if case == "laterefusal":
            print("permission required: Read cannot ask for approval", file=sys.stderr)
        send(**result, modelUsage={"a": dict(inputTokens=1, outputTokens=2, costUSD=0),
                                   "π": dict(inputTokens=0, outputTokens=0)})
    elif case == "timeout":
        stall()
    elif case == "cancel":
        descendant()
        preview("waiting")
        time.sleep(60)
    elif case == "split":
        print(" \r\n", end="")
        send(type="stream_event", event=dict(delta=dict(type="thinking_delta", text="hidden")))
        line = '{"type":"stream_event","event":{"delta":{"type":"text_delta","text":"π"}}}\r\n'
        raw = line.encode()
        cut = raw.index(b"\xcf") + 1
        sys.stdout.buffer.write(raw[:cut])
        sys.stdout.buffer.flush()
        time.sleep(.03)
        sys.stdout.buffer.write(raw[cut:])
        preview("draft\n")
        result["result"] = 'final "🦀"\n'
        print(json.dumps(result), end="")
    elif case == "exit":
        send(**result)
        sys.exit(7)
    elif case == "empty":
        return
    elif case == "blank":
        send(**dict(result, result=" \t\r"))
    elif case == "missing":
        preview("draft only")
    elif case == "truncated":
        print('{"type":"result"', end="")
    elif case == "malformed":
        print("not a record")
    elif case == "failed":
        send(**result, is_error=True)
    elif case == "extra":
        send(**result)
        preview("too late")
    elif case == "tools":
        send(type="system", subtype="init", model="test-one")
        send(type="assistant", message=dict(content=[
            dict(type="text", text="ignore"), dict(type="tool_use", id="1", name="Read",
                 input=dict(file_path="/hidden/sample.rs")),
            dict(type="tool_use", id="2", name="Edit", input=dict(file_path="path?q")),
            dict(type="tool_use", id="3", name="Bash")]))
        for key, attrs in [("2", dict(exitCode=7)), ("1", {}), ("1", {}),
                           ("3", dict(interrupted=True, exitCode=1))]:
            send(type="user", message=dict(content=[dict(type="tool_result", tool_use_id=key)]),
                 tool_use_result=attrs)
        send(**result, usage=dict(input_tokens=12, output_tokens=8, cache_creation_input_tokens=9,
                                  cache_read_input_tokens=21), total_cost_usd=0.125)
    elif case == "models":
        send(**result, modelUsage={"z": dict(inputTokens=2, outputTokens=3, costUSD=0.01),
                                   "a": dict(inputTokens=1, outputTokens=0, cacheReadInputTokens=6),
                                   "bad": dict(inputTokens=1)})
    elif case == "incomplete":
        send(type="assistant", message=dict(content=[dict(type="tool_use", name="Read")]))
    elif case == "denied":
        send(type="control_request", request_id="x", request=dict(subtype="can_use_tool"))
        send(type="result", subtype="error_during_execution", result="ignored")
    elif case == "null":
        send(**dict(result, result="a\x00b"))
    elif case == "big":
        send(**dict(result, result="x" * 2097153))
    elif case == "context":
        for n in [12, 51]:
            send(type="stream_event", event=dict(type="message_start", message=dict(
                usage=dict(input_tokens=n, cache_read_input_tokens=8, cache_creation_input_tokens=10))))
        send(**result, usage=dict(output_tokens=42))
    elif case == "refusal":
        print("permission required: Read cannot ask for approval", file=sys.stderr)
        send(**result)
    elif case == "labels":
        send(type="assistant", message=dict(content=[
            dict(type="tool_use", id="a", name="\u3000Read\t", input=dict(file_path="folder/a\u202eb.rs")),
            dict(type="tool_use", id="b", name="  One\nTwo\u2067Three\x7f"),
            dict(type="tool_use", id="c", name="π" * 257)]))
        send(**result)
    elif case == "whitespace":
        send(**dict(result, result="\u3000\t\u00a0"))
    elif case == "largepreview":
        preview("x" * 2097153)
    elif case == "diagnostics":
        sys.stderr.write("x" * 8388609)
        sys.stderr.flush()
        time.sleep(60)
    elif case == "pressure":
        send(**result)
        send(type="system", subtype="after")
    else:
        raise AssertionError(case)


def descendant():
    # Both processes hold the lock. Cancelling only the leader leaves it locked.
    lock = open("live-group", "wb")
    fcntl.flock(lock, fcntl.LOCK_EX)
    if os.fork() == 0:
        time.sleep(8)
        os._exit(1)
    lock.close()


def stall():
    os.close(1)
    os.close(2)
    time.sleep(60)



def request(method, ident=None):
    event = json.loads(input())
    assert event["method"] == method and event.get("id") == ident, event
    return event.get("params")


def codex():
    assert sys.argv[1:] == ["app-server"]
    init = request("initialize", 1)
    assert init == dict(clientInfo=dict(name="tasto", title="BooCode", version="0.1.0"))
    send(id=1, result={})
    request("initialized")
    thread = request("thread/start", 2)
    lean = thread["config"] is not None
    config = {"mcp_servers": {}, **{f"features.{name}": False for name in (
        "plugins", "apps", "browser_use", "in_app_browser", "computer_use", "image_generation", "goals")}}
    assert thread == dict(cwd=os.getcwd(), ephemeral=True, sandbox="workspace-write",
                          approvalPolicy="never", model=None, config=config if lean else None), thread
    tid, turn = 'thread"π', "turn1"
    send(id=2, result=dict(thread=dict(id=tid), model="fake"))
    data = request("turn/start", 3)
    prompt = data["input"][0]["text"]
    case = prompt.split(" ", 1)[0]
    assert data == dict(threadId=tid, input=[dict(type="text", text=case + ' "π"\n')], effort=None)
    assert not lean or case == "paired"
    if case == "malformedid":
        send(id="three", result={})
        return
    if case == "startup":
        send(id=3, error=dict(message="failed"))
        return
    if case == "unexpected":
        send(id=11, result={})
        return
    send(id=3, result=dict(turn=dict(id=turn)))

    def notice(method, **params):
        send(method=method, params=dict(threadId=tid, turnId=turn, **params))

    def item(kind, **fields):
        notice("item/" + kind, item=fields)

    if case == "live":
        for t, r in [(tid, "wrong"), ("wrong", turn)]:
            send(method="item/agentMessage/delta", params=dict(threadId=t, turnId=r, delta="wrong"))
        notice("item/agentMessage/delta", delta="preview")
        item("completed", type="agentMessage", text="replace me")
    if case == "cancel":
        notice("item/agentMessage/delta", delta="waiting")
        time.sleep(60)
    if case == "brokenrpc":
        with open("live-group", "wb") as lock:
            fcntl.flock(lock, fcntl.LOCK_EX)
            os.close(0)
            send(id=77, method="item/commandExecution/requestApproval", params=dict(threadId=tid))
            time.sleep(5)
        return
    if case == "approval":
        for ident in [77, 'ab"cd']:
            send(id=ident, method="item/commandExecution/requestApproval", params=dict(threadId=tid))
            assert json.loads(input()) == dict(id=ident, error=dict(code=-32601, message="Request not authorized"))
    if case == "tools":
        for phase in ["started", "started", "completed", "completed"]:
            item(phase, type="commandExecution", id="1", status="completed", exitCode=3,
                 commandActions=[dict(type="read", path="/secret/f.rs")])
        item("completed", type="mcpToolCall", id="2", server="one", tool="read_file", status="declined")
        item("completed", type="fileChange", id="3", status="completed",
             changes=[dict(kind=dict(type="add"), path="a/new.rs")])
        item("completed", type="webSearch", id="4")
        item("completed", type="dynamicToolCall", id="5", tool="bad name", status="inProgress")
        item("completed", type="imageView", id="6", path="/a/b.png")
    if case == "emptyusage":
        notice("thread/tokenUsage/updated", tokenUsage=dict(
            last=dict(inputTokens=0), total=dict(inputTokens=0, cachedInputTokens=4, outputTokens=0)))
    if case in ("usage", "paired"):
        for n in [3 if lean else 10, 18]:
            notice("thread/tokenUsage/updated", tokenUsage=dict(
                last=dict(inputTokens=n), total=dict(inputTokens=n, cachedInputTokens=8,
                                                    outputTokens=3, reasoningOutputTokens=4)))
        notice("thread/tokenUsage/updated", tokenUsage=dict(total=dict(outputTokens=77)))
    if case == "closed":
        return
    if case == "missing":
        item("completed", type="agentMessage")
        return
    if case != "noanswer":
        item("completed", type="agentMessage", text="final")
    if case == "partial":
        print(json.dumps(dict(method="turn/completed", params=dict(threadId=tid,
              turn=dict(id=turn, status="completed")))), end="")
        return
    send(method="turn/completed", params=dict(threadId=tid, turn=dict(
        id="wrong" if case == "mismatch" else turn, status="failed" if case == "failed" else "completed")))
    if case == "shutdown":
        assert not sys.stdin.read()
        time.sleep(60)
    if case == "exit":
        sys.exit(9)


if sys.argv[1:] == ["app-server"]:
    codex()
else:
    claude()
