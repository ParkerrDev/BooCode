#!/usr/bin/python3 -I
"""Offline watched child. Wait for the test to release each individual turn."""
from pathlib import Path
import sys
import time

assert sys.argv[1:] == ["-p", "--output-format", "stream-json", "--verbose", "--include-partial-messages"]
prompt = sys.stdin.buffer.read()
assert prompt
for number in range(1, 12):
    path = Path(f"request-{number}")
    if not path.exists():
        with path.open("xb") as stream:
            stream.write(prompt)
        break
else:
    raise AssertionError("Unexpected extra launch")
for _ in range(2000):
    if Path(f"finish-{number}").exists():
        print('{"type":"result","subtype":"success","result":"synthetic answer"}', flush=True)
        break
    time.sleep(.01)
else:
    raise AssertionError("Fixture deadline expired")
