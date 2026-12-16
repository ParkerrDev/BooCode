#!/usr/bin/env python3
"""Write transcripts/account: requests that check what Profile::account
reports for a provider account.

Usage: account_inputs.py [DIR]

Each NAME.case holds one request: `op` is status, signin, device or
signout, `command` the profile's command and `home` its account folder.
`account` holds the scripts fake/launch plays, as its `step` describes:
`app-server` for Codex, and the verb after `auth` (status, login, logout
or list) for the others. `unlink` names the programs to take out of
BASE/bin first, and `cancel` is `before` to cancel before the request
starts or `hung` to cancel once the fake waits. `@BASE@` in a string
stands for the case's fresh folder, laid out by `layout` in
src/provider/kern_reference/account.rs and by compare.py. A few cases wait
for a time limit or outlast a shorter one, so the whole set takes about
twenty seconds.
"""
import json
import os
import shutil
import sys

here = os.path.dirname(os.path.realpath(__file__))
out = sys.argv[1] if len(sys.argv) > 1 else os.path.join(here, "transcripts", "account")
READ = {"do": "read"}
HANG = {"do": "hang"}
INIT = '{"id":1,"result":{"userAgent":"codex/0.0"}}'
URL = "https://auth.openai.com/codex/device"
# The most bytes of standard output the Codex client reads.
CAP = 4194304


def case(file, op, command, account=None, **fields):
    spec = {"op": op, "command": command, "account": account or {}}
    spec.update(fields)
    with open(os.path.join(out, file + ".case"), "w", encoding="utf-8") as f:
        json.dump(spec, f, ensure_ascii=False, indent=1)
        f.write("\n")


def line(value):
    return json.dumps(value, ensure_ascii=False, separators=(",", ":"))


def exit(status):
    return {"do": "exit", "status": status}


def raw(text):
    return {"do": "raw", "hex": text.encode().hex()}


def claude(file, op, status=None, login=None, logout=None, **fields):
    scripts = {}
    for key, script in (("status", status), ("login", login), ("logout", logout)):
        if script is not None:
            scripts[key] = script
    case("claude_" + file, op, "claude", scripts, **fields)


def said(file, text, status=0, **fields):
    """Claude's status command printing `text` as its standard output."""
    script = [{"do": "raw", "hex": text.encode("utf-8", "surrogateescape").hex()}]
    if status:
        script.append(exit(status))
    claude(file, "status", script, **fields)


def statuses():
    ok = line({"loggedIn": True, "email": "a@b.test"}) + "\n"
    said("status_email", ok)
    said("status_token_hidden", line({"loggedIn": True, "token": "secret", "email": "a@b.test"}))
    said("status_no_email", '{"loggedIn":true}')
    said("status_email_no_at", '{"loggedIn":true,"email":"nobody"}')
    said("status_email_number", '{"loggedIn":true,"email":5}')
    said("status_email_160", line({"loggedIn": True, "email": "a@" + "b" * 158}))
    said("status_email_161", line({"loggedIn": True, "email": "a@" + "b" * 159}))
    said("status_email_wide_160", line({"loggedIn": True, "email": "é@" + "b" * 157}))
    said("status_email_wide_161", line({"loggedIn": True, "email": "éé@" + "b" * 156}))
    said("status_email_nul", '{"loggedIn":true,"email":"a\\u0000@b"}')
    said("status_email_delete", '{"loggedIn":true,"email":"a\\u007f@b"}')
    said("status_email_c1", '{"loggedIn":true,"email":"a\\u0085@b"}')
    said("status_email_nbsp", '{"loggedIn":true,"email":"a\\u00a0@b"}')
    said("status_email_bidi", '{"loggedIn":true,"email":"a\\u202e@b"}')
    said("status_email_escaped", '{"loggedIn":true,"email":"\\u0061\\"q@b\\ud83d\\ude00"}')
    said("status_signed_out", '{"loggedIn":false}')
    said("status_signed_out_failed", '{"loggedIn":false}', 1)
    said("status_failed", '{"loggedIn":true,"email":"a@b.test"}', 1)
    said("status_string", '{"loggedIn":"true"}')
    said("status_null", '{"loggedIn":null}')
    said("status_missing", "{}")
    said("status_array", '[{"loggedIn":true}]')
    said("status_scalar", "true")
    said("status_not_json", "hello\n")
    said("status_empty", "")
    said("status_trailing", '{"loggedIn":true} x')
    said("status_two", '{"loggedIn":true}\n{"loggedIn":false}\n')
    said("status_spaces", ' \t\r\n {"loggedIn" : true , "email" : "a@b.test"} \n\n')
    said("status_form_feed", '\f{"loggedIn":true}')
    said("status_bom", '﻿{"loggedIn":true}')
    said("status_duplicate", '{"loggedIn":false,"loggedIn":true}')
    said("status_duplicate_email", '{"email":"a@b.test","loggedIn":true,"email":"c@d.test"}')
    said("status_bad_utf8", '{"loggedIn":true,"email":"a\udcff@b"}')
    said("status_bad_utf8_other", '{"loggedIn":true,"x":"\udcc3"}')
    said("status_lone_surrogate", '{"loggedIn":true,"x":"\\ud800"}')
    said("status_control", '{"loggedIn":true,"x":"\x01"}')
    said("status_big_number", '{"loggedIn":true,"n":1e400}')
    said("status_long_number", '{"loggedIn":true,"n":' + "1" * 400 + "}")
    said("status_deep_127", '{"loggedIn":true,"x":' + "[" * 126 + "]" * 126 + "}")
    said("status_deep_128", '{"loggedIn":true,"x":' + "[" * 127 + "]" * 127 + "}")
    said("status_nested", '{"loggedIn":true,"a":{"loggedIn":false}}')
    claude("status_stderr", "status", [{"do": "stderr", "bytes": 100}, ok])
    pad = ok.rstrip("\n")
    claude("status_stdout_65536", "status", [raw(pad), {"do": "out", "bytes": 65536 - len(pad), "fill": " "}])
    claude("status_stdout_65537", "status", [raw(pad), {"do": "out", "bytes": 65537 - len(pad), "fill": " "}])
    claude("status_stdout_100000", "status", [{"do": "out", "bytes": 100000}])
    claude("status_stderr_65536", "status", [{"do": "stderr", "bytes": 65536}, ok])
    claude("status_stderr_65537", "status", [{"do": "stderr", "bytes": 65537}, ok])
    claude("status_killed", "status", [ok, {"do": "kill", "signal": 9}])
    claude("status_killed_signed_out", "status", ['{"loggedIn":false}', {"do": "kill", "signal": 15}])
    # Standard output fills the pipe, so the reads never end and only the
    # time limit stops the command.
    claude("status_flood", "status", [{"do": "out", "bytes": 200000}])
    claude("status_hang", "status", [ok, HANG])
    claude("status_closed_hang", "status", [ok, {"do": "close"}, HANG])
    claude("status_orphan", "status", [ok, {"do": "orphan"}])
    claude("status_cancel_before", "status", [ok], cancel="before")
    claude("status_cancel_hung", "status", [ok, HANG], cancel="hung")
    claude("status_missing_program", "status", [ok], unlink=["claude"])
    claude("status_home", "status", [ok], home="@BASE@/home")
    claude("status_home_link", "status", [ok], home="@BASE@/link")
    claude("status_home_file", "status", [ok], home="@BASE@/file")
    claude("status_home_missing", "status", [ok], home="@BASE@/missing")
    claude("status_home_trailing", "status", [ok], home="@BASE@/home/")


def signins():
    yes = ['{"loggedIn":true,"email":"a@b.test"}']
    no = ['{"loggedIn":false}']
    claude("signin", "signin", yes, login=["Opening the browser"])
    claude("signin_quiet", "signin", yes, login=[])
    claude("signin_still_out", "signin", no, login=[])
    claude("signin_fails", "signin", yes, login=[exit(1)])
    claude("signin_killed", "signin", yes, login=[{"do": "kill", "signal": 9}])
    claude("signin_stdout_65537", "signin", yes, login=[{"do": "out", "bytes": 65537}])
    claude("signin_stderr_65536", "signin", yes, login=[{"do": "stderr", "bytes": 65536}])
    claude("signin_status_fails", "signin", yes + [exit(1)], login=[])
    claude("signin_home", "signin", yes, login=[], home="@BASE@/home")
    # The sign-in has five minutes, so one that takes sixteen seconds ends.
    claude("signin_slow", "signin", yes, login=[{"do": "sleep", "seconds": 16}])
    claude("signin_cancel_hung", "signin", yes, login=[HANG], cancel="hung")
    claude("signin_cancel_before", "signin", yes, login=[], cancel="before")
    claude("device", "device", yes, login=[])
    claude("signout", "signout", no, logout=[])
    claude("signout_still_in", "signout", yes, logout=[])
    claude("signout_fails", "signout", no, logout=[exit(2)])
    claude("signout_not_json", "signout", ["signed out"], logout=[])
    claude("signout_cancel_hung", "signout", no, logout=[HANG], cancel="hung")
    case("grok_status", "status", "grok")
    case("plain_status", "status", "plain")
    case("path_claude", "status", "@BASE@/bin/claude", {"status": yes})
    case("path_codex", "status", "@BASE@/bin/codex")


def listing(file, text, status=0, **fields):
    """OpenCode's connection list printing `text`."""
    script = [{"do": "raw", "hex": text.encode("utf-8", "surrogateescape").hex()}]
    if status:
        script.append(exit(status))
    case("opencode_" + file, "status", "opencode", {"list": script}, **fields)


def connections():
    listing("one", '[{"connections":[{"id":"private","label":"account"}]},{"connections":[]}]')
    listing("none", "[]")
    listing("empty_lists", '[{"connections":[]},{"connections":[]}]')
    listing("two", '[{"connections":[{"id":"a"},{"id":"b"}]}]')
    listing("three", '[{"connections":[{"id":"a"}]},{"connections":[{"id":"b"},{"id":"c"}]}]')
    listing("blank_ids", '[{"connections":[{"id":""},{"id":"  "},{"id":"\\t\\n"},{"id":"\\u3000\\u0085\\u2028"}]}]')
    listing("trimmed_ids", '[{"connections":[{"id":" a "},{"id":"\\u200b"},{"id":"\\ufeff"},{"id":"\\u180e"}]}]')
    listing("failed", '[{"connections":[{"id":"a"}]}]', 1)
    listing("failed_garbage", "nope", 3)
    listing("missing_id", '[{"connections":[{}]}]')
    listing("id_number", '[{"connections":[{"id":5}]}]')
    listing("id_null", '[{"connections":[{"id":null}]}]')
    listing("missing_connections", "[{}]")
    listing("connections_null", '[{"connections":null}]')
    listing("connections_object", '[{"connections":{}}]')
    listing("object", "{}")
    listing("null", "null")
    listing("string", '"x"')
    listing("empty", "")
    listing("spaces_only", " \n")
    listing("as_lists", '[[[["abc"]]],[[]]]')
    listing("as_lists_mixed", '[[[{"id":"a"},["b"]]],{"connections":[["c"]]}]')
    listing("short_list", "[[]]")
    listing("long_list", "[[[],1]]")
    listing("long_list_comma", "[[[],]]")
    listing("long_connection", '[[[["a","b"]]]]')
    listing("short_connection", "[[[[]]]]")
    listing("duplicate_connections", '[{"connections":[],"connections":[]}]')
    listing("duplicate_id", '[{"connections":[{"id":"a","id":"b"}]}]')
    listing("duplicate_unknown", '[{"x":1,"x":2,"connections":[{"id":"a","y":[],"y":{}}]}]')
    listing("escaped_keys", '[{"conn\\u0065ctions":[{"\\u0069d":"a"}]}]')
    listing("other_keys", '[{"Connections":[],"connections ":[],"connections":[{"ID":"x","id":"a"}]}]')
    listing("ignored_values", '[{"a":"\udcff","b":"\\ud800","c":1e99999,"d":-0.5E+3,"e":'
            + "[" * 300 + "]" * 300 + ',"f":{"\udcfe":true,"g":[null,false]},"connections":[{"id":"a","h":{}}]}]')
    listing("ignored_control", '[{"a":"\x01","connections":[]}]')
    listing("ignored_escape", '[{"a":"\\x","connections":[]}]')
    listing("ignored_hex", '[{"a":"\\u12g4","connections":[]}]')
    listing("ignored_fraction", '[{"a":1.,"connections":[]}]')
    listing("ignored_leading_zero", '[{"a":01,"connections":[]}]')
    listing("ignored_minus", '[{"a":-,"connections":[]}]')
    listing("ignored_exponent", '[{"a":1e,"connections":[]}]')
    listing("ignored_trailing_comma", '[{"a":[1,],"connections":[]}]')
    listing("ignored_object_comma", '[{"a":{"b":1,},"connections":[]}]')
    listing("ignored_colon", '[{"a":{"b" 1},"connections":[]}]')
    listing("ignored_key", '[{"a":{1:2},"connections":[]}]')
    listing("ignored_word", '[{"a":tru,"connections":[]}]')
    listing("ignored_unclosed", '[{"a":[{}],"connections":[]')
    listing("ignored_mismatched", '[{"a":[},"connections":[]}]')
    listing("id_bad_utf8", '[{"connections":[{"id":"a\udcff"}]}]')
    listing("id_lone_surrogate", '[{"connections":[{"id":"\\ud800"}]}]')
    listing("id_trailing_surrogate", '[{"connections":[{"id":"\\udc00"}]}]')
    listing("id_surrogate_then_private", '[{"connections":[{"id":"\\ud800\\ue000"}]}]')
    listing("id_surrogate_then_letter", '[{"connections":[{"id":"\\ud800\\u0041"}]}]')
    listing("id_pair", '[{"connections":[{"id":"\\ud83d\\ude00"}]}]')
    listing("id_control", '[{"connections":[{"id":"a\x1f"}]}]')
    listing("key_bad_utf8", '[{"connections":[],"\udcff":1}]')
    listing("key_lone_surrogate", '[{"connections":[],"\\udfff":1}]')
    listing("trailing", "[] x")
    listing("trailing_spaces", "[] \r\n\t ")
    listing("leading_spaces", "\n\t []")
    listing("form_feed", "\f[]")
    listing("bom", "﻿[]")
    listing("comma_first", "[,]")
    listing("comma_between", '[{"connections":[]},,{"connections":[]}]')
    listing("trailing_comma", '[{"connections":[]},]')
    listing("object_trailing_comma", '[{"connections":[],}]')
    listing("connection_trailing_comma", '[{"connections":[{"id":"a",}]}]')
    listing("connections_trailing_comma", '[{"connections":[{"id":"a"},]}]')
    for size in (65536, 65537):
        case(f"opencode_stdout_{size}", "status", "opencode",
             {"list": [raw("[]"), {"do": "out", "bytes": size - 2, "fill": " "}]})
    listing("home", "[]", home="@BASE@/home")
    case("opencode_signin", "signin", "opencode")
    case("opencode_device", "device", "opencode")
    case("opencode_signout", "signout", "opencode")
    case("opencode_missing_program", "status", "opencode", {"list": ["[]"]}, unlink=["opencode"])


def server(*steps):
    """Codex's app server: the handshake, then the steps."""
    return {"app-server": [READ, INIT, READ] + list(steps)}


def reply(ident, result):
    return line({"id": ident, "result": result})


def codex(file, op, *steps, **fields):
    case("codex_" + file, op, "codex", server(*steps), **fields)


def held(file, account, **fields):
    """A status request whose account/read reply holds `account`."""
    codex(file, "status", READ, reply(3, {"account": account}), **fields)


def codex_statuses():
    held("status_api_key", {"type": "apiKey"})
    held("status_chatgpt", {"type": "chatgpt", "email": "a@b.test", "planType": "plus"})
    held("status_no_plan", {"type": "chatgpt", "email": "a@b.test"})
    held("status_plan_spaced", {"type": "chatgpt", "email": "a@b.test", "planType": "pro max"})
    held("status_plan_39", {"type": "chatgpt", "email": "a@b.test", "planType": "p" * 39})
    held("status_plan_40", {"type": "chatgpt", "email": "a@b.test", "planType": "p" * 40})
    held("status_plan_empty", {"type": "chatgpt", "email": "a@b.test", "planType": ""})
    held("status_plan_number", {"type": "chatgpt", "email": "a@b.test", "planType": 3})
    held("status_plan_underscore", {"type": "chatgpt", "planType": "team_2"})
    held("status_plan_wide", {"type": "chatgpt", "planType": "prö"})
    held("status_no_email", {"type": "chatgpt"})
    held("status_email_control", {"type": "chatgpt", "email": "a\u0085@b", "planType": "plus"})
    held("status_email_161", {"type": "chatgpt", "email": "a@" + "b" * 159})
    held("status_email_160", {"type": "chatgpt", "email": "a@" + "b" * 158})
    held("status_null", None)
    held("status_type_missing", {})
    held("status_type_other", {"type": "other"})
    held("status_type_number", {"type": 1})
    held("status_string", "x")
    held("status_api_key_extra", {"type": "apiKey", "email": "a@b.test"})
    codex("status_missing_account", "status", READ, reply(3, {}))
    codex("status_result_null", "status", READ, reply(3, None))
    codex("status_result_list", "status", READ, reply(3, [{"account": None}]))
    codex("status_no_result", "status", READ, line({"id": 3}))
    codex("status_error", "status", READ, line({"id": 3, "error": {"code": -1, "message": "no"}}))
    good = reply(3, {"account": {"type": "apiKey"}})
    codex("status_noise", "status", READ, '{"method":"x"}', "5", "null", "[]", '"s"',
          line({"id": 2, "result": {"account": None}}),
          line({"id": "3", "result": {"account": None}}),
          line({"id": 3.0, "result": {"account": None}}),
          line({"id": -3, "result": {"account": None}}),
          '{"id":3e0,"result":{"account":null}}',
          '{"id":-0,"result":{"account":null}}',
          line({"id": 3, "method": "account/read", "result": {"account": None}}),
          line({"id": 3, "method": None, "result": {"account": None}}),
          good)
    codex("status_id_big", "status", READ, '{"id":18446744073709551619,"result":{"account":null}}', good)
    codex("status_duplicate_id", "status", READ, '{"id":3,"id":4,"result":{"account":null}}', good)
    codex("status_duplicate_result", "status", READ, '{"id":3,"result":{"account":null},"result":{"account":{"type":"apiKey"}}}')
    codex("status_invalid_json", "status", READ, "not json")
    codex("status_blank_line", "status", READ, "", good)
    codex("status_spaced_line", "status", READ, "  " + good + "  ")
    codex("status_crlf", "status", READ, raw(good + "\r\n"))
    codex("status_cr_only", "status", READ, raw(good + "\r"), exit(0))
    codex("status_bad_utf8", "status", READ, {"do": "raw", "hex": b'{"x":"\xff"}\n'.hex()}, good)
    codex("status_bad_utf8_late", "status", READ, {"do": "raw", "hex": (b'{"method":"x","p":"' + b"y" * 40 + b'\xe2\x82"}\n').hex()}, good)
    codex("status_incomplete_utf8", "status", READ, {"do": "raw", "hex": b'{"x":"\xe2\x82'.hex()}, exit(0))
    codex("status_lone_surrogate", "status", READ, '{"x":"\\ud800"}', good)
    codex("status_big_number", "status", READ, '{"x":1e400}', good)
    codex("status_deep", "status", READ, "[" * 128 + "]" * 128, good)
    codex("status_deep_127", "status", READ, "[" * 127 + "]" * 127, good)
    codex("status_closed", "status", READ, exit(0))
    codex("status_partial_last_line", "status", READ, raw(good), exit(0))
    codex("status_partial_cut", "status", READ, raw(good[:-1]), exit(0))
    codex("status_255_events", "status", READ, {"do": "repeat", "line": '{"method":"noise"}', "count": 255}, good)
    codex("status_256_events", "status", READ, {"do": "repeat", "line": '{"method":"noise"}', "count": 256}, good)
    completed = line({"method": "account/login/completed", "params": {"loginId": "other", "success": True}})
    codex("status_16_completed", "status", READ, {"do": "repeat", "line": completed, "count": 16}, good)
    codex("status_17_completed", "status", READ, {"do": "repeat", "line": completed, "count": 17}, good)
    codex("status_completed_no_params", "status", READ,
          {"do": "repeat", "line": '{"method":"account/login/completed"}', "count": 17}, good)
    codex("status_completed_null_params", "status", READ,
          {"do": "repeat", "line": '{"method":"account/login/completed","params":null}', "count": 17}, good)
    codex("status_stderr", "status", READ, {"do": "stderr", "bytes": 100000}, good)
    # Standard output ends after 4 MiB: the reply fits exactly, loses only
    # its line feed, or loses its last brace too.
    head = len(INIT) + 1
    for name, extra in (("cap_exact", 0), ("cap_newline", 1), ("cap_cut", 2)):
        fill = CAP + extra - head - len(good) - 1 - len('{"method":"pad","params":""}\n')
        codex("status_" + name, "status", READ, raw('{"method":"pad","params":"'),
              {"do": "out", "bytes": fill}, raw('"}\n'), good)
    codex("status_cap_closed", "status", READ, {"do": "out", "bytes": CAP})
    codex("status_home", "status", READ, good, home="@BASE@/home")
    codex("status_home_file", "status", READ, good, home="@BASE@/file")
    codex("status_missing_program", "status", READ, good, unlink=["codex"])
    codex("status_cancel_before", "status", READ, good, cancel="before")
    codex("status_cancel_hung", "status", READ, HANG, cancel="hung")
    # The time limits: ten seconds to start, then twelve for the status.
    case("codex_start_timeout", "status", "codex", {"app-server": [READ, HANG]})
    codex("status_timeout", "status", READ, HANG)
    case("codex_start_declined", "status", "codex", {"app-server": [READ, line({"id": 1, "error": {}})]})
    case("codex_start_invalid", "status", "codex", {"app-server": [READ, "garbage"]})
    case("codex_start_closed", "status", "codex", {"app-server": [READ, exit(0)]})
    case("codex_start_256_events", "status", "codex", {"app-server": [
        READ, {"do": "repeat", "line": '{"method":"noise"}', "count": 256}, INIT, READ]})
    # A cancellation waits until the server has started, so only the
    # start's time limit ends this one.
    case("codex_start_cancel_hung", "status", "codex", {"app-server": [READ, HANG]}, cancel="hung")


def started(kind, login="L1", **extra):
    result = {"loginId": login, "type": kind}
    if kind == "chatgpt":
        result["authUrl"] = URL
    else:
        result["verificationUrl"] = URL
        result["userCode"] = "ABCD-1234"
    result.update(extra)
    return reply(2, result)


def done(login="L1", success=True):
    return line({"method": "account/login/completed", "params": {"loginId": login, "success": success}})


SIGNED_IN = reply(3, {"account": {"type": "chatgpt", "email": "a@b.test", "planType": "plus"}})
CANCELLED = [READ, reply(4, {})]


def codex_signins():
    codex("signin", "signin", READ, started("chatgpt"), done(), READ, SIGNED_IN)
    codex("device", "device", READ, started("chatgptDeviceCode"), done(), READ, SIGNED_IN)
    codex("device_code_trimmed", "device", READ, started("chatgptDeviceCode", userCode=" 　AB-12\t\n"), done(), READ, SIGNED_IN)
    codex("device_code_64", "device", READ, started("chatgptDeviceCode", userCode="A" * 64), done(), READ, SIGNED_IN)
    for name, code in (("spaced", "AB 12"), ("empty", ""), ("blank", "  "), ("65", "A" * 65),
                       ("wide", "É"), ("underscore", "A_B"), ("number", 5)):
        codex("device_code_" + name, "device", READ, started("chatgptDeviceCode", userCode=code), *CANCELLED)
    codex("device_code_missing", "device", READ,
          reply(2, {"loginId": "L1", "type": "chatgptDeviceCode", "verificationUrl": URL}), *CANCELLED)
    codex("device_url_missing", "device", READ,
          reply(2, {"loginId": "L1", "type": "chatgptDeviceCode", "userCode": "A", "authUrl": URL}), *CANCELLED)
    for name, url in (("http", "http://auth.openai.com/x"), ("no_slash", "https://auth.openai.com"),
                      ("other_host", "https://auth.openai.com.example/x"), ("space", URL + " x"),
                      ("backslash", URL + "\\x"), ("wide", URL + "é"), ("control", URL + "\u007f"),
                      ("upper", "HTTPS://auth.openai.com/x"), ("number", 5)):
        codex("signin_url_" + name, "signin", READ, started("chatgpt", authUrl=url), *CANCELLED)
    codex("signin_url_8192", "signin", READ, started("chatgpt", authUrl=URL + "/" + "x" * (8191 - len(URL))),
          done(), READ, SIGNED_IN)
    codex("signin_url_8193", "signin", READ, started("chatgpt", authUrl=URL + "/" + "x" * (8192 - len(URL))), *CANCELLED)
    codex("signin_url_missing", "signin", READ, reply(2, {"loginId": "L1", "type": "chatgpt"}), *CANCELLED)
    codex("signin_type_mismatch", "signin", READ, started("chatgptDeviceCode"), *CANCELLED)
    codex("signin_type_missing", "signin", READ, reply(2, {"loginId": "L1", "authUrl": URL}), *CANCELLED)
    codex("signin_login_missing", "signin", READ, reply(2, {"type": "chatgpt", "authUrl": URL}))
    codex("signin_login_number", "signin", READ, reply(2, {"loginId": 1, "type": "chatgpt", "authUrl": URL}))
    codex("signin_login_empty", "signin", READ, started("chatgpt", login=""))
    codex("signin_login_256", "signin", READ, started("chatgpt", login="L" * 256), done("L" * 256), READ, SIGNED_IN)
    codex("signin_login_257", "signin", READ, started("chatgpt", login="L" * 257))
    odd = "L\"1\\é\u0001 "
    codex("signin_login_escaped", "signin", READ, started("chatgpt", login=odd, authUrl="bad"), *CANCELLED)
    codex("signin_login_escaped_done", "signin", READ, started("chatgpt", login=odd), done(odd), READ, SIGNED_IN)
    codex("signin_result_null", "signin", READ, reply(2, None))
    codex("signin_declined", "signin", READ, line({"id": 2, "error": {"message": "no"}}))
    codex("signin_failed", "signin", READ, started("chatgpt"), done(success=False))
    codex("signin_success_string", "signin", READ, started("chatgpt"), done(success="true"))
    codex("signin_success_missing", "signin", READ, started("chatgpt"),
          line({"method": "account/login/completed", "params": {"loginId": "L1"}}))
    codex("signin_other_login", "signin", READ, started("chatgpt"), done("L2", False), done(), READ, SIGNED_IN)
    codex("signin_completed_early", "signin", READ, done(), started("chatgpt"), READ, SIGNED_IN)
    codex("signin_completed_twice", "signin", READ, started("chatgpt"), done(success=False), done())
    codex("signin_completed_list", "signin", READ, started("chatgpt"),
          line({"method": "account/login/completed", "params": [{"loginId": "L1", "success": True}]}),
          done(), READ, SIGNED_IN)
    codex("signin_completed_escaped", "signin", READ, started("chatgpt"),
          '{"method":"account/login/completed","params":{"loginId":"\\u004c1","success":true}}', READ, SIGNED_IN)
    codex("signin_completed_duplicate", "signin", READ, started("chatgpt"),
          '{"method":"account/login/completed","params":{"loginId":"L1","success":false,"success":true}}',
          READ, SIGNED_IN)
    codex("signin_16_completed", "signin", READ, started("chatgpt"),
          {"do": "repeat", "line": done("L2"), "count": 15}, done(), READ, SIGNED_IN)
    codex("signin_17_completed", "signin", READ, started("chatgpt"),
          {"do": "repeat", "line": done("L2"), "count": 16}, done(), *CANCELLED)
    codex("signin_4094_updates", "signin", READ, started("chatgpt"),
          {"do": "repeat", "line": '{"method":"noise"}', "count": 4094}, done(), READ, SIGNED_IN)
    codex("signin_4095_updates", "signin", READ, started("chatgpt"),
          {"do": "repeat", "line": '{"method":"noise"}', "count": 4095}, done(), *CANCELLED)
    codex("signin_closed", "signin", READ, started("chatgpt"), exit(0))
    codex("signin_still_out", "signin", READ, started("chatgpt"), done(), READ, reply(3, {"account": None}))
    codex("device_still_out", "device", READ, started("chatgptDeviceCode"), done(), READ, reply(3, {"account": None}))
    codex("signin_read_declined", "signin", READ, started("chatgpt"), done(), READ, line({"id": 3}))
    # The cancel request goes unanswered, so close waits its two seconds.
    codex("signin_cancel_unanswered", "signin", READ, started("chatgpt", authUrl="bad"))
    # A sign-in has five minutes, so a completion after thirteen seconds
    # still counts.
    codex("signin_slow", "signin", READ, started("chatgpt"), {"do": "sleep", "seconds": 13}, done(), READ, SIGNED_IN)
    codex("signin_cancel_hung", "signin", READ, started("chatgpt"), HANG, cancel="hung")
    codex("device_cancel_hung", "device", READ, started("chatgptDeviceCode"), HANG, cancel="hung")
    codex("signin_cancel_before", "signin", READ, started("chatgpt"), cancel="before")
    codex("signout", "signout", READ, reply(2, {}), READ, reply(3, {"account": None}))
    codex("signout_result_null", "signout", READ, reply(2, None), READ, reply(3, {"account": None}))
    codex("signout_still_in", "signout", READ, reply(2, {}), READ, SIGNED_IN)
    codex("signout_declined", "signout", READ, line({"id": 2, "error": {}}))
    codex("signout_cancel_hung", "signout", READ, HANG, cancel="hung")


def main():
    shutil.rmtree(out, ignore_errors=True)
    os.makedirs(out)
    statuses()
    signins()
    connections()
    codex_statuses()
    codex_signins()


if __name__ == "__main__":
    main()
