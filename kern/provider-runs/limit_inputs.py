#!/usr/bin/env python3
"""Write transcripts/limit: turns that write part of an answer, then wait
with their streams open until execute's hour limit stops them.

Usage: limit_inputs.py [DIR]

Each case has "cancel": "limit", so the reference test
`time_limits_match_the_kern_reference` runs it through the whole `execute`
without ever cancelling it, and the fake outlasts the hour. The Claude,
OpenCode and plain cases run under fake/claude, the Codex case under
fake/codex.
"""
import json
import os
import shutil
import sys

here = os.path.dirname(os.path.realpath(__file__))
out = sys.argv[1] if len(sys.argv) > 1 else os.path.join(here, "transcripts", "limit")
CODEX_ARGS = ["exec", "--skip-git-repo-check", "--sandbox", "workspace-write", "-"]
# Longer than the hour, so only the limit ends the turn.
HANG = 4000


def j(**kw):
    return json.dumps(kw, ensure_ascii=False, separators=(",", ":"))


def write(name, extension, body, case):
    with open(os.path.join(out, name + extension), "wb") as f:
        f.write(body)
    with open(os.path.join(out, name + ".case"), "w", encoding="utf-8") as f:
        json.dump(case, f, indent=1)
        f.write("\n")


def lines(*items):
    return "".join(item + "\n" for item in items).encode()


shutil.rmtree(out, ignore_errors=True)
os.makedirs(out)
write("claude", ".jsonl", lines(
    j(type="system", subtype="init", session_id="s1", model="claude-sonnet-test", tools=["Bash"]),
    j(type="stream_event", event=dict(type="content_block_delta", index=0, delta=dict(type="text_delta", text="Working"))),
    j(type="assistant", message=dict(role="assistant", content=[dict(type="tool_use", id="toolu_long", name="Bash", input=dict(command="sleep 99999"))])),
), dict(cancel="limit", hang=HANG))
write("opencode", ".jsonl", lines(
    j(type="step_start", part=dict(type="step-start")),
    j(type="text", part=dict(type="text", text="Partial")),
    j(type="tool_use", part=dict(type="tool", tool="bash", callID="call_long", state=dict(status="running", input=dict(command="sleep 99999")))),
), dict(command="opencode", args=["run"], cancel="limit", hang=HANG))
write("plain", ".out", b"partial answer ", dict(command="agent", args=[], cancel="limit", hang=HANG))
write("codex", ".jsonl", lines(
    "@read",
    j(id=1, result=dict(userAgent="codex/0.0")),
    "@read",
    "@read",
    j(id=2, result=dict(thread=dict(id="th1"), model="gpt-test")),
    "@read",
    j(id=3, result=dict(turn=dict(id="tu1", status="inProgress"))),
    j(method="item/agentMessage/delta", params=dict(threadId="th1", turnId="tu1", itemId="m1", delta="Hel")),
    f"@hang {HANG}",
), dict(command="codex", args=CODEX_ARGS, cancel="limit"))
