#!/usr/bin/env python3
"""Write the fake Grok agent scripts in transcripts/grok.

Grok's `agent stdio` speaks JSON-RPC lines: P3 sends initialize,
session/new and session/prompt, and the agent sends session updates and
requests of its own between the responses. Each NAME.jsonl says what
fake/codex reads and sends, and NAME.case the profile's arguments and the
arguments the fake expects. The events and requests come from Rust, never
from this script: `P3_KERN_REFERENCE=write cargo test --lib kern_reference`
writes them to reference/grok. Pass another folder to write there instead.

Requests P3 would put to the user go to transcripts/grok_ask (or the given
folder with "_ask" added). The reference never runs those: the Kern runner
must refuse each of them.
"""
import json
import os
import shutil
import sys

HERE = os.path.dirname(os.path.realpath(__file__))
out = sys.argv[1] if len(sys.argv) > 1 else os.path.join(HERE, "transcripts", "grok")
ask_out = out + "_ask"
for folder in (out, ask_out):
    shutil.rmtree(folder, ignore_errors=True)
    os.makedirs(folder)
PROFILE = ["--prompt-file", "/dev/stdin"]


def j(**kw):
    return json.dumps(kw, separators=(",", ":"), ensure_ascii=False)


def write(name, lines, options=(), folder=None, **case):
    folder = folder or out
    data = b"\n".join(l if isinstance(l, bytes) else l.encode() for l in lines) + b"\n"
    with open(f"{folder}/{name}.jsonl", "wb") as f:
        f.write(data)
    case = dict(args=PROFILE + list(options), argv=["agent", "--no-leader", *options, "stdio"], **case)
    with open(f"{folder}/{name}.case", "w", encoding="utf-8") as f:
        json.dump(case, f, indent=1, ensure_ascii=False)
        f.write("\n")


R, DRAIN = "@read", "@drain"


def rpc(**kw):
    return j(jsonrpc="2.0", **kw)


init_ok = rpc(id=1, result=dict(protocolVersion=1, agentCapabilities={}))
session_ok = rpc(id=2, result=dict(sessionId="s1"))


def handshake(init=init_ok, session=session_ok):
    return [R, init, R, session, R]


def update(kind, session="s1", **fields):
    return rpc(method="session/update", params=dict(sessionId=session, update=dict(sessionUpdate=kind, **fields)))


def chunk(text):
    return update("agent_message_chunk", content=dict(type="text", text=text))


def tool(call, status=None, title=None, kind="tool_call", **more):
    fields = dict(toolCallId=call, **more)
    if status is not None:
        fields["status"] = status
    if title is not None:
        fields["title"] = title
    return update(kind, **fields)


def stop(reason="end_turn"):
    return rpc(id=3, result=dict(stopReason=reason))


def turn(*middle, reason="end_turn"):
    return handshake() + list(middle) + [stop(reason), DRAIN]


def ask(id, options, session="s1", **call):
    params = dict(sessionId=session, options=options)
    if call.get("toolCall", True) is not None:
        params["toolCall"] = call.get("toolCall", dict(title="Edit file", rawInput=dict(path="a.rs")))
    return rpc(id=id, method="session/request_permission", params=params)


reject = dict(kind="reject_once", optionId="no")
allow = dict(kind="allow_once", optionId="yes")

# Replies, tools and how a turn ends.
write("basic", turn(chunk("Hello"), chunk(" there.")))
write("model", turn(chunk("Hi")), options=["--model", "grok-test"])
write("effort", turn(chunk("Hi")), options=["--model", "grok-test", "--reasoning-effort", "high"])
write("tools", turn(
    chunk("Let me look."),
    tool("c1", "pending", "Read file"),
    tool("c1", "completed", kind="tool_call_update"),
    chunk("Done."),
))
write("parallel", turn(
    chunk("checking"),
    tool("a", title="Read a"),
    tool("b", "in_progress", "Read b"),
    tool("b", "failed", kind="tool_call_update"),
    chunk("one read failed"),
    tool("a", "completed", kind="tool_call_update"),
    tool("a", "failed", kind="tool_call_update"),
))
write("tool_failed_silent", turn(tool("c1", "failed", "Run")))
write("tool_unfinished", turn(tool("c1", "pending", "Run"), chunk("still going")))
write("tool_no_id", turn(tool("", "pending", "Run")))
write("tool_no_title", turn(tool("c1", "completed"), chunk("ok")))
write("tool_label", turn(tool("c1", "completed", "‮\tRead\u0007 " + "x" * 300), chunk("ok")))
write("stopped_early", turn(chunk("partial"), reason="max_tokens"))
write("stopped_long", turn(chunk("partial"), reason="cut\u0001" * 30))
write("stopped_empty", turn(chunk("partial"), reason=""))
write("no_reply", turn())
write("blank_reply", turn(chunk(" \n\t")))
write("empty_chunk", turn(update("agent_message_chunk", content=dict(type="text")), chunk("ok")))
write("image_chunk", turn(update("agent_message_chunk", content=dict(type="image", data="x")), chunk("ok")))
write("other_update", turn(update("plan", entries=[]), chunk("ok")))
write("no_kind", turn(rpc(method="session/update", params=dict(sessionId="s1", update=dict(content=1)))))
write("no_update", turn(rpc(method="session/update", params=dict(sessionId="s1")), chunk("ok")))
write("other_session", turn(update("agent_message_chunk", session="s2", content=dict(type="text", text="no")), chunk("ok")))
write("reply_limit", turn(chunk("@A@"), tool("c1", "completed", "Run"), chunk("@B@")), expand=[["@A@", "a", 2097150], ["@B@", "b", 2]])
write("reply_over", turn(chunk("@A@"), tool("c1", "completed", "Run"), chunk("@B@")), expand=[["@A@", "a", 2097150], ["@B@", "b", 3]])
# Requests from the agent.
write("permission_reject", turn(chunk("Plan"), ask(7, [reject]), R, chunk("after")))
write("permission_silent", turn(ask(7, [reject]), R))
write("permission_none", turn(ask(7, []), R, chunk("ok")))
write("permission_same", turn(ask(7, [dict(kind="allow_once", optionId="x"), dict(kind="reject_once", optionId="x")]), R, chunk("ok")))
write("permission_blank_id", turn(ask(7, [dict(kind="reject_once", optionId="")]), R, chunk("ok")))
write("permission_long_id", turn(ask(7, [dict(kind="reject_once", optionId="n" * 257)]), R, chunk("ok")))
write("permission_edge_id", turn(ask(7, [dict(kind="reject_once", optionId="n" * 256)]), R, chunk("ok")))
write("permission_far", turn(ask(7, [dict(kind="other", optionId=str(i)) for i in range(32)] + [reject]), R, chunk("ok")))
write("permission_untitled", turn(ask(7, [allow, reject], toolCall=dict(rawInput=None)), R, chunk("ok")))
write("permission_huge", turn(ask(7, [allow, reject], toolCall=dict(title="Edit", rawInput="z" * 9000)), R, chunk("ok")))
write("permission_no_call", turn(ask(7, [reject], toolCall=None), R))
write("permission_other_session", turn(ask(7, [allow, reject], session="s2"), R, chunk("ok")))
write("permission_ids", turn(
    rpc(id="abc", method="session/request_permission", params=dict(sessionId="s1", toolCall=dict(title="Tool request"), options=[reject])), R,
    rpc(id=None, method="session/request_permission", params=dict(sessionId="s1", toolCall=dict(title="Tool request"), options=[])), R,
    '{"jsonrpc":"2.0","id":-12,"method":"x"}', R,
    '{"jsonrpc":"2.0","id":"\\u00e9\\n\\/","method":"x"}', R,
    chunk("ok"),
))
# serde_json writes an id again from its own reading of it: a binary64 as
# its shortest round-trip decimal, which the Kern runner reproduces, and
# an object or a list with sorted keys, which it does not.
write("permission_id_object", turn('{"jsonrpc":"2.0","id":{"b":[1,true],"a":"x"},"method":"x"}', R, chunk("ok")), kern="refuse")
write("permission_id_float", turn('{"jsonrpc":"2.0","id":1.50,"method":"x"}', R, chunk("ok")))
FLOAT_IDS = ["1.5", "-0", "-0.0", "0.0", "1e2", "1E+2", "0.1e1", "100.0", "18446744073709551616",
          "-9223372036854775809", "1e16", "1e15", "123456789012345678901234567890", "0.00001", "0.000001",
          "5e-324", "1.7976931348623157e308", "2.5e-7", "1.00000000000000011102230246251565404236316680908203125",
          "9007199254740993.0", "0.30000000000000004", "3.0000000000000004e-1", "1e-400", "-1e-400",
          "123.456e-2", "1" + "0" * 30 + ".5", "0." + "0" * 20 + "1", "-2.5E-0",
          "0.3", "0.7", "0.009", "1.7", "12e-1"]
write("permission_id_floats", turn(*[x for f in FLOAT_IDS for x in ('{"jsonrpc":"2.0","id":' + f + ',"method":"x"}', R)],
                                   chunk("ok")))
write("unsupported", turn(rpc(id=5, method="fs/read_text_file", params=dict(sessionId="s1", path="a")), R, rpc(id=6, method="terminal/create"), R, chunk("ok")))
write("notice", turn(rpc(method="session/request_permission", params=dict(sessionId="s1")), rpc(method="other"), chunk("ok")))
write("early_request", [R, rpc(id=9, method="session/request_permission", params=dict(sessionId="s1", options=[])), R, init_ok, R, session_ok, R, chunk("ok"), stop(), DRAIN])
# Responses.
write("protocol", [R, rpc(id=1, result=dict(protocolVersion=2)), DRAIN])
write("protocol_text", [R, rpc(id=1, result=dict(protocolVersion="1")), DRAIN])
write("no_session", [R, init_ok, R, rpc(id=2, result=dict(sessionId="")), DRAIN])
write("no_reason", handshake() + [chunk("ok"), rpc(id=3, result=dict()), DRAIN])
write("no_result", handshake() + [rpc(id=3), DRAIN])
write("wrong_id", [R, rpc(id=2, result=dict(protocolVersion=1)), DRAIN])
write("string_id", [R, rpc(id="1", result=dict(protocolVersion=1)), DRAIN])
write("error", handshake() + [rpc(id=3, error=dict(code=-1, message="boom")), DRAIN])
write("error_long", handshake() + [rpc(id=3, error=dict(code=-1, message="é" * 500)), DRAIN])
write("error_bare", [R, rpc(id=1, error=dict(code=-1)), DRAIN])
write("error_empty", [R, init_ok, R, rpc(id=2, error=dict(code=-1, message="")), DRAIN])
write("array_line", [R, "[1,2]", DRAIN])
write("invalid", [R, '{"jsonrpc":"2.0","id":1,', DRAIN])
write("blank_line", [R, "", DRAIN])
write("crlf", [R, init_ok + "\r", R, session_ok + "\r", R, chunk("ok") + "\r", stop() + "\r", DRAIN])
write("disconnect", handshake() + [chunk("partial")])
write("disconnect_first", [R])
# After the answer the agent gets two seconds to exit once its input ends.
write("settle_hang", handshake() + [chunk("ok"), stop(), "@hang 30"])
write("exit_failure", handshake() + [chunk("ok"), stop(), DRAIN, "@exit 3"])
# Lines as tokio's next_line reads them, and the limits.
write("bad_utf8", [R, b'{"jsonrpc":"2.0","id":1,"result":{"protocolVersion":1},"x":"\xff"}', DRAIN])
write("last_line_open", handshake() + [chunk("ok"), "@nonl", stop()])
write("stream_limit", [R, '{"jsonrpc":"2.0","method":"x","params":"@A@"}', DRAIN], expand=[["@A@", "a", 33554432]])
write("event_limit", handshake() + [rpc(method="other"), stop(), DRAIN], repeat=[[5, 262144]])
write("event_edge", handshake() + [rpc(method="other"), chunk("ok"), stop(), DRAIN], repeat=[[5, 262142]])
write("many_tools", turn(*[tool(f"t{i}", "completed", f"Step {i % 7}") for i in range(1500)], chunk("done")))

# P3 asks the user when "Grok · TITLE DETAIL" fits 8192 bytes, DETAIL being
# rawInput as serde_json writes it. At 8193 bytes it rejects without asking,
# which the reference records; at 8192 it would ask, which Kern refuses.
# The inputs spell their values in ways serde_json writes differently:
# white space, repeated keys, escapes, DEL and integers at their limits.
def serde_text(raw):
    return json.dumps(json.loads(raw), ensure_ascii=False, separators=(",", ":"))


def raw_ask(raw, title="Edit"):
    return ('{"jsonrpc":"2.0","id":7,"method":"session/request_permission","params":{"sessionId":"s1",'
            '"options":[{"kind":"allow_once","optionId":"yes"},{"kind":"reject_once","optionId":"no"}],'
            '"toolCall":{"title":' + json.dumps(title) + ',"rawInput":' + raw + '}}}')


def padded(template, size):
    """The template with @PAD@ replaced so serde_json writes `size` bytes."""
    base = len(serde_text(template.replace("@PAD@", "")).encode())
    raw = template.replace("@PAD@", "z" * (size - base))
    assert len(serde_text(raw).encode()) == size
    return raw


EDGES = {
    "string": '"\\u007f\x7f\\n\\u0001\\"\\u00e9\\/\\u2028@PAD@"',
    "object": ('{ "z" : "' + "w" * 300 + '", "b": [ 18446744073709551615, -9223372036854775808, 0, -1, true, false, null ],'
               ' "z": "\\u007F\x7f\\u0041\\/\\t", "a" : { "k": 1, "k": {"deep": [[]]} }, "pad": "@PAD@" }'),
    "list": '[ {"y": 1, "x": "\\b\\f\\r\\u001f"}, "@PAD@", 12345678901234567890 ]',
}
for kind, template in EDGES.items():
    detail = 8193 - 9 - len("Edit")
    write(f"permission_edge_{kind}", turn(raw_ask(padded(template, detail)), R, chunk("ok")))
    write(f"ask_{kind}", turn(raw_ask(padded(template, detail - 1)), R, chunk("ok")), folder=ask_out)
write("ask", turn(ask(7, [allow, reject]), R, chunk("ok")), folder=ask_out)
write("ask_untitled", turn(ask(7, [allow, reject], toolCall=dict(rawInput=dict(cmd="ls"))), R, chunk("ok")), folder=ask_out)
# serde_json writes a float in its own form, so a float is not measured.
write("ask_float", turn(raw_ask('{"x": 1.50, "pad": "' + "z" * 9000 + '"}'), R, chunk("ok")), folder=ask_out)

# Cancelling a turn: before it starts, while the agent works, while it asks,
# and in the two seconds a finished agent gets to exit.
hang = dict(cancel="hung")
write("cancel_before", turn(chunk("Hi")), cancel="before")
write("cancel_handshake", [R, "@hang"], **hang)
write("cancel_turn", handshake() + [chunk("Hel"), tool("c1", "pending", "Run"), "@hang"], **hang)
write("cancel_request", handshake() + [chunk("Plan"), ask(7, [reject]), R, "@hang"], **hang)
write("cancel_settle", handshake() + [chunk("Hi"), stop(), "@hang"], **hang)
