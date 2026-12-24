#!/usr/bin/python3 -I
"""Synthetic OpenCode stream for two explicitly gated, offline terminal turns."""
import json
import os
from pathlib import Path
import sys
import time

assert sys.argv[1:] == ["run", "--format", "json"]
assert os.environ["OMARCHYCODE_THREAD"] == "61"
assert json.loads(os.environ["OMARCHYCODE_ROOTS"]) == [os.getcwd()]
assert Path("synthetic-opencode").is_file()
request = sys.stdin.buffer.read(131073)
assert 0 < len(request) <= 131072
number = 2 if request.startswith(b"Conversation history for context:\n") else 1
with Path(f"request-{number}").open("xb") as output:
    output.write(request)


def emit(kind, **part):
    data = (json.dumps(dict(type=kind, part=part), ensure_ascii=False) + "\n").encode()
    if "👩".encode() in data:
        cut = data.index("👩".encode()) + 1
        os.write(1, data[:cut])
        time.sleep(.02)
        data = data[cut:]
    os.write(1, data)


emit("step_start")
emit("reasoning", text="private reasoning")
emit("text", text=f"live-{number} 👩🏽‍💻é")
for _ in range(2000):
    if Path(f"finish-{number}").exists():
        break
    time.sleep(.01)
else:
    raise SystemExit(8)
emit("text", text=f"end-{number}")
emit("step_finish", reason="stop", tokens=dict(input=number, output=3))
