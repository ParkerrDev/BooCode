#!/usr/bin/python3 -I
"""Synthetic stream-json peer with a file gate for every output batch."""
import json
import os
from pathlib import Path
import sys
import time


def wait(stage):
    flag = Path(case + "-" + stage)
    for _ in range(2500):
        if flag.exists():
            return
        time.sleep(.01)
    raise SystemExit(9)


def delta(text, kind="text_delta"):
    body = dict(type="stream_event", event=dict(delta=dict(type=kind, text=text)))
    return json.dumps(body, ensure_ascii=False).encode() + b"\n"


assert sys.argv[1:] == ["-p", "--output-format", "stream-json", "--verbose", "--include-partial-messages"]
case = sys.stdin.read().splitlines()[-1]
assert case in {"scene", "left", "right", "second", "bad", "closed", "slow", "wrong", "off", "late"}
wait("go")
if case == "scene":
    packet = delta("secret thinking", "thinking_delta") + delta("π🦀") + delta(
        "\nfirst\nsecond\nthird\nfourth\nfifth\nsixth\nseventh")
    cut = packet.index("🦀".encode()) + 2
    os.write(1, packet[:cut])
    time.sleep(.02)
    os.write(1, packet[cut:])
    wait("grow")
    os.write(1, delta("\nmore\nab\x1b[2J\r\n猫🌳tail"))
elif case in {"slow", "closed"}:
    sys.stdout.buffer.write(delta("x" * 200000))
    sys.stdout.buffer.flush()
else:
    os.write(1, delta("live-" + case + "\x1b]52;c;X\x07\r\x1b[2J\x9b\u202e\u2066\ufeff!"))
    if case in {"left", "right"}:
        wait("grow")
        os.write(1, delta("-extra-" + case))
wait("end")
print(json.dumps(dict(type="result", subtype="success", result="saved " + case)), flush=True)
if case == "bad":
    sys.exit(7)
