#!/usr/bin/python3 -I
"""Synthetic OpenCode peer. Only emits records and checks the local request."""
import fcntl
import json
import os
import sys
import time


def send(kind, **part):
    print(json.dumps(dict(type=kind, part=part), ensure_ascii=False), flush=True)


def finish(reason="stop", **fields):
    send("step_finish", reason=reason, **fields)


def tool(state, key, name, **fields):
    send("tool_use", callID=key, tool=name, state=dict(status=state, **fields))


def tools():
    tool("pending", "a", "read", input=dict(filePath="/private/π.txt"))
    tool("running", "a", "read")
    tool("completed", "a", "read")
    tool("completed", "b", "shell", metadata=dict(metadata=dict(exit=3)))
    tool("completed", "c", "bash", metadata=dict(exit=0))
    tool("denied", "d", "write", input=dict(path=r"C:\private\a.rs"))
    tool("cancelled", "e", "edit", input=dict(path="/private/a?query"))
    tool("error", "f", "custom\ncall")
    tool("failed", "f", "custom")
    send("tool_use", id="g", tool="search", state=dict(status="failed"))
    tool("running", "h", "pending")


def run(case):
    if case == "split":
        raw = (' \r\n{"type":"text","part":{"text":"π🦀"}}\r\n' +
               '{"type":"text","part":{"text":"next\\nline"}}\n' +
               '{"type":"step_finish","part":{"reason":"end_turn"}}').encode()
        cut = raw.index("🦀".encode()) + 1
        os.write(1, raw[:cut])
        time.sleep(.025)
        os.write(1, raw[cut:])
        return
    if case == "malformed":
        print("{")
        return
    if case == "badtool":
        tool("unknown", "a", "read")
        return
    if case == "missingid":
        tool("completed", "", "bash")
        return
    if case == "empty":
        send("text", text="")
        return
    if case == "big":
        send("text", text="x"*2097153)
        return
    if case == "fraction":
        finish("tool-calls", tokens=dict(input=0, output=1), cost=4e-7)
        send("text", text="final")
        finish(tokens=dict(input=1, output=0), cost=4e-7)
        return
    if case == "stopmeta":
        with open("live-group", "wb") as lock:
            fcntl.flock(lock, fcntl.LOCK_EX)
            tool("running", "a", "read")
            if os.fork() == 0:
                time.sleep(8)
                os._exit(1)
            send("text", text="waiting")
            time.sleep(60)
        return
    send("step_start")
    send("reasoning", text="hidden")
    if case == "tools":
        tools()
    if case in ("usage", "model", "partial", "repeat"):
        finish("stop" if case == "repeat" else "tool-calls", tokens=dict(
            input=7, output=2, cache=dict(read=3, write=4), reasoning=8), cost=.125)
        send("step_start")
    send("text", text={"blank": "\u2002", "nul": "a\0b"}.get(case, "final"))
    if case == "error":
        send("error", message="redacted")
        return
    if case == "missing":
        return
    if case == "early":
        finish("length")
    elif case == "unfinished":
        finish("tool-calls", tokens=dict(input=1, output=2))
    elif case == "zero":
        finish(tokens=dict(input=0, output=0), cost=0)
    elif case in ("usage", "model", "repeat"):
        finish(tokens=dict(input=2, output=5, reasoning=1, cache=dict(read=9)), cost=.0625)
    elif case == "partial":
        finish(tokens=dict(input=99), cost=2)
    elif case == "overflow":
        finish(tokens=dict(input=2**64-1, output=2**64-1, reasoning=1), cost=1)
    elif case == "invalidusage":
        finish(tokens=dict(input="9", output=2), cost=1)
    else:
        finish()
    if case == "late":
        send("text", text="late")
    if case == "restart":
        send("step_start")
    if case == "exit":
        sys.exit(7)
    if case == "refusal":
        print("permission required: Read cannot ask for approval", file=sys.stderr)


prompt = sys.stdin.read()
case = prompt.split(" ", 1)[0]
assert prompt == case + ' "π"\n'
model = ["--model", "team/unit"] if case == "model" else []
assert sys.argv[1:] == ["run", *model, "--format", "json"]
assert json.loads(os.environ["OMARCHYCODE_ROOTS"]) == [os.getcwd()]
assert int(os.environ["OMARCHYCODE_THREAD"]) > 0
run(case)
