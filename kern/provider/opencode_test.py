"""Adversarial OpenCode protocol cases that need no external executable."""
from pathlib import Path
from struct import pack
import subprocess
import sys

RUN, RECEIPT = map(Path, sys.argv[1:])
BASE = RUN.parent
CHILD = BASE / "bounded"
CHILD.write_text(r'''#!/usr/bin/python3 -I
import json
import sys
import time

case = sys.stdin.read()
assert sys.argv[1:] == ["run", "--format", "json"]
text = b'{"type":"text","part":{"text":"ok"}}\n'
stop = b'{"type":"step_finish","part":{"reason":"stop"}}\n'
if case in ("max", "more"):
    delta = "x" * (2097152 - 4 + int(case == "more"))
    sys.stdout.buffer.write(text + json.dumps(dict(type="text", part=dict(text=delta))).encode() + b"\n" + stop)
elif case in ("events", "excess"):
    sys.stdout.buffer.write(b"\n" * (262141 + int(case == "excess")) + text + stop)
elif case == "invalid":
    sys.stdout.buffer.write(text + stop + b'{"type":"\xff"}\n')
elif case == "diagnostics":
    sys.stderr.buffer.write(b"x" * 8388609)
elif case == "pressure":
    sys.stdout.buffer.write(b" " * 33554433)
elif case == "timeout":
    time.sleep(5)
elif case == "badstep":
    sys.stdout.buffer.write(text + b'{"type":"step_finish","part":{}}\n')
elif case == "permission":
    sys.stdout.buffer.write(b'{"type":"permission_request","part":{"text":"allow"}}\n' + text + stop)
elif case == "late":
    sys.stdout.buffer.write(text + stop + b'{"type":"error"}\n')
else:
    sys.exit(9)
''')
CHILD.chmod(0o700)
ROOT = bytes(BASE)


def run(case, model=b"", home=b"", flag=None):
    prompt = case.encode()
    packet = pack("<IIqIIIIII", 1, 0, 1, 1, 0, len(model), 0, len(home), len(prompt))
    args = [RUN, "opencode", CHILD, "300" if case == "timeout" else "5000"]
    if flag:
        args.append(flag)
    return subprocess.run(args, env={}, cwd=BASE, capture_output=True, timeout=8,
                          input=packet + model + home + prompt + pack("<I", len(ROOT)) + ROOT)


for case, reason in (
    ("more", b"Reply exceeds size limit"), ("excess", b"Too many provider events"),
    ("invalid", b"Invalid structured provider response"), ("badstep", b"Incomplete provider event"),
    ("late", b"OpenCode failed. Check account, model and project settings."),
    ("pressure", b"Provider stream exceeded 32 MiB"), ("diagnostics", b"Provider diagnostics exceeded 8 MiB"),
):
    p = run(case)
    assert p.returncode == 1 and not p.stderr and p.stdout.endswith(b"failed " + reason + b"\n"), (case, p)
    assert b"confirmed " not in p.stdout
for case in ("events", "max"):
    p = run(case)
    assert p.returncode == 0 and not p.stderr and p.stdout.endswith(b"\nidle\n"), case
    assert (b"confirmed 2097152:ok\n\n" if case == "max" else b"confirmed 2:ok\n") in p.stdout
p = run("permission")
assert (p.returncode, p.stdout, p.stderr) == (0, b"preview 2:ok\nusage 1\n? ? ?\nconfirmed 2:ok\nidle\n", b"")
p = run("timeout")
assert (p.returncode, p.stdout, p.stderr) == (124, b"timeout\n", b"")
for flag in ("--review", "--bound-review", "--bound-review-preview"):
    assert run("events", flag=flag).returncode == 64
assert run("events", home=ROOT).returncode == 64
for model in (b"provider/", b"model"):
    assert run("events", model=model).stdout == b"failed Use provider/model for OpenCode or Brainshell\n"
for mode, data, status in (
    ("lean", b"", 64), ("default", b"confirmed 2:ok\nidle\n", 65),
    ("default", b"usage 1\n? ? ?\nconfirmed 1: \nidle\n", 65),
    ("default", b"preview 1:\0\nusage 1\n? ? ?\nconfirmed 2:ok\nidle\n", 65),
    ("default", b"preview 2097152:" + b"x" * 2097152 + b"\npreview 1:y\nusage 1\n? ? ?\nconfirmed 2:ok\nidle\n", 65),
    ("default", b"context 0\nusage 1\n? ? ?\nconfirmed 2:ok\nidle\n", 65),
    ("default", b"usage 1\n? ? ?\nconfirmed 2:ok\npreview 1:x\nidle\n", 65),
):
    p = subprocess.run([RECEIPT, "opencode", mode, "0"], env={}, cwd=BASE, capture_output=True,
                       input=data, timeout=5)
    assert (p.returncode, p.stdout, p.stderr) == (status, b"", b""), p
print("ok   OpenCode (reply, events, stream, diagnostics, deadline, invalid UTF-8, closed options and receipts)")
