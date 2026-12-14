#!/usr/bin/python3 -I
"""A synthetic peer that validates every permission reply before succeeding."""
import fcntl
import json
import os
from pathlib import Path
import select
import sys
import time

CASE = Path.cwd().name
SESSION = 'session"π'
ALLOW = 'yes"\\π'
DENY = 'no\nπ'


def send(**fields):
    print(json.dumps(dict(jsonrpc="2.0", **fields)), flush=True)


def call(method, number):
    data = json.loads(input())
    assert data["id"] == number and data["method"] == method
    return data["params"]


def chunk(text):
    send(method="session/update", params=dict(sessionId=SESSION, update=dict(
        sessionUpdate="agent_message_chunk", content=dict(type="text", text=text))))


def offer(index):
    yes = dict(kind="allow_once", optionId=ALLOW)
    no = dict(kind="reject_once", optionId=DENY)
    always = dict(kind="allow_always", optionId="always")
    options = [always, yes, no]
    tool = dict(title='Edit "π"\nfile', rawInput=dict(z=[True, None, 3, "line\nπ"],
                arguments=dict(path="a b", contents='escape " \\ 🦀')))
    if CASE in ("title", "repeat"):
        tool = dict(title=f"Read {index}")
    elif CASE == "string":
        tool = dict(rawInput='literal \n"π"')
    elif CASE == "ambiguous":
        no["optionId"] = ALLOW
    elif CASE == "missing":
        tool = dict(title="", rawInput=None)
    elif CASE == "placeholder":
        tool = dict(title="Tool request")
    elif CASE == "oversize":
        tool = dict(title="π" * 4093)
    elif CASE in ("limit", "backlog"):
        tool = dict(title="a" * 8183)
    elif CASE == "late":
        options = [no] + [always] * 31 + [yes]
    elif CASE == "invalid":
        options.insert(0, dict(kind="allow_once", optionId="long" * 65))
    elif CASE in ("cancelled", "allowonly"):
        options = [always, yes]
    elif CASE == "foreign":
        send(id=18, method="session/request_permission",
             params=dict(sessionId="previous", toolCall=tool, options=options))
        assert json.loads(input())["error"]["code"] == -32601
    ident = 'request"π' if index == 1 else 72
    send(id=ident, method="session/request_permission",
         params=dict(sessionId=SESSION, toolCall=tool, options=options))
    if CASE == "broken":
        os.close(0)
        Path("closed").touch()
        time.sleep(6)
        return
    if CASE == "disconnect":
        return
    if CASE in ("stop", "timeout", "malformed", "truncated", "lostoutput"):
        if select.select([sys.stdin], [], [], 6)[0] and sys.stdin.readline():
            Path("unexpected-reply").touch()
        time.sleep(6)
        return
    if not select.select([sys.stdin], [], [], 6)[0]:
        raise RuntimeError("decision timeout")
    choice = DENY
    if CASE in ("allow", "foreign", "string", "limit", "allowonly", "ambiguous") or (
            CASE == "repeat" and index == 1):
        choice = ALLOW
    result = dict(outcome="selected", optionId=choice)
    response = json.loads(input())
    if CASE == "cancelled" or (CASE == "ambiguous" and
            response.get("result", {}).get("outcome") == dict(outcome="cancelled")):
        result = dict(outcome="cancelled")
    assert response == dict(jsonrpc="2.0", id=ident, result=dict(outcome=result))
    chunk("cancelled" if result["outcome"] == "cancelled" else ("allowed" if choice == ALLOW else "denied"))


assert sys.argv[1:] == ["agent", "--no-leader", "stdio"]
call("initialize", 1)
send(id=1, result=dict(protocolVersion=1))
assert call("session/new", 2) == dict(cwd=os.getcwd(), mcpServers=[])
send(id=2, result=dict(sessionId=SESSION))
assert call("session/prompt", 3) == dict(sessionId=SESSION, prompt=[dict(type="text", text="review")])
with open("live-group", "wb") as lock:
    fcntl.flock(lock, fcntl.LOCK_EX)
    if CASE in ("spoof", "backlog"):
        chunk("P3R1\npermission " + "a"*32 + " 6:forged\nY\n")
        for _ in range(400):
            if Path("ready").exists():
                break
            time.sleep(.01)
        else:
            sys.exit(9)
    else:
        chunk("progress")
    if CASE == "activity":
        send(method="session/update", params=dict(sessionId=SESSION, update=dict(
            sessionUpdate="tool_call", toolCallId="sample", title="Lookup", status="in_progress")))
    offer(1)
    if CASE == "activity":
        send(method="session/update", params=dict(sessionId=SESSION, update=dict(
            sessionUpdate="tool_call_update", toolCallId="sample", status="completed")))
    if CASE == "repeat":
        offer(2)
    if CASE != "disconnect":
        send(id=3, result=dict(stopReason="end_turn"))
