#!/usr/bin/env python3
"""Write the Claude Code stream-json transcripts in transcripts/.

Each NAME.jsonl is what fake/claude replays on standard output, and
NAME.case its arguments, prompt and behavior (see fake/claude). The events
come from Rust, never from this script:
`P3_KERN_REFERENCE=write cargo test --lib kern_reference` writes them to
reference/. Pass another folder to write there instead.
"""
import json, os, sys
HERE = os.path.dirname(os.path.realpath(__file__))
out = sys.argv[1] if len(sys.argv) > 1 else os.path.join(HERE, "transcripts")
os.makedirs(out, exist_ok=True)

def j(**kw):
    return json.dumps(kw, separators=(",", ":"), ensure_ascii=False)

def write(name, lines, case=None, raw=None, newline=True):
    data = raw if raw is not None else ("\n".join(lines) + ("\n" if newline else "")).encode()
    with open(f"{out}/{name}.jsonl", "wb") as f:
        f.write(data)
    if case is not None:
        with open(f"{out}/{name}.case", "w") as f:
            json.dump(case, f, indent=1, ensure_ascii=False)
            f.write("\n")

init = j(type="system", subtype="init", session_id="s1", model="claude-sonnet-test", tools=["Read", "Bash"])
start = lambda usage: j(type="stream_event", session_id="s1", parent_tool_use_id=None,
                         event=dict(type="message_start", message=dict(id="m1", usage=usage)))
delta = lambda text: j(type="stream_event", event=dict(type="content_block_delta", index=0, delta=dict(type="text_delta", text=text)))
def result(text="Hello there.", **kw):
    base = dict(type="result", subtype="success", is_error=False, duration_ms=1200, result=text, session_id="s1")
    base.update(kw)
    return j(**base)
usage = dict(input_tokens=3, cache_creation_input_tokens=10, cache_read_input_tokens=100, output_tokens=7)
spent = {"claude-sonnet-test": dict(inputTokens=3, outputTokens=7, cacheReadInputTokens=100, cacheCreationInputTokens=10, costUSD=0.0123)}

write("basic", [
    init,
    start(usage),
    j(type="stream_event", event=dict(type="content_block_start", index=0, content_block=dict(type="text", text=""))),
    delta("Hello"), delta(" there."),
    j(type="assistant", message=dict(id="m1", role="assistant", content=[dict(type="text", text="Hello there.")])),
    result(usage=usage, modelUsage=spent, total_cost_usd=0.0123),
])

def tool_use(name, id, **inp):
    return dict(type="tool_use", id=id, name=name, input=inp)
def assistant(*parts):
    return j(type="assistant", message=dict(role="assistant", content=list(parts)))
def user(*parts, **kw):
    return j(type="user", message=dict(role="user", content=list(parts)), **kw)
def tool_result(id, **kw):
    return dict(type="tool_result", tool_use_id=id, content="ok", **kw)

write("tools", [
    init,
    assistant(dict(type="text", text="Reading."), tool_use("Read", "toolu_1", file_path="/home/x/src/main.rs")),
    user(tool_result("toolu_1"), tool_use_result=dict(type="text", file=dict(filePath="/home/x/src/main.rs"))),
    assistant(tool_use("Bash", "toolu_2", command="false")),
    user(tool_result("toolu_2"), tool_use_result=dict(stdout="", stderr="", exitCode=1, interrupted=False)),
    assistant(tool_use("Bash", "toolu_3", command="true")),
    user(tool_result("toolu_3"), tool_use_result=dict(exitCode=0, interrupted=False)),
    assistant(tool_use("Bash", "toolu_4", command="sleep 9")),
    user(tool_result("toolu_4", is_error=True), tool_use_result=dict(interrupted=True, exitCode=1)),
    assistant(tool_use("Grep", "toolu_5", pattern="x")),
    user(tool_result("toolu_5", is_error=True)),
    assistant(tool_use("Edit", "toolu_6", file_path="/a/b/c.rs?x=1")),
    assistant(tool_use("Write", "toolu_7", file_path="C:\\work\\notes.txt")),
    assistant(tool_use("edit", "toolu_8", file_path="/a/" + "x" * 161)),
    assistant(tool_use("write", "toolu_9", file_path="/a/" + "é" * 80)),
    assistant(tool_use("read", "toolu_10", file_path="/a/dir/")),
    assistant(tool_use("Read", "toolu_11", file_path=7)),
    assistant(tool_use("Read", "toolu_12", file_path="/a/b#c")),
    assistant(tool_use("Read", "toolu_13", file_path="/a/\u202ered\u0007.txt")),
    assistant(tool_use("Bash", "toolu_14", file_path="/a/b.txt")),
    assistant(tool_use("\u3000 Web\u202eSearch\u0000\t\n", "toolu_15")),
    assistant(tool_use("x" * 250 + "\u00e9\u00e9\u00e9\u00e9\u00e9\u00e9\u00e9\u00e9" + " tail", "toolu_16")),
    assistant(tool_use("\u2066\u2067\u2068\u2069\u202a\u202b\u202c\u202d\u0085\u009f\u007f", "toolu_17")),
    assistant("a string part", 5, None, [1], dict(type="tool_result", tool_use_id="x"), dict(type="text", text="x"),
              tool_use("Task", "toolu_18", description="sub")),
    user(tool_use("Read", "toolu_19", file_path="/x/y")),
    assistant(tool_result("toolu_20")),
    user("plain", tool_result("toolu_21"), tool_result("toolu_22"), tool_use_result=dict(exitCode=-3)),
    user(tool_result("toolu_23"), tool_use_result=dict(exitCode=0, interrupted="yes")),
    user(tool_result("toolu_24", is_error="true"), tool_use_result=dict(exitCode=2.0)),
    user(tool_result("toolu_25"), tool_use_result=[1, 2]),
    user(tool_result("toolu_26"), tool_use_result=dict(exitCode=9223372036854775808)),
    user(tool_result("toolu_27"), tool_use_result=dict(exitCode=-9223372036854775808)),
    j(type="assistant", message=dict(content="not an array")),
    j(type="assistant", message=[dict(type="tool_use", id="no", name="no")]),
    j(type="user", content=[tool_result("no")]),
    result("Done with tools."),
])

write("tool_missing_name", [init, assistant(dict(type="tool_use", id="toolu_1")), result()])
write("tool_missing_id", [init, assistant(dict(type="tool_use", name="Read", input={})), result()])
write("tool_empty_name", [init, assistant(dict(type="tool_use", name="", id="toolu_1")), result()])
write("tool_result_no_id", [init, user(dict(type="tool_result", tool_use_id=5)), result()])

write("usage_models", [
    init, start(usage), delta("Hi"),
    result("Hi", usage=usage, total_cost_usd=1.5, modelUsage={
        "zeta": dict(inputTokens=1, outputTokens=2, costUSD=0.5),
        "alpha": dict(inputTokens=10, outputTokens=20, cacheReadInputTokens=30, cacheCreationInputTokens=40, costUSD=1),
        "mid": dict(inputTokens=5),
        "beta": dict(inputTokens=1, outputTokens=1, costUSD=-0.5),
        "Beta": dict(inputTokens=2, outputTokens=2, costUSD="0.5"),
        "\u00e9t\u00e9": dict(inputTokens=3, outputTokens=3, costUSD=1e-7),
        "gamma": 5,
        "delta": dict(inputTokens=1.0, outputTokens=1),
        "eps": dict(inputTokens=4, outputTokens=4, cacheReadInputTokens=-1, costUSD=None),
        "z1": dict(inputTokens=18446744073709551615, outputTokens=0, costUSD=123456789012345678901234567890),
    }),
])
write("usage_duplicates", [], raw=(init + "\n" + '{"type":"result","subtype":"success","result":"ok","modelUsage":{"b":{"inputTokens":1,"outputTokens":1},"a":{"inputTokens":2,"outputTokens":2,"costUSD":0.25},"b":{"inputTokens":3,"outputTokens":3,"costUSD":0.75},"\\u0061":{"inputTokens":4,"outputTokens":4}},"modelUsage":{"c":{"inputTokens":9,"outputTokens":9},"a":{"inputTokens":5,"outputTokens":5},"\\u0061":{"inputTokens":6,"outputTokens":6,"costUSD":2}}}\n').encode())
write("usage_totals", [
    start(usage), delta("Hi"),
    result("Hi", usage=usage, total_cost_usd=0.0123),
], case=dict(args=["-p", "--model", "claude-opus-test"]))
write("usage_init_model", [
    j(type="system", subtype="init", model="m" * 150 + "\u00e9" * 60 + "\U0001f600"),
    result("Hi", usage=dict(input_tokens=1, output_tokens=2), total_cost_usd=0),
], case=dict(args=["-p", "--model", "requested", "--effort", "high"]))
write("usage_init_not_string", [
    j(type="system", subtype="init", model=5),
    j(type="system", subtype="other", model="ignored"),
    j(type="system", model="ignored too"),
    result("Hi", usage=dict(input_tokens=1, output_tokens=2, cache_read_input_tokens=5), total_cost_usd=-1),
], case=dict(args=["-p", "--effort", "x", "--model", "kept"]))
write("usage_null", [result("Hi", usage=None, total_cost_usd="0.1")], case=dict(args=["-p", "--model", "m1"]))
write("usage_partial", [result("Hi", usage=dict(input_tokens=1), total_cost_usd=0.000001)])
write("usage_not_object", [result("Hi", usage=[1, 2], total_cost_usd=2.5e-6)])
write("usage_absent", [result("Hi", total_cost_usd=0.5)])
write("usage_fallback", [result("Hi", modelUsage={"x": dict(inputTokens=1)}, usage=dict(input_tokens=4, output_tokens=5), total_cost_usd=0.25)])
write("usage_model_list", [result("Hi", modelUsage=[dict(inputTokens=1, outputTokens=1)], usage=dict(input_tokens=4, output_tokens=5))])
write("usage_many_models", [result("Hi", modelUsage={f"m{i:02d}": dict(inputTokens=i, outputTokens=i, costUSD=i / 100) for i in range(20, 0, -1)})])
write("usage_ninth", [result("Hi", modelUsage={**{f"a{i}": dict(inputTokens=i) for i in range(8)}, "b": dict(inputTokens=1, outputTokens=1)}, usage=dict(input_tokens=7, output_tokens=8))])

costs = ["0.1", "0.3", "1e-7", "1E-7", "1e+2", "0.000001", "4.9e-324", "5e-324", "1e-400", "2.2250738585072014e-308",
         "123456789012345678901234567890", "18446744073709551616", "18446744073709551615", "1844674407370955161.5",
         "18446744073709551619.5", "0.30000000000000004", "1.7976931348623157e308", "9007199254740993", "-0", "-0.0",
         "-1", "1e22", "1e23", "123.456e-5", "0e99999999999", "1e-99999999999", "100000000000000000000000e-300",
         "0.1234567890123456789012345678", "3.14159265358979323846264338327950288", "1e308", "0.5e-307", "1.5", "2.5e-6",
         "7.0e-10", "999999.9999999999", "1000000.0000000001", "12345678901234567890.123e-10", "0.00000000000000000000000000001e30"]
write("costs", [result("Hi", modelUsage={}, usage=dict(input_tokens=1, output_tokens=1))] if False else [], raw=(
    "\n".join('{"type":"result","subtype":"success","result":"ok","usage":{"input_tokens":1,"output_tokens":1},"total_cost_usd":%s}' % c
              for c in costs[:1]) + "\n").encode())
# one transcript per cost would stop at the first result; put every cost in one modelUsage object instead
mu = ",".join('"c%02d":{"inputTokens":1,"outputTokens":1,"costUSD":%s}' % (i, c) for i, c in enumerate(costs[:8]))
lines = []
for k in range(0, len(costs), 8):
    mu = ",".join('"c%02d":{"inputTokens":1,"outputTokens":1,"costUSD":%s}' % (i, c) for i, c in enumerate(costs[k:k + 8], start=k))
    lines.append(mu)
for n, mu in enumerate(lines):
    write(f"costs_{n}", [], raw=('{"type":"result","subtype":"success","result":"ok","modelUsage":{%s}}\n' % mu).encode())
os.remove(f"{out}/costs.jsonl")
write("cost_overflow", [], raw=b'{"type":"result","subtype":"success","result":"ok","total_cost_usd":1e99999999999}\n')
write("cost_too_large", [], raw=b'{"type":"result","subtype":"success","result":"ok","total_cost_usd":1.8e308}\n')

write("failed_turn", [init, delta("partial"), result("Error", subtype="error_max_turns")])
write("is_error", [init, result("Credit balance is too low", is_error=True)])
write("is_error_not_bool", [init, result("fine", is_error="true", usage=dict(input_tokens=1, output_tokens=1))])
write("missing_subtype", [j(type="result", result="x", is_error=True)])
write("data_after_result", [result("Hi"), assistant(dict(type="text", text="more"))])
write("system_after_result", [result("Hi", usage=None), j(type="system", subtype="init", model="late"), j(type="command_lifecycle", x=1), "", "  "])
write("unknown_after_result", [result("Hi"), j(type="stream_event", event=dict(type="message_stop"))])
write("result_twice", [result("one"), result("two")])
write("no_result", [init, start(usage), delta("Hello")])
write("empty_stream", [], raw=b"")
write("only_blank", [], raw=b"\n \n\t\r\n")
write("invalid_json", [init, '{"type":', result()])
write("trailing_garbage", [init, result() + " x"])
write("trailing_comma", [init, '{"type":"system",}'])
write("missing_type", [j(subtype="x")])
write("empty_type", [j(type="")])
write("type_not_string", [j(type=5)])
write("top_array", [json.dumps([json.loads(result())])])
write("top_string", ['"result"'])
write("top_number", ["17"])
write("top_null", ["null"])
write("unknown_types", [j(type="rate_limit_event", info={}), j(type="stream_event", event=dict(type="ping")), j(type="assistant"), j(type="user", message=None), result()])

ws = ["", " ", "\t", "\u000b", "\u000c", "\u0085", "\u00a0", "\u1680", "\u2000", "\u200a", "\u2028", "\u2029", "\u202f", "\u205f", "\u3000", " \u3000 \t"]
write("blank_lines", [], raw=("\n".join(ws + [init, "", start(usage) + "\r", "\r", "\r\r", delta("a") + "\r", result()]) + "\r\n").encode())
write("not_blank", [], raw=("\u200b\n" + result() + "\n").encode())
write("feff_line", [], raw=("\ufeff" + result() + "\n").encode())
write("cr_inside", [], raw=(init + "\r\r\n" + result() + "\n").encode())
write("no_trailing_newline", [init, delta("x"), result("tail")], newline=False)
write("trailing_cr_at_end", [], raw=(result() + "\r").encode())
write("context_twice", [
    start(dict(input_tokens=5)),
    start(dict(input_tokens=6)),
    result("Hi"),
])
write("context_late", [
    start(dict(output_tokens=1)),
    start(dict(input_tokens=1.0)),
    start(dict(input_tokens=-1)),
    j(type="stream_event", event=dict(type="message_start", message=dict(usage=[1]))),
    j(type="stream_event", event=dict(type="message_start", message="x")),
    j(type="stream_event", event=dict(type="message_start")),
    start(dict(input_tokens=18446744073709551615, cache_read_input_tokens=1)),
    start(dict(input_tokens=18446744073709551614, cache_read_input_tokens=1, cache_creation_input_tokens=0)),
    start(dict(input_tokens=1)),
    result("Hi"),
])
write("context_parts", [
    start(dict(input_tokens=1, cache_creation_input_tokens="5", cache_read_input_tokens=2.5)),
    result("Hi"),
])
write("start_with_delta", [
    j(type="stream_event", event=dict(type="message_start", message=dict(usage=dict(output_tokens=1)), delta=dict(type="text_delta", text="lost"))),
    j(type="stream_event", event=dict(type="message_start", message=dict(usage=dict(input_tokens=2)), delta=dict(type="text_delta", text="also lost"))),
    j(type="stream_event", event=dict(type="message_start", message=dict(usage=dict(input_tokens=3)), delta=dict(type="text_delta", text="kept"))),
    j(type="stream_event", event=dict(delta=dict(type="text_delta"))),
    j(type="stream_event", event=dict(delta=dict(type="text_delta", text=5))),
    j(type="stream_event", event=dict(delta=dict(type="text_delta", text=""))),
    j(type="stream_event", event=dict(delta=dict(type="thinking_delta", thinking="private"))),
    j(type="stream_event", delta=dict(type="text_delta", text="top level")),
    j(type="stream_event", event=[dict(delta=dict(type="text_delta", text="array"))]),
    result("Hi"),
])
write("unicode", [
    delta("caf\u00e9 "), delta("\U0001f600 "), delta("\u0000\u0001\u001f\u007f\u0080\u2028 "),
    '{"type":"stream_event","event":{"delta":{"type":"text_delta","text":"\\ud83d\\ude00 \\u00e9 \\" \\\\ \\/ \\b\\f\\n\\r\\t"}}}',
    result("r\u00e9sum\u00e9 \U0001f600\n\t\"quoted\"\\"),
])
write("bad_surrogate", [init, '{"type":"stream_event","event":{"delta":{"type":"text_delta","text":"\\ud800"}}}', result()])
write("nul_reply", [result("ok\u0000")])
write("blank_reply", [result(" \u3000\u2028\n\t")])
write("empty_result", [result("")])
write("result_not_string", [j(type="result", subtype="success", result=5)])
write("bad_utf8", [], raw=(init + "\n").encode() + b'{"type":"system","x":"\xff"}\n' + (result() + "\n").encode())
write("bad_utf8_blank", [], raw=b"  \xa0\n" + (result() + "\n").encode())
write("bad_utf8_tail", [], raw=(result() + "\n").encode() + b"\xe2\x82")
write("deep_ok", [], raw=(result()[:-1] + ',"x":' + "[" * 126 + "]" * 126 + "}\n").encode())
write("deep_bad", [], raw=(result()[:-1] + ',"x":' + "[" * 127 + "]" * 127 + "}\n").encode())
write("duplicate_keys", [], raw=b'{"type":"assistant","type":"result","subtype":"error","subtype":"success","result":"first","result":"second","is_error":true,"is_error":false}\n')
write("number_forms", [], raw=b'{"type":"system","a":-0,"b":1e5,"c":-1.5E-3,"d":123456789012345678901234567890,"e":0.0}\n' + (result() + "\n").encode())
write("bad_numbers", [], raw=b'{"type":"system","a":01}\n')
write("bad_numbers_2", [], raw=b'{"type":"system","a":1.}\n')
write("bad_numbers_3", [], raw=b'{"type":"system","a":-}\n')
write("bad_numbers_4", [], raw=b'{"type":"system","a":1e}\n')

# Generated sizes: the fake expands markers and repeats lines.
big = result("@BIG@")
write("reply_limit_ok", [big], case=dict(expand=[["@BIG@", "a", 2097152]], chunk=65536))
write("reply_limit", [big], case=dict(expand=[["@BIG@", "a", 2097153]], chunk=65536))
write("preview_limit_ok", [delta("@A@"), delta("@B@"), result()], case=dict(expand=[["@A@", "x", 1048576], ["@B@", "y", 1048576]], chunk=65536))
write("preview_limit", [delta("@A@"), delta("@B@"), delta(""), result()], case=dict(expand=[["@A@", "x", 1048576], ["@B@", "y", 1048577]], chunk=65536))
write("preview_limit_empty", [delta("@A@"), delta(""), result()], case=dict(expand=[["@A@", "x", 2097152]], chunk=65536))
write("many_events_ok", ["", result()], case=dict(repeat=[[0, 262142]], chunk=65536))
write("many_events_last", ["", result()], case=dict(repeat=[[0, 262143]], chunk=65536))
write("too_many_events", ["", result()], case=dict(repeat=[[0, 262144]], chunk=65536))
write("too_many_events_eof", [""], case=dict(repeat=[[0, 262144]], chunk=65536), newline=False)
pad = '{"type":"system","pad":"@P@"}'
# 33,554,432 bytes: 32 lines of 1,048,576 bytes each, the last one a result.
line = 1048576
fill = line - len(pad) - 1 + 3
res = result("@R@")
write("stream_limit_ok", [pad, res], case=dict(repeat=[[0, 31]], expand=[["@P@", "p", fill], ["@R@", "r", line - len(res) - 1 + 3]], chunk=65536))
write("stream_limit", [pad, res], case=dict(repeat=[[0, 31]], expand=[["@P@", "p", fill], ["@R@", "r", line - len(res) - 1 + 4]], chunk=65536))
write("stream_limit_line", [pad, res], case=dict(repeat=[[0, 31]], expand=[["@P@", "p", fill], ["@R@", "r", line - len(res) - 1 + 4]], chunk=65536), newline=False)
write("stream_limit_tail", [pad, res], case=dict(repeat=[[0, 31]], expand=[["@P@", "p", fill], ["@R@", "r", line - len(res) - 1 + 5]], chunk=65536), newline=False)
write("stream_limit_cut", [pad, res], case=dict(repeat=[[0, 31]], expand=[["@P@", "p", fill], ["@R@", "r", line - len(res) - 1 + 400]], chunk=65536))
write("content_limit", [], raw=(
    '{"type":"assistant","message":{"content":[@T@' + json.dumps(tool_use("Read", "toolu_last", file_path="/a"), separators=(",", ":")) + "," +
    ",".join([json.dumps(tool_use("Read", "toolu_past"), separators=(",", ":"))] * 3) + "]}}\n" + result() + "\n").encode(),
    case=dict(expand=[["@T@", '{"type":"text"},', 4095]]))

write("exit_failure", [init, result()], case=dict(exit=3, stderr="something went wrong\n"))
write("killed", [init, result()], case=dict(signal=9))
write("exit_after_error", [init, result(subtype="error_during_execution")], case=dict(exit=1))
write("refused", [init, result()], case=dict(stderr="note\r\npermission required: Bash(rm -rf /tmp/x) cannot ask for approval in this mode\nlater\n"))
write("refused_lossy", [init, result()], case=dict(stderr="\npermission required: " + "\u00e9" * 450 + " cannot ask for approval"))
write("refused_not_first", [init, result()], case=dict(stderr=" permission required: x cannot ask for approval\npermission required: y\n"))
write("big_stderr_ok", [init, result()], case=dict(diag=["e", 8388608], chunk=65536))
write("big_stderr", [init, result()], case=dict(diag=["e", 8388609], chunk=65536))
write("prompt_unread", [init, result()], case=dict(unread=True, prompt="@", times=1048576))
write("prompt_large", [init, result()], case=dict(prompt="p\u00e9\n", times=300000))
write("prompt_empty", [init, result()], case=dict(prompt=""))

# Cancellation: the fake writes its lines and waits; the turn is cancelled
# once it waits (or before the run starts) and the provider group is killed.
hang = dict(hang=True, cancel="hung")
write("cancel_before", [init, result()], case=dict(cancel="before"))
write("cancel_silent", [], case=hang, newline=False)
write("cancel_reply", [init, start(usage), delta("Hel"), delta("lo")], case=hang)
write("cancel_tool", [init, assistant(tool_use("Bash", "toolu_wait", command="sleep 9"))], case=hang)
write("cancel_partial", [init, delta("Hel")], case=hang, newline=False)
write("cancel_after_result", [init, delta("Hi"), result("Hi")], case=hang)
write("cancel_stderr", [init, delta("Hi")], case=dict(hang=True, cancel="hung", stderr="permission required: x cannot ask for approval\n"))
