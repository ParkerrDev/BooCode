#!/usr/bin/env python3
"""Write transcripts/models: requests that check the model lists P3 reads
from Codex's app server (Profile::codex_catalog) and from OpenCode
(Profile::opencode_models).

Usage: models_inputs.py [DIR]

Each NAME.case holds one request with `op` models, as account_inputs.py
writes them: `command` is the profile's command, `args` its arguments and
`home` its account folder. `account` holds the scripts fake/launch plays:
`app-server` for Codex, `models` and `model.list` for OpenCode, and
`model.list#N` for the Nth try of `opencode api model.list`. `unlink`
names the programs to take out of BASE/bin first. A few cases wait for a
time limit, so the whole set takes about twelve seconds.
"""
import json
import os
import shutil
import sys

here = os.path.dirname(os.path.realpath(__file__))
out = sys.argv[1] if len(sys.argv) > 1 else os.path.join(here, "transcripts", "models")
READ = {"do": "read"}
HANG = {"do": "hang"}
INIT = '{"id":1,"result":{"userAgent":"codex/0.0"}}'
LEVELS = ["none", "minimal", "low", "medium", "high", "xhigh", "max", "ultra", "persistent"]


def case(file, command, account, **fields):
    spec = {"op": "models", "command": command, "account": account}
    spec.update(fields)
    with open(os.path.join(out, file + ".case"), "w", encoding="utf-8") as f:
        json.dump(spec, f, ensure_ascii=False, indent=1)
        f.write("\n")


def line(value):
    return json.dumps(value, ensure_ascii=False, separators=(",", ":"))


def raw(text):
    return {"do": "raw", "hex": text.encode("utf-8", "surrogateescape").hex()}


def exit(status):
    return {"do": "exit", "status": status}


# ---- Codex ----

def efforts(*names):
    return [{"reasoningEffort": n} for n in names]


def row(ident, label=None, **fields):
    value = {
        "model": ident,
        "displayName": label if label is not None else ident.upper(),
        "hidden": False,
        "supportedReasoningEfforts": efforts("low", "medium", "high"),
        "defaultReasoningEffort": "medium",
        "isDefault": False,
    }
    value.update(fields)
    return value


def page(ident, rows, cursor=None, **extra):
    result = {"data": rows, "nextCursor": cursor}
    result.update(extra)
    return line({"id": ident, "result": result})


def codex(file, *steps, **fields):
    """Codex's app server: the handshake, then the steps."""
    case("codex_" + file, "codex", {"app-server": [READ, INIT, READ] + list(steps)}, **fields)


def listed(file, rows, **fields):
    """One page holding `rows`, read after the request."""
    codex(file, READ, page(2, rows), **fields)


def without(value, key):
    value = dict(value)
    del value[key]
    return value


def codex_rows():
    listed("basic", [row("gpt-5.2", "GPT-5.2", isDefault=True), row("gpt-5.2-mini", "GPT-5.2 Mini")])
    listed("empty", [])
    listed("hidden_true", [row("a", hidden=True), row("b")])
    listed("hidden_missing", [without(row("a"), "hidden"), row("b")])
    listed("hidden_null", [row("a", hidden=None), row("b")])
    listed("hidden_string", [row("a", hidden="false"), row("b")])
    listed("model_missing", [without(row("a"), "model"), row("b")])
    listed("model_number", [row("a", model=5), row("b")])
    listed("model_ids", [row(m) for m in [
        "bad id", "-x", "a..b", "a.b", "x" * 192, "y" * 193, "é", "a:b@c+d#e/f_g-h.i", "", "a!", "9z", "A",
        "Ω", "a\u0000", "a/b"]])
    listed("label_missing", [without(row("a"), "displayName"), row("b")])
    listed("label_null", [row("a", label=None, displayName=None), row("b")])
    listed("label_number", [row("a", displayName=7), row("b")])
    listed("label_controls", [row("a", "x\u0000y\u001fz\u007f\u0080\u0085\u009f w​\n\t")])
    listed("label_96", [row("a", "é" * 96), row("b", "é" * 97), row("c", "a" * 95 + "\u0000" + "bc")])
    listed("label_quotes", [row("a", 'say "hi" \\ /   😀')])
    listed("label_empty", [row("a", "")])
    listed("efforts_missing", [without(row("a"), "supportedReasoningEfforts"), row("b")])
    listed("efforts_null", [row("a", supportedReasoningEfforts=None), row("b")])
    listed("efforts_object", [row("a", supportedReasoningEfforts={"reasoningEffort": "low"}), row("b")])
    listed("efforts_all", [row("a", supportedReasoningEfforts=efforts(*LEVELS))])
    listed("efforts_odd", [row("a", supportedReasoningEfforts=[
        None, 5, "low", [], {}, {"reasoningEffort": None}, {"reasoningEffort": 3}, {"reasoningEffort": "Low"},
        {"reasoningEffort": "extreme"}, {"reasoningEffort": " low"}, {"reasoningEffort": "high", "x": 1},
        {"effort": "max"}, {"reasoningEffort": "off"},
        {"reasoningEffort": "low"}])])
    listed("efforts_12", [row("a", supportedReasoningEfforts=efforts(*(LEVELS + ["low", "high", "max"])))])
    listed("efforts_13", [row("a", supportedReasoningEfforts=efforts(*(LEVELS + ["low", "high", "max", "none"])))])
    listed("efforts_later", [row("a", supportedReasoningEfforts=efforts(*(["bad"] * 20 + LEVELS + LEVELS)))])
    listed("efforts_empty", [row("a", supportedReasoningEfforts=[])])
    listed("default_missing", [without(row("a"), "defaultReasoningEffort"), row("b")])
    listed("default_number", [row("a", defaultReasoningEffort=1), row("b")])
    listed("default_filtered", [row("a", defaultReasoningEffort="x-high 2"), row("b", defaultReasoningEffort="médium"),
                                row("c", defaultReasoningEffort="a" * 30), row("d", defaultReasoningEffort="")])
    listed("preferred", [row("a", isDefault=True), row("b", isDefault="true"), row("c", isDefault=1),
                         without(row("d"), "isDefault"), row("e", isDefault=None)])
    listed("rows_odd", [None, 5, "x", [], [row("a")], True, row("b")])
    codex("rows_repeated_key", READ,
          '{"id":2,"result":{"data":[{"model":"a","model":"b","displayName":"A","hidden":false,'
          '"supportedReasoningEfforts":[],"defaultReasoningEffort":"low"}],"nextCursor":null}}')
    codex("rows_spaces", READ,
          ' {"id" : 2 , "result" : { "data" : [ { "model" : "a" , "displayName" : "A" , "hidden" : false ,'
          ' "supportedReasoningEfforts" : [ { "reasoningEffort" : "low" } ] , "defaultReasoningEffort" : "low" } ] } } \r')
    listed("rows_nested", [row("a", extra={"deep": [[[{"x": [1, 2, {"y": "]"}]}]]]}, displayName="A]},{\"model\":\"z\"")])
    listed("same_model_twice", [row("a", "First"), row("a", "Second")])
    listed("rows_256", [row(f"m{i}") for i in range(256)])
    listed("rows_300", [row(f"m{i}") for i in range(300)])
    listed("rows_hidden_first", [row(f"h{i}", hidden=True) for i in range(256)] + [row("late")])


def codex_pages():
    codex("cursor", READ, page(2, [row("a")], "next"), READ, page(3, [row("b")]))
    codex("cursor_escaped", READ, page(2, [row("a")], 'a"b\\c/é\u0001\u007f 😀'), READ, page(3, [row("b")]))
    codex("cursor_empty", READ, page(2, [row("a")], ""), READ, page(3, [row("b")], None))
    codex("cursor_number", READ, page(2, [row("a")], 5), READ, page(3, [row("b")]))
    codex("cursor_missing", READ, line({"id": 2, "result": {"data": [row("a")]}}), READ, page(3, [row("b")]))
    codex("cursor_long", READ, page(2, [row("a")], "c" * 100000 + "\n"), READ, page(3, [row("b")]))
    steps = []
    for i in range(16):
        steps += [READ, page(2 + i, [row(f"p{i}")], f"c{i}")]
    codex("pages_16", *steps)
    steps = []
    for i in range(15):
        steps += [READ, page(2 + i, [row(f"p{i}")], f"c{i}")]
    codex("pages_15_then_end", *(steps + [READ, page(17, [row("last")])]))
    codex("pages_255_more", READ, page(2, [row(f"m{i}") for i in range(255)], "more"), READ,
          page(3, [row(f"n{i}") for i in range(10)], "again"), READ, page(4, [row("never")]))
    codex("pages_256_stop", READ, page(2, [row(f"m{i}") for i in range(256)], "more"), READ, page(3, [row("never")]))
    codex("pages_full_twice", READ, page(2, [row(f"m{i}") for i in range(200)], "more"), READ,
          page(3, [row(f"n{i}") for i in range(256)], "again"))
    codex("pages_args", READ, page(2, [row("a")], "more"), READ, page(3, [row("b")]), args=["--model", "x"])


def codex_results():
    codex("result_null", READ, line({"id": 2, "result": None}))
    codex("result_array", READ, line({"id": 2, "result": [row("a")]}))
    codex("result_missing", READ, line({"id": 2, "error": {"message": "no"}}))
    codex("data_missing", READ, line({"id": 2, "result": {"items": []}}))
    codex("data_null", READ, line({"id": 2, "result": {"data": None}}))
    codex("data_object", READ, line({"id": 2, "result": {"data": {"model": "a"}}}))
    codex("data_string", READ, line({"id": 2, "result": {"data": "[]"}}))
    codex("data_repeated", READ, '{"id":2,"result":{"data":5,"data":[]}}')
    codex("answer_with_method", READ, line({"id": 2, "method": "x", "result": {"data": [row("z")]}}), page(2, [row("a")]))
    codex("answer_string_id", READ, line({"id": "2", "result": {"data": [row("z")]}}), page(2, [row("a")]))
    codex("answer_float_id", READ, line({"id": 2.0, "result": {"data": [row("z")]}}), page(2, [row("a")]))
    codex("answer_after_noise", READ, "[]", "5", '"x"', line({"method": "note"}), page(2, [row("a")]))
    codex("closed", READ, exit(0))
    codex("closed_mid_page", READ, raw('{"id":2,"result":{"data":['))
    codex("not_json", READ, "hello")
    codex("bad_utf8", READ, raw('{"id":2,"result":{"data":[],"x":"\udcff"}}\n'))
    codex("crlf", READ, raw(page(2, [row("a")]) + "\r\n"))
    codex("noise_256", READ, {"do": "repeat", "line": '{"method":"note"}', "count": 256}, page(2, [row("a")]))
    codex("noise_255", READ, {"do": "repeat", "line": '{"method":"note"}', "count": 255}, page(2, [row("a")]))
    done = line({"method": "account/login/completed", "params": {"loginId": "x", "success": True}})
    codex("completions_16", READ, {"do": "repeat", "line": done, "count": 16}, page(2, [row("a")]))
    codex("completions_17", READ, {"do": "repeat", "line": done, "count": 17}, page(2, [row("a")]))
    codex("deep_127", READ, '{"id":2,"result":{"data":[],"x":' + "[" * 125 + "]" * 125 + "}}")
    codex("deep_128", READ, '{"id":2,"result":{"data":[],"x":' + "[" * 126 + "]" * 126 + "}}")
    codex("held_after", READ, page(2, [row("a")]), HANG)
    codex("exits_after", READ, page(2, [row("a")]), exit(3))


def codex_starts():
    listed("home", [row("a")], home="@BASE@/home")
    listed("home_file", [row("a")], home="@BASE@/file")
    listed("home_missing", [row("a")], home="@BASE@/missing")
    listed("missing_program", [row("a")], unlink=["codex"])
    case("codex_start_closed", "codex", {"app-server": [exit(0)]})
    case("codex_start_declined", "codex", {"app-server": [READ, '{"id":1,"error":{}}']})
    case("claude_models", "claude", {})
    case("grok_models", "grok", {})
    case("plain_models", "@BASE@/bin/codex", {"app-server": [READ, INIT, READ, READ, page(2, [row("a")])]})
    # Only the twelve seconds end these.
    case("codex_start_hang", "codex", {"app-server": [READ, HANG]})
    codex("list_hang", READ, HANG)
    # The page comes 0.2 seconds before the twelve seconds end, so they run
    # out while the server is being closed.
    codex("close_late", READ, {"do": "sleep", "seconds": 11.8}, page(2, [row("a")]), HANG)


def codex_args():
    rows = [row("a", supportedReasoningEfforts=efforts("low", "ultra", "off"))]
    for name, args in [
        ("args_model", ["--model", "x"]),
        ("args_model_equals", ["--model=x"]),
        ("args_m", ["-mx"]),
        ("args_m_alone", ["-m"]),
        ("args_modelx", ["--modelx"]),
        ("args_model_later", ["exec", "--model"]),
        ("args_effort", ["-c", 'model_reasoning_effort="high"']),
        ("args_effort_inside", ["xmodel_reasoning_efforty"]),
        ("args_effort_flag", ["--effort"]),
        ("args_effort_equals", ["--effort=high"]),
        ("args_reasoning", ["--reasoning-effort", "low"]),
        ("args_thinking", ["--thinking"]),
        ("args_other", ["--dangerously-bypass", "-c", "x=1", "--", "-m"]),
    ]:
        listed(name, rows, args=args)


# ---- OpenCode ----

def detail(provider, ident, **fields):
    value = {"providerID": provider, "id": ident}
    value.update(fields)
    return value


def opencode(file, models, listing=None, status=0, **fields):
    """`opencode models` printing `models`, then `api model.list` printing
    `listing` (a list for successive tries, or one text for each)."""
    scripts = {"models": [raw(models)] + ([exit(status)] if status else [])}
    if isinstance(listing, list):
        for i, text in enumerate(listing):
            scripts[f"model.list#{i + 1}"] = text if isinstance(text, list) else [raw(text)]
    elif listing is not None:
        scripts["model.list"] = [raw(listing)]
    case("opencode_" + file, "opencode", scripts, **fields)


def details(file, rows, models="a/m1\nb/m2\n", **fields):
    opencode(file, models, line({"data": rows}), **fields)


def opencode_lists():
    full = detail("a", "m1", name="Model One", limit={"context": 1000}, variants=[{"id": "fast"}, {"id": "deep"}])
    details("basic", [full])
    opencode("no_details", "a/m1\n", line({"data": []}))
    opencode("empty", "")
    opencode("blank", "\n\n \n")
    opencode("lines", " a/m1 \n\tb/m2\r\nc/m3　\n d/m4 \n\ne/m5", line({"data": []}))
    opencode("no_newline", "a/m1", line({"data": []}))
    opencode("final_cr", "a/m1\r", line({"data": []}))
    opencode("filtered", "\n".join([
        "plain", "/m", "a/", "a//b", "a/b/c", "a/b#c", "# note", "a b/c", "a/b c", "-a/b", "a/.b", "a/b..c",
        "a/b.c", "é/b", "a/b!", "a/m1", "a/m1", " a/m1", "x/" + "y" * 190, "x/" + "z" * 191, "A:1/b@2+3_4-5"]) + "\n",
             line({"data": []}))
    opencode("lines_8192", "\n" * 8191 + "a/m1\nb/m2\n", line({"data": []}))
    opencode("lines_8193", "\n" * 8192 + "a/m1\n", line({"data": []}))
    opencode("models_256", "".join(f"p/m{i}\n" for i in range(256)), line({"data": []}))
    opencode("models_300", "".join(f"p/m{i}\n" for i in range(300)), line({"data": []}))
    opencode("models_repeated", "".join(f"p/m{i % 3}\n" for i in range(9000)), line({"data": []}))
    opencode("names", "".join(n + "\n" for n in [
        "a/gpt-5.1-codex", "a/GPT-4o", "a/gpt-oss-120b", "a/gpt-5-mini", "a/Gpt-5.2-pro-max",
        "a/claude-opus-4-5", "a/claude-opus-4-5-20251101", "a/claude-sonnet-4", "a/claude-3-5-sonnet",
        "a/Claude-Opus-4-5", "a/claude-opus-4-123", "a/claude-opus-4-5:thinking", "a/claude-haiku-4-5-x",
        "a/claude-fable-5-2", "a/claude-opus4-5", "a/claude-opus-x-5", "a/claude-opus--4-5",
        "a/gemini-2.5-pro", "a/gemini-2.5-flash--lite", "a/grok-4", "a/grok-code", "a/composer-1",
        "a/llama-3", "a/b/claude-opus-4-1", "a/b/", "a/opus", "a/gpt-", "a/gpt-5", "a/claude-opus-4",
        "a/claude-opus-1-22", "a/gemini-3-pro-preview-2025", "a/grok-4.1-fast-reasoning",
        "a/claude-opus-4-5-" + "-".join("p" + str(i) for i in range(40)),
        "a/gpt-5" + "-x" * 60, "a/claude-sonnet-4-5-latest-thinking", "a/GEMINI-2-x"]),
             line({"data": []}))
    opencode("failed", "a/m1\n", line({"data": [full]}), status=1)
    case("opencode_killed", "opencode", {"models": [raw("a/m1\n"), {"do": "kill", "signal": 9}]})
    opencode("bad_utf8", "a/m1\n\udcff\n", line({"data": []}))
    big = 1048576
    case("opencode_mib", "opencode", {"models": [raw("a/m1\n"), {"do": "out", "bytes": big - 5, "fill": " "}],
                                      "model.list": [raw(line({"data": [full]}))]})
    case("opencode_mib_and_one", "opencode", {"models": [raw("a/m1\n"), {"do": "out", "bytes": big - 4, "fill": " "}]})
    case("opencode_mib_two_byte_cut", "opencode",
         {"models": [raw("a/m1\n"), {"do": "out", "bytes": big - 6, "fill": " "}, raw("é")]})
    case("opencode_mib_three_byte_cut", "opencode",
         {"models": [raw("a/m1\n"), {"do": "out", "bytes": big - 6, "fill": " "}, raw("€")]})
    case("opencode_flood", "opencode", {"models": [{"do": "out", "bytes": 3000000}]})
    case("opencode_missing", "opencode", {"models": [raw("a/m1\n")]}, unlink=["opencode"])
    case("opencode_home", "opencode", {"models": [raw("a/m1\n")]}, home="@BASE@/home")
    case("opencode_path_command", "@BASE@/bin/opencode", {"models": [raw("a/m1\n")]})
    case("opencode_stderr", "opencode", {"models": [{"do": "stderr", "bytes": 200000}, raw("a/m1\n")]})
    case("opencode_closed_then_exit", "opencode", {"models": [raw("a/m1\n"), {"do": "close"}, {"do": "sleep", "seconds": 0.3}]})
    case("opencode_args", "opencode", {"models": [raw("a/m1\n")], "model.list": [raw(line({"data": [full]}))]},
         args=["-m", "x"])
    case("opencode_args_other", "opencode", {"models": [raw("a/m1\n")], "model.list": [raw(line({"data": [full]}))]},
         args=["run", "--format", "json"])
    # Only the twelve seconds end this one.
    case("opencode_hang", "opencode", {"models": [raw("a/m1\n"), HANG]})


def opencode_details():
    details("rows_odd", [None, 5, "x", True, detail("a", "m1", name="One")])
    details("provider_missing", [{"id": "m1", "name": "One"}])
    details("provider_number", [detail(5, "m1", name="One")])
    details("provider_original_name", [{"provider": "a", "id": "m1", "name": "One"}])
    details("id_missing", [{"providerID": "a", "name": "One"}])
    details("unknown_model", [detail("c", "m1", name="One"), detail("a", "m2", name="Two")])
    details("slashes", [detail("a", "b/c", name="Deep")], models="a/b/c\na/b\n")
    details("name_null", [detail("a", "m1", name=None, limit={"context": 5})])
    details("name_number", [detail("a", "m1", name=5, limit={"context": 5})])
    details("name_blank", [detail("a", "m1", name=" \n\t　", limit={"context": 5})])
    details("name_empty", [detail("a", "m1", name="")])
    details("name_cleaned", [detail("a", "m1", name="  A\u0000B\u0085C\u007f  "), detail("b", "m2", name=" x ")])
    details("name_96", [detail("a", "m1", name="é" * 97), detail("b", "m2", name=" " * 95 + "\u0001abc")])
    details("name_quotes", [detail("a", "m1", name='Say "hi" \\ 😀')])
    details("limits", [detail("a", "m1", limit={"context": 0}), detail("b", "m2", limit={})], models="a/m1\nb/m2\n")
    for name, value in [
        ("limit_null", None), ("limit_max", {"context": 18446744073709551615}),
        ("limit_over", {"context": 18446744073709551616}), ("limit_negative", {"context": -1}),
        ("limit_float", {"context": 1.5}), ("limit_exponent", {"context": 1e3}), ("limit_string", {"context": "5"}),
        ("limit_list", [7]), ("limit_list_null", [None]), ("limit_list_empty", []), ("limit_list_two", [7, 8]),
        ("limit_text", "x"), ("limit_number", 5), ("limit_context_null", {"context": None}),
        ("limit_extra", {"context": 9, "output": 1}), ("limit_list_object", [{"context": 7}]),
    ]:
        details(name, [detail("a", "m1", name="One", limit=value)])
    opencode("limit_minus_zero", "a/m1\n", '{"data":[{"providerID":"a","id":"m1","name":"One","limit":{"context":-0}}]}')
    opencode("limit_raw_forms", "a/m1\nb/m2\nc/m3\n",
             '{"data":[{"providerID":"a","id":"m1","limit":{"context":1.0}},'
             '{"providerID":"b","id":"m2","limit":{"context":10E1}},{"providerID":"c","id":"m3","limit":{"context":007}}]}')
    opencode("limit_raw_zero_frac", "a/m1\n", '{"data":[{"providerID":"a","id":"m1","limit":{"context":12}}]}')
    details("overwrite", [detail("a", "m1", name="One", limit={"context": 5}, variants=[{"id": "v"}]),
                          detail("a", "m1", name=None)])
    details("overwrite_bad", [detail("a", "m1", name="One", limit={"context": 5}), detail("a", "m1", name=5)])
    details("variants_missing", [detail("a", "m1")])
    details("variants_null", [detail("a", "m1", name="One", variants=None)])
    details("variants_object", [detail("a", "m1", name="One", variants={"id": "v"})])
    details("variants_odd", [detail("a", "m1", variants=[
        None, 5, "v", [], {}, {"id": None}, {"id": 5}, {"id": "a#b"}, {"id": "a/b"}, {"id": ""}, {"id": "bad name"},
        {"id": ".x"}, {"id": "x..y"}, {"id": "x.y"}, {"id": "Deep"}, {"id": "Deep"}, {"id": "fast-mode", "body": {"x": 1}},
        {"id": "é"}, {"id": "a:b@c+d_e"}, {"name": "n"}])])
    details("variants_32", [detail("a", "m1", variants=[{"id": f"v{i}"} for i in range(40)])])
    details("variants_256", [detail("a", "m1", variants=[None] * 256 + [{"id": "late"}])])
    details("variants_255", [detail("a", "m1", variants=[None] * 255 + [{"id": "last"}])])
    long_id = "a/" + "m" * 180
    details("variants_length", [detail("a", "m" * 180, variants=[{"id": "x" * 9}, {"id": "y" * 10}])], models=long_id + "\n")
    details("seq_form", [["a", "m1", "One", [100], [{"id": "v"}]], ["b", "m2", None, None]])
    details("seq_form_short", [["a", "m1", "One"]])
    details("seq_form_long", [["a", "m1", "One", None, [], 5]])
    details("seq_form_bad", [["a", "m1", 5, None], ["b", "m2", "Two", None, None]])
    details("seq_form_types", [[5, "m1", "One", None]])
    details("rows_2048", [detail("p", "x")] * 2047 + [detail("a", "m1", name="Last")])
    details("rows_2049", [detail("p", "x")] * 2048 + [detail("a", "m1", name="Past")])
    details("unknown_fields", [detail("a", "m1", name="One", extra={"deep": [[[1]]]}, cost=1.5)])
    opencode("repeated_field", "a/m1\n", '{"data":[{"providerID":"a","id":"m1","name":"One","name":"Two"}]}')


def opencode_listings():
    full = line({"data": [detail("a", "m1", name="One")]})
    m = "a/m1\n"
    for name, text in [
        ("listing_spaces", ' \t\n{ "data" : [ {"providerID":"a","id":"m1","name":"One"} ] } \r\n'),
        ("listing_seq", '[[{"providerID":"a","id":"m1","name":"One"}]]'),
        ("listing_seq_extra", '[[{"providerID":"a","id":"m1","name":"One"}],1]'),
        ("listing_seq_empty", "[]"),
        ("listing_missing", '{"rows":[{"providerID":"a","id":"m1","name":"One"}]}'),
        ("listing_null", '{"data":null}'),
        ("listing_repeated", '{"data":[],"data":[{"providerID":"a","id":"m1","name":"One"}]}'),
        ("listing_unknown", '{"x":{"y":[1,"\\ud800",{"z":null}]},"data":[{"providerID":"a","id":"m1","name":"One"}]}'),
        ("listing_unknown_control", '{"x":"\u0001","data":[{"providerID":"a","id":"m1","name":"One"}]}'),
        ("listing_unknown_escape", '{"x":"\\q","data":[{"providerID":"a","id":"m1","name":"One"}]}'),
        ("listing_unknown_deep", '{"x":' + "[" * 1000 + "]" * 1000 + ',"data":[{"providerID":"a","id":"m1","name":"One"}]}'),
        ("listing_unknown_number", '{"x":1e999,"data":[{"providerID":"a","id":"m1","name":"One"}]}'),
        ("listing_value_number", '{"data":[{"providerID":"a","id":"m1","name":"One","x":1e999}]}'),
        ("listing_value_surrogate", '{"data":[{"providerID":"a","id":"m1","name":"One","x":"\\ud800"}]}'),
        ("listing_value_pair", '{"data":[{"providerID":"a","id":"m1","name":"\\ud83d\\ude00 One"}]}'),
        ("listing_deep_125", '{"data":[{"providerID":"a","id":"m1","name":"One","x":' + "[" * 124 + "]" * 124 + "}]}"),
        ("listing_deep_126", '{"data":[{"providerID":"a","id":"m1","name":"One","x":' + "[" * 125 + "]" * 125 + "}]}"),
        ("listing_seq_deep_125", '[[{"providerID":"a","id":"m1","name":"One","x":' + "[" * 124 + "]" * 124 + "}]]"),
        ("listing_seq_deep_126", '[[{"providerID":"a","id":"m1","name":"One","x":' + "[" * 125 + "]" * 125 + "}]]"),
        ("listing_trailing", full + " x"),
        ("listing_trailing_comma", '{"data":[{"providerID":"a","id":"m1","name":"One"},]}'),
        ("listing_two", full + "\n" + full),
        ("listing_bom", "﻿" + full),
        ("listing_not_json", "hello"),
        ("listing_empty_text", ""),
        ("listing_key_escape", '{"d\\u0061ta":[{"providerID":"a","id":"m1","name":"One"}]}'),
        ("listing_key_surrogate", '{"x\\ud800":1,"data":[{"providerID":"a","id":"m1","name":"One"}]}'),
    ]:
        opencode(name, m, text)
    opencode("listing_bad_utf8", m, '{"data":[{"providerID":"a","id":"m1","name":"\udcff"}]}')
    opencode("retry_second", m, [line({"data": []}), full])
    opencode("retry_third", m, [line({"data": []}), line({"data": []}), full])
    opencode("retry_none", m, [line({"data": []}), line({"data": []}), line({"data": []}), full])
    opencode("retry_failed", m, [line({"data": []}), [raw(full), exit(1)], full])
    opencode("retry_invalid", m, ["nope", full])
    opencode("listing_failed", m, [[raw(full), exit(2)]])
    opencode("listing_killed", m, [[raw(full), {"do": "kill", "signal": 15}]])
    opencode("listing_missing_after", m, None)
    one = line(detail("a", "m1", name="One"))
    opencode("listing_big", m, [[raw('{"data":['), {"do": "repeat", "line": one + ",", "count": 19999}, raw(one + "]}")]])
    opencode("listing_mib_and_one", m, [[raw(full), {"do": "out", "bytes": 1048577 - len(full), "fill": " "}]])
    opencode("listing_mib", m, [[raw(full), {"do": "out", "bytes": 1048576 - len(full), "fill": " "}]])
    # Only the four seconds end this try, and a failed try ends the search,
    # so the answer the next try holds is never read.
    opencode("listing_hang", m, [[raw(line({"data": []})), HANG], full])


def main():
    shutil.rmtree(out, ignore_errors=True)
    os.makedirs(out)
    codex_rows()
    codex_pages()
    codex_results()
    codex_starts()
    codex_args()
    opencode_lists()
    opencode_details()
    opencode_listings()


if __name__ == "__main__":
    main()
