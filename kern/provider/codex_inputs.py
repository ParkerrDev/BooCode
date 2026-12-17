#!/usr/bin/env python3
"""Write the fake Codex app-server scripts in transcripts/codex.

Each NAME.jsonl says what fake/codex reads and sends, and NAME.case its
arguments, prompt and behavior. The events and requests come from Rust,
never from this script: `P3_KERN_REFERENCE=write cargo test --lib
kern_reference` writes them to reference/codex. Pass another folder to
write there instead.
"""
import json, os, sys
HERE = os.path.dirname(os.path.realpath(__file__))
out = sys.argv[1] if len(sys.argv) > 1 else os.path.join(HERE, "transcripts", "codex")
os.makedirs(out, exist_ok=True)

def j(**kw):
    return json.dumps(kw, separators=(",", ":"), ensure_ascii=False)

def write(name, lines, case=None):
    data = b"\n".join(l if isinstance(l, bytes) else l.encode() for l in lines) + b"\n"
    with open(f"{out}/{name}.jsonl", "wb") as f:
        f.write(data)
    if case is not None:
        with open(f"{out}/{name}.case", "w") as f:
            json.dump(case, f, indent=1, ensure_ascii=False)
            f.write("\n")

R, DRAIN = "@read", "@drain"
init_ok = j(id=1, result=dict(userAgent="codex/0.0"))
thread_ok = j(id=2, result=dict(thread=dict(id="th1"), model="gpt-test"))
turn_ok = j(id=3, result=dict(turn=dict(id="tu1", status="inProgress")))
def handshake(thread=thread_ok, turn=turn_ok):
    return [R, init_ok, R, R, thread, R, turn]
def note(method, thread="th1", turn="tu1", **params):
    return j(method=method, params=dict(threadId=thread, turnId=turn, **params))
def delta(text):
    return note("item/agentMessage/delta", itemId="m1", delta=text)
def agent(text):
    return note("item/completed", item=dict(type="agentMessage", id="m1", text=text))
def tokens(last, total):
    return note("thread/tokenUsage/updated", tokenUsage=dict(last=dict(inputTokens=last), total=total))
def total(i, c, o, r):
    return dict(inputTokens=i, cachedInputTokens=c, outputTokens=o, reasoningOutputTokens=r)
def done(status="completed", turn="tu1", thread="th1"):
    return j(method="turn/completed", params=dict(threadId=thread, turn=dict(id=turn, status=status)))
def started(item):
    return note("item/started", item=item)
def finished(item):
    return note("item/completed", item=item)
def turn(*middle, answer="Hello there."):
    return handshake() + list(middle) + [agent(answer), done(), DRAIN]

write("basic", handshake() + [
    tokens(1200, total(1200, 1000, 30, 10)), delta("Hel"), delta("lo"),
    tokens(1500, total(2700, 2000, 60, 20)), agent("Hello."), done(), DRAIN])
write("no_usage", turn())
write("model_requested", handshake(thread=j(id=2, result=dict(thread=dict(id="th1")))) + [agent("Hi"), done(), DRAIN],
      case=dict(args=["exec", "--skip-git-repo-check", "--sandbox", "workspace-write", "--model", "gpt-asked", "-"]))
write("model_answered", turn(), case=dict(args=["exec", "--skip-git-repo-check", "--sandbox", "workspace-write", "--model", "gpt-asked", "-"]))
write("model_not_string", handshake(thread=j(id=2, result=dict(thread=dict(id="th1"), model=5))) + [agent("Hi"), done(), DRAIN],
      case=dict(args=["exec", "--skip-git-repo-check", "--sandbox", "workspace-write", "--model", "gpt-asked", "-"]))
write("model_none", handshake(thread=j(id=2, result=dict(thread=dict(id="th1")))) + [agent("Hi"), done(), DRAIN])
write("settings", turn(), case=dict(args=["exec", "--skip-git-repo-check", "--sandbox", "workspace-write", "--model", "m",
      "-c", 'model_reasoning_effort="high"', "-c", "service_tier=fast", "-"]))
write("settings_effort", turn(), case=dict(args=["exec", "--skip-git-repo-check", "--sandbox", "workspace-write",
      "-c", "model_reasoning_effort=\"\"low\"", "-"]))
write("settings_tier", turn(), case=dict(args=["exec", "--skip-git-repo-check", "--sandbox", "workspace-write",
      "-c", "service_tier=\"\"", "-"]))
write("settings_twice", turn(), case=dict(args=["exec", "--skip-git-repo-check", "--sandbox", "workspace-write",
      "-c", "service_tier=a", "-c", "service_tier=b", "-"]))
write("settings_in_model", turn(), case=dict(args=["exec", "--skip-git-repo-check", "--sandbox", "workspace-write",
      "--model", "service_tier=x", "-c", "service_tier=y", "-"]))
write("usage_parts", handshake() + [
    tokens(5, total(10, 50, 4, 9)), tokens(7, dict(inputTokens=3, outputTokens=2)),
    tokens(9, dict(inputTokens=3)), tokens("x", dict(inputTokens=-1, outputTokens=2)),
    agent("Hi"), done(), DRAIN])
write("usage_late_context", handshake() + [
    note("thread/tokenUsage/updated", tokenUsage=dict(total=total(1, 0, 1, 0))),
    tokens(-3, total(2, 0, 1, 0)), tokens(1.5, total(3, 0, 1, 0)), tokens(44, total(4, 1, 2, 3)),
    agent("Hi"), done(), DRAIN])
write("usage_big", handshake() + [
    tokens(18446744073709551615, total(18446744073709551615, 18446744073709551615, 18446744073709551615, 18446744073709551615)),
    tokens(1, total(18446744073709551616, 0, 1, 0)),
    agent("Hi"), done(), DRAIN])
write("usage_floats", handshake() + [tokens(2, total(1.0, 0, 1, 0)), agent("Hi"), done(), DRAIN])

# Server requests are refused; the client answers with an error.
ask = lambda id: json.dumps(dict(id=id, method="item/commandExecution/requestApproval",
                                 params=dict(threadId="th1", turnId="tu1", itemId="c1")), separators=(",", ":"))
write("approval", handshake() + [ask(0), R, ask(7), R, agent("Hi"), done(), DRAIN])
write("approval_ids", handshake() + [ask("a\u00e9\"\\\n\u0001\u007f"), R, ask(None), R, ask(True), R, ask(False), R,
      ask(-9223372036854775808), R, ask(18446744073709551615), R, ask(""), R, agent("Hi"), done(), DRAIN])
write("approval_early", [R, ask(5), R, init_ok, R, R, thread_ok, R, turn_ok, agent("Hi"), done(), DRAIN])
write("approval_method_any", handshake() + ['{"id":3,"method":null}', R, '{"id":4,"method":{}}', R, agent("Hi"), done(), DRAIN])

# Notices for other threads or turns, unknown methods and other shapes.
write("ignored", handshake() + [
    delta("before"),
    note("item/agentMessage/delta", thread="th2", delta="other thread"),
    note("item/agentMessage/delta", turn="tu2", delta="other turn"),
    j(method="item/agentMessage/delta", params=dict(threadId="th1", delta="no turn")),
    j(method="item/agentMessage/delta", params=dict(turnId="tu1", delta="no thread")),
    note("item/agentMessage/delta", delta=5),
    note("item/agentMessage/delta"),
    note("some/other", x=1), "[]", "5", '"text"', "null", "true", "{}",
    '[{"method":"item/agentMessage/delta","params":{"threadId":"th1","turnId":"tu1","delta":"inside array"}}]',
    j(params=dict(threadId="th1", turnId="tu1", delta="no method")),
    note("item/agentMessage/delta", delta=""),
    done(thread="th2"), agent("Hi"), done(), DRAIN])
write("notice_before_turn", [R, init_ok, delta("early"), R, R, thread_ok, delta("still early"), R, turn_ok, agent("Hi"), done(), DRAIN])
write("answer_replaced", handshake() + [agent("first"), agent("second"),
      finished(dict(type="agentMessage", id="m2", text="third")), done(), DRAIN])
write("answer_unicode", turn(answer="caf\u00e9 \U0001f600 \u0000\u001f\"\\"))
write("answer_limit_ok", turn(answer="@BIG@"), case=dict(expand=[["@BIG@", "a", 2097152]], chunk=65536))
write("answer_limit", turn(answer="@BIG@"), case=dict(expand=[["@BIG@", "a", 2097153]], chunk=65536))
write("preview_unicode", handshake() + [delta("\u00e9\U0001f600\u2028"), delta("\\u00e9"), agent("Hi"), done(), DRAIN])
write("thread_escapes", [R, init_ok, R, R, '{"id":2,"result":{"thread":{"id":"t\\u00e9\\"\\n\\/"},"model":"m"}}', R,
      turn_ok, j(method="item/agentMessage/delta", params=dict(threadId="t\u00e9\"\n/", turnId="tu1", delta="seen")),
      j(method="item/completed", params=dict(threadId="t\u00e9\"\n/", turnId="tu1", item=dict(type="agentMessage", text="Hi"))),
      j(method="turn/completed", params=dict(threadId="t\u00e9\"\n/", turn=dict(id="tu1", status="completed"))), DRAIN])
write("duplicate_keys", [R, init_ok, R, R, '{"id":2,"result":{"thread":{"id":"a"},"thread":{"id":"th1"},"model":"x","model":"y"}}', R,
      '{"id":3,"result":{"turn":{"id":"z"}},"result":{"turn":{"id":"tu1"}}}',
      '{"method":"item/agentMessage/delta","params":{"threadId":"th1","turnId":"tu1","delta":"a","delta":"b"}}',
      '{"method":"item/agentMessage/delta","params":{"threadId":"no","turnId":"tu1","delta":"c"},"params":{"threadId":"th1","turnId":"tu1"}}',
      agent("Hi"), done(), DRAIN])
write("result_null", [R, '{"id":1,"result":null}', R, R, thread_ok, R, turn_ok, agent("Hi"), done(), DRAIN])
write("completed_exit", handshake() + [agent("Hi"), done(), "@exit 3"])
write("completed_hang", handshake() + [agent("Hi"), done(), "@hang"])
write("completed_more", handshake() + [agent("Hi"), done(), delta("after"), DRAIN])
write("prompt_unicode", turn(), case=dict(prompt="p\u00e9 \"q\" \\ \n\t\u0001\u007f\U0001f600"))
write("prompt_large", turn(), case=dict(prompt="p\u00e9\n", times=300000))
write("prompt_empty", turn(), case=dict(prompt=""))

# Tool items: started then completed.
def pair(item, **after):
    end = dict(item, **after)
    return [started(item), finished(end)]
cmd = lambda id, **kw: dict(type="commandExecution", id=id, command="ls", **kw)
tools = []
tools += pair(cmd("c1", commandActions=[dict(type="read", path="/a/b/file.txt")]), status="completed", exitCode=0, durationMs=12)
tools += pair(cmd("c2", commandActions=[dict(type="listFiles", path="dir/")]), status="completed", exitCode=0)
tools += pair(cmd("c3", commandActions=[dict(type="search", path="C:\\x\\y.rs")]), status="completed", exitCode=2, durationMs=4294967295)
tools += pair(cmd("c4", commandActions=[dict(type="unknown")]), status="completed", exitCode=0, durationMs=4294967296)
tools += pair(cmd("c5"), status="completed", exitCode=1)
tools += pair(cmd("c6", commandActions=[]), status="failed", exitCode=-1)
tools += pair(cmd("c7", commandActions=[dict(type="read", path="a?b")]), exitCode=0)
tools += pair(cmd("c8", commandActions=[dict(type="read", path="/a/" + "x" * 161)]), status="completed", exitCode=0)
tools += pair(cmd("c9", commandActions=[dict(type="read", path="/a/" + "x" * 160)]), status="declined")
tools += pair(cmd("c10", commandActions=[dict(type="read", path="/")]), status="completed", exitCode=0, durationMs=-1)
tools += pair(cmd("c11", commandActions=dict(type="read", path="/obj")), status="completed", exitCode=0, durationMs=1.5)
tools += pair(cmd("c12", commandActions=["x", dict(type="read")]), status="interrupted")
tools += pair(cmd("c13", commandActions=[dict(type="", path="p\u0007q\u202er")]), status="completed", exitCode=0)
tools += pair(cmd("c14"), status="completed", exitCode=0, success=False)
tools += pair(cmd("c15"), status="completed", exitCode=0, error=None)
tools += pair(cmd("c16"), status="completed", exitCode=0, error="bad")
tools += pair(cmd("c17", commandActions=[dict(type="read", path="f.txt")]), status="completed", exitCode=7)
tools += pair(cmd("c18"), status="cancelled", exitCode=0)
tools += pair(cmd("c19"), status="canceled")
tools += pair(cmd("c20"), status="inProgress")
tools += pair(cmd("c21"), status="error")
tools += pair(cmd("c22"), status="other", exitCode=0)
tools += pair(cmd("c23"), status=5, exitCode=0)
tools += pair(cmd("c24"), status="completed", exitCode=1.0)
tools += [l.replace('"exitCode":0', '"exitCode":-0') for l in pair(cmd("c25"), status="completed", exitCode=0)]
tools += pair(cmd("c26", commandActions={"0": dict(type="read", path="/zero.txt"), "1": dict(type="search")}), status="completed", exitCode=0)
fc = lambda id, changes, **kw: dict(type="fileChange", id=id, changes=changes, **kw)
tools += pair(fc("f1", [dict(path="/src/new.rs", kind=dict(type="add"))]), status="completed")
tools += pair(fc("f2", [dict(path="old.rs", kind=dict(type="delete"))]), status="completed")
tools += pair(fc("f3", [dict(path="a/b.rs", kind=dict(type="update"))]), status="completed")
tools += pair(fc("f4", [dict(path="a.rs"), dict(path="b.rs")]), status="completed")
tools += pair(fc("f5", []), status="failed")
tools += pair(fc("f6", "x"), status="completed")
tools += pair(fc("f7", [5]), status="completed")
tools += pair(fc("f8", [dict(path="x/" , kind=dict(type="add"))]))
tools += pair(dict(type="mcpToolCall", id="m1", tool="read_file", server="files"), status="completed")
tools += pair(dict(type="mcpToolCall", id="m2", tool="bad name", server="x" * 129), status="completed", success=False)
tools += pair(dict(type="mcpToolCall", id="m3", tool="t" * 128, server="a.b-c_d"), status="completed", error=dict(message="x"))
tools += pair(dict(type="dynamicToolCall", id="d1", tool="lookup", namespace="ns"), status="completed")
tools += pair(dict(type="dynamicToolCall", id="d2"), status="completed")
tools += pair(dict(type="collabAgentToolCall", id="a1", tool="spawn"), status="completed")
tools += pair(dict(type="collabAgentToolCall", id="a2", tool="\u00e9"), status="completed")
tools += pair(dict(type="webSearch", id="w1", query="kern"), status="completed")
tools += pair(dict(type="imageView", id="v1", path="/tmp/shot.png"), durationMs=3)
tools += pair(dict(type="imageGeneration", id="g1"), status="completed")
tools += [started(dict(type="reasoning", id="r1")), started(dict(type="commandExecution", id="")),
          started(dict(type="commandExecution")), started(dict(type="", id="e1")), started(dict(id="e2")),
          started(dict(type=5, id="e3")), started(dict(type="webSearch", id=5)),
          note("item/started"), note("item/started", item="x"), finished(dict(type="agentMessage", id="m9", text="mid"))]
write("tools", handshake() + tools + [agent("Done."), done(), DRAIN])

# Errors.
args = None
write("mismatched_turn", handshake() + [agent("Hi"), done(turn="tu9"), "@hang"])
write("turn_failed", handshake() + [agent("Hi"), done(status="failed"), "@hang"])
write("turn_interrupted", handshake() + [agent("Hi"), done(status="interrupted"), "@hang"])
write("turn_status_empty", handshake() + [agent("Hi"), done(status=""), "@hang"])
write("turn_id_missing", handshake() + [agent("Hi"), j(method="turn/completed", params=dict(threadId="th1", turn=dict(status="completed"))), "@hang"])
write("turn_not_object", handshake() + [agent("Hi"), j(method="turn/completed", params=dict(threadId="th1", turn="tu1")), "@hang"])
write("no_answer", handshake() + [delta("Hel"), done(), "@hang"])
write("answer_empty", handshake() + [agent(""), "@hang"])
write("answer_not_string", handshake() + [finished(dict(type="agentMessage", id="m1", text=5)), "@hang"])
write("init_error", [R, j(id=1, error=dict(code=1, message="no")), "@hang"])
write("thread_error", [R, init_ok, R, R, j(id=2, error=dict(code=1, message="no")), "@hang"])
write("turn_error", handshake(turn=j(id=3, error=dict(code=1, message="no"))) + ["@hang"])
write("thread_missing", [R, init_ok, R, R, j(id=2, result=dict(thread=dict(id=""))), "@hang"])
write("thread_not_object", [R, init_ok, R, R, j(id=2, result=dict(thread="th1")), "@hang"])
write("turn_missing", handshake(turn=j(id=3, result=dict(turn=dict()))) + ["@hang"])
write("unexpected_response", handshake() + [j(id=4, result=dict()), "@hang"])
write("response_id_zero", [R, j(id=0, result=dict()), "@hang"])
write("response_id_string", [R, j(id="1", result=dict()), "@hang"])
write("response_id_negative", [R, j(id=-1, result=dict()), "@hang"])
write("response_id_float", [R, '{"id":1.0,"result":{}}', "@hang"])
write("response_id_null", [R, '{"id":null,"result":{}}', "@hang"])
write("response_id_big", [R, '{"id":18446744073709551616,"result":{}}', "@hang"])
write("closed_early", handshake())
write("closed_at_start", [R])
# Lines are counted from the first reply: three replies, the padding, the
# answer and the completion make 262,144 for the last one that is read.
write("event_limit", handshake() + ["{}", agent("Hi"), done(), "@hang"], case=dict(repeat=[[7, 262140]], chunk=65536))
write("event_limit_ok", handshake() + ["{}", agent("Hi"), done(), DRAIN], case=dict(repeat=[[7, 262139]], chunk=65536))
pad = note("x", pad="@P@")
# Exactly 33,554,433 bytes of output: 32 padded lines of 1 MiB with the
# handshake replies, then the completion.
head = sum(len(l) + 1 for l in [init_ok, thread_ok, turn_ok, agent("Hi")])
line = 1048576
fill = line - len(pad) - 1 + 3
last = 33554433 - head - 31 * line
write("stream_limit_ok", handshake() + [pad, note("x", pad="@Q@"), agent("Hi"), done(), DRAIN],
      case=dict(repeat=[[7, 31]], expand=[["@P@", "p", fill], ["@Q@", "q", last - len(done()) - 1 - len(note("x", pad="@Q@")) - 1 + 3]], chunk=65536))
write("stream_limit", handshake() + [pad, note("x", pad="@Q@"), agent("Hi"), done(), "@hang"],
      case=dict(repeat=[[7, 31]], expand=[["@P@", "p", fill], ["@Q@", "q", last - len(done()) - 1 - len(note("x", pad="@Q@")) - 1 + 3 + len(done()) + 1]], chunk=65536))
write("bad_utf8", handshake() + [b'{"method":"x","params":{"a":"ok \xff"}}', "@hang"])
write("bad_utf8_long", handshake() + [b'{"method":"x","params":{"a":"\xe2\x82\xff"}}', "@hang"])
write("bad_utf8_tail", handshake() + ["@nonl", b'{"a":"\xe2\x82'])
write("bad_utf8_ignored_turn", [R, init_ok, b'{"x":"\xc0\xaf"}', "@hang"])
write("crlf", [R, init_ok + "\r", R, R, thread_ok + "\r", R, turn_ok + "\r", agent("Hi") + "\r", done() + "\r", DRAIN])
write("crlf_at_end", handshake() + [agent("Hi"), "@nonl", done() + "\r"])

# Invalid JSON ends the run with serde_json's message.
write("invalid_blank", handshake() + ["", "@hang"])
write("invalid_text", handshake() + ["not json", "@hang"])
write("invalid_truncated", handshake() + ["@nonl", '{"method":"turn/completed"'])
write("invalid_first", [R, "{", "@hang"])
write("invalid_trailing", handshake() + [agent("Hi") + " x", "@hang"])
write("invalid_crlf", handshake() + ['{"id":4,]\r', "@hang"])
write("invalid_deep", handshake() + ["[" * 128, "@hang"])
write("invalid_number", [R, '{"id":1,"result":1e999}', "@hang"])
write("invalid_escape", handshake() + ['{"method":"x\\q"}', "@hang"])
write("invalid_surrogate", handshake() + ['{"method":"\\ud800"}', "@hang"])
write("invalid_control", handshake() + ['{"method":"a\tb"}', "@hang"])
write("invalid_column", handshake() + ['{"method":"\u00e9\u65e5", x}', "@hang"])
write("invalid_after_answer", handshake() + [agent("Hi"), "[1,]", "@hang"])
write("deep_ok", handshake() + ["[" * 127 + "]" * 127, '{"x":' + "[" * 126 + "]" * 126 + "}", agent("Hi"), done(), DRAIN])
# serde_json writes a binary64 id again as its shortest round-trip decimal.
write("approval_id_float", handshake() + ['{"id":1.5,"method":"x"}', R, agent("Hi"), done(), DRAIN])
FLOAT_IDS = ["1.5", "-0", "-0.0", "0.0", "1e2", "1E+2", "0.1e1", "100.0", "18446744073709551616",
          "-9223372036854775809", "1e16", "1e15", "123456789012345678901234567890", "0.00001", "0.000001",
          "5e-324", "1.7976931348623157e308", "2.5e-7", "1.00000000000000011102230246251565404236316680908203125",
          "9007199254740993.0", "0.30000000000000004", "3.0000000000000004e-1", "1e-400", "-1e-400",
          "123.456e-2", "1" + "0" * 30 + ".5", "0." + "0" * 20 + "1", "-2.5E-0",
          "0.3", "0.7", "0.009", "1.7", "12e-1"]
write("approval_id_floats", handshake() + [x for f in FLOAT_IDS for x in ('{"id":' + f + ',"method":"x"}', R)]
      + [agent("Hi"), done(), DRAIN])
# The Kern runner refuses ids it cannot quote back exactly.
refuse = dict(kern="refuse")
write("approval_id_object", handshake() + ['{"id":{"b":1,"a":[2]},"method":"x"}', R, agent("Hi"), done(), DRAIN], case=refuse)

# Cancellation through execute: before the start, or once the fake waits.
hang = dict(cancel="hung")
write("cancel_before", turn(), case=dict(cancel="before"))
write("cancel_handshake", [R, "@hang"], case=hang)
write("cancel_turn", handshake() + [tokens(9, total(9, 0, 1, 0)), delta("Hel"), "@hang"], case=hang)
write("cancel_answer", handshake() + [agent("Hi"), "@hang"], case=hang)
write("cancel_settle", handshake() + [agent("Hi"), done(), "@hang"], case=hang)
write("cancel_approval", handshake() + [ask(9), R, "@hang"], case=hang)
