#!/usr/bin/python3 -I
"""Synthetic child. Check the actual request before emitting any reply."""
import json
import os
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
    assert sys.argv[1:] == ["-p", "--output-format", "stream-json", "--verbose",
                            "--include-partial-messages"]
    # This must drain concurrently with the prompt, even on a small pipe.
    sys.stderr.write("diagnostic\n" * 16000)
    sys.stderr.flush()
    prompt = sys.stdin.read()
    case = prompt.split(" ", 1)[0]
    assert prompt == case + ' "π"\n' + ("x" * 96000 if case == "pressure" else "")
    result = dict(type="result", subtype="success", result="final")
    if case == "timeout":
        stall()
    elif case == "cancel":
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
    elif case == "pressure":
        send(**result)
        send(type="system", subtype="after")
    else:
        raise AssertionError(case)


def stall():
    os.close(1)
    os.close(2)
    time.sleep(60)


claude()
