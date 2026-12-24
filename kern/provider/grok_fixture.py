#!/usr/bin/python3 -I
"""Offline Grok peer. The working directory selects even pre-prompt failures."""
import fcntl
import json
import os
from pathlib import Path
import sys
import time

CASE = Path.cwd().name
SESSION = 's"π\\🦀'


def send(**event):
    print(json.dumps(dict(jsonrpc="2.0", **event)), flush=True)


def request(number, method, **params):
    assert json.loads(input()) == dict(jsonrpc="2.0", id=number, method=method, params=params)


def update(event, session=SESSION, **fields):
    send(method="session/update", params=dict(sessionId=session, update=dict(sessionUpdate=event, **fields)))


def chunk(text, session=SESSION):
    update("agent_message_chunk", session, content=dict(type="text", text=text))


def tool(key, state=None, **fields):
    update("tool_call" if state is None else "tool_call_update",
           toolCallId=key, status=state, **fields)


def permission():
    reject = dict(kind="reject_once", optionId='deny"π\\')
    skip = dict(kind="allow_always", optionId="persist")
    choices = [skip, reject]
    if CASE == "nochoice":
        choices = [skip] * 32 + [reject]
    if CASE == "longchoice":
        choices = [dict(kind="reject_once", optionId="a" * 257), reject]
    if CASE == "interactive":
        choices.append(dict(kind="allow_once", optionId="yes"))
    params = dict(sessionId=SESSION, options=choices)
    if CASE != "nodetails":
        params["toolCall"] = dict(title="Edit", rawInput={"path": "sample.txt"})
    send(id='r"π', method="session/request_permission", params=params)
    if CASE == "nodetails":
        return
    selected = dict(outcome="selected", optionId=reject["optionId"])
    if CASE in ("nochoice", "longchoice"):
        selected = dict(outcome="cancelled")
    assert json.loads(input()) == dict(jsonrpc="2.0", id='r"π', result=dict(outcome=selected))


def wait_for_cancel():
    with open("live-group", "wb") as lock:
        fcntl.flock(lock, fcntl.LOCK_EX)
        if os.fork() == 0:
            time.sleep(8)
            os._exit(1)
        chunk("waiting")
        time.sleep(60)


def tools():
    chunk("I'll read the file.")
    tool("read", title="Read sample.txt")
    tool("read", "in_progress", kind="read")
    if CASE == "parallel":
        tool("other", title="  Search\nπ\u202e ")
        tool("other", "failed")
        chunk("one read failed")
        tool("read", "completed")
        return
    if CASE != "pending":
        tool("read", "failed" if CASE in ("failed", "failedreply") else "completed")
    chunk("incorrect", "elsewhere")
    if CASE in ("preamble", "failed"):
        chunk(" \u2002")
        return
    chunk("exact")
    tool("read", "in_progress")
    tool("read", "failed" if CASE == "duplicate" else "in_progress")
    chunk(" reply")
    if CASE == "twice":
        tool("second", "completed")


def turn():
    if CASE in ("complete", "preamble", "failed", "disconnected", "limit", "pending",
                "twice", "parallel", "duplicate", "failedreply"):
        tools()
        if CASE == "disconnected":
            sys.exit(1)
    elif CASE in ("permission", "nochoice", "longchoice", "emptyreview", "nodetails", "interactive"):
        chunk("I need to edit a file.")
        permission()
        if CASE == "nodetails":
            return
        if CASE != "emptyreview":
            chunk("declined")
    elif CASE == "cancel":
        wait_for_cancel()
    elif CASE == "foreign":
        chunk("ignored", "stale")
        update("agent_thought_chunk", content=dict(type="text", text="hidden"))
        update("agent_message_chunk", content=dict(type="image", text="image"))
        send(method="session/update", params=dict(sessionId=SESSION))
        for number, method, session in [(8, "session/request_permission", "stale"),
                                        ("unhandled", "custom", SESSION)]:
            send(method=method, id=number, params=dict(sessionId=session))
            assert json.loads(input()) == dict(jsonrpc="2.0", id=number,
                                               error=dict(code=-32601, message="Unsupported request"))
        chunk("only")
        chunk(" this 🦀")
    elif CASE == "badtool":
        chunk("draft")
        update("tool_call", title="Missing ID")
    elif CASE == "badupdate":
        send(method="session/update", params=dict(sessionId=SESSION, update={}))
    elif CASE == "cumulative":
        chunk("progress")
        tool("one", "completed")
        chunk("x" * 2097152)
    elif CASE == "brokenrpc":
        with open("live-group", "wb") as lock:
            fcntl.flock(lock, fcntl.LOCK_EX)
            os.close(0)
            events = [
                dict(method="custom", id=8),
                dict(method="session/update", params=dict(sessionId=SESSION, update=dict(
                    sessionUpdate="agent_message_chunk", content=dict(type="text", text="false")))),
                dict(id=3, result=dict(stopReason="end_turn")),
            ]
            print("\n".join(map(json.dumps, events)), flush=True)
            time.sleep(60)
    elif CASE == "big":
        chunk("x" * 2097153)
    elif CASE == "empty":
        chunk("\t\u2002")
    elif CASE == "blank":
        update("agent_message_chunk", content=dict(type="text"))
    elif CASE != "none":
        chunk("answer")
    if CASE == "wrongid":
        send(id="3", result=dict(stopReason="end_turn"))
    elif CASE == "missing":
        send(id=3)
    elif CASE == "nostop":
        send(id=3, result=dict())
    elif CASE == "error":
        send(id=3, result=dict(stopReason="end_turn"), error=dict(message="π" * 401))
    elif CASE == "partial":
        print(json.dumps(dict(id=3, result=dict(stopReason="end_turn"))), end="")
    else:
        reason = {"limit": "max_tokens", "stopped": "cancelled", "reason": "case\n\x7f" + "π" * 90}
        send(id=3, result=dict(stopReason=reason.get(CASE, "end_turn")))
    if CASE == "exit":
        sys.exit(9)
    if CASE == "shutdown":
        assert not sys.stdin.read()
        time.sleep(60)


assert sys.argv[1:] == ["agent", "--no-leader", "stdio"]
request(1, "initialize", protocolVersion=1, clientCapabilities={},
        clientInfo=dict(name="p3code", version="0.1.0"))
if CASE == "incompatible":
    send(id=1, result=dict(protocolVersion=2))
    sys.exit()
if CASE == "initerror":
    send(id=1, error=None)
    sys.exit()
send(id=1, result=dict(protocolVersion=1))
request(2, "session/new", cwd=os.getcwd(), mcpServers=[])
if CASE == "nosession":
    send(id=2, result=dict(sessionId=""))
    sys.exit()
if CASE == "newerror":
    send(id=2, error=dict(message="unavailable"))
    sys.exit()
send(id=2, result=dict(sessionId=SESSION))
request(3, "session/prompt", sessionId=SESSION, prompt=[dict(type="text", text=CASE + ' "π"\n')])
turn()
