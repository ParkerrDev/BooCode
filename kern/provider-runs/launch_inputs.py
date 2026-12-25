#!/usr/bin/env python3
"""Write transcripts/launch: requests that check how execute starts a
provider command line.

Usage: launch_inputs.py [DIR]

Each NAME.case holds one request. `command` and `args` are the profile's,
`roots` its project folders, `name` the profile name, `home` its account
folder, `watch` false for a request without a watched thread, `delegated`
true for a delegated one, `prompt` repeated `times` times, and `unlink` the
names to take out of BASE/bin before the run. `lean` true asks for the
lean launch, which P3 keeps per harness. `files` lists the turn's
attached files, each a `name` and the bytes `hex` followed by `pad`
copies of the byte `fill`; `tmp` replaces BASE/tmp as TMPDIR, and
`mkdir` names folders under BASE to make first. `context` comes before
the prompt in the request's text, as a thread's history does, while the
watched turn's own message stays the prompt. `session` is a brainshell
session stored for the thread's previous message, under the request's
scope or under `scope` when given. `shell` makes `bs` a structured
brainshell and scripts it, as fake/launch describes. `@BASE@` in a string
stands for the case's fresh folder, laid out by `layout` in
src/provider/kern_reference/launch.rs and by compare.py. Its programs are
fake/launch, which reports how it was started.
"""
import json
import os
import shutil
import sys

here = os.path.dirname(os.path.realpath(__file__))
out = sys.argv[1] if len(sys.argv) > 1 else os.path.join(here, "transcripts", "launch")
CODEX_ARGS = ["exec", "--skip-git-repo-check", "--sandbox", "workspace-write", "-"]
GROK_ARGS = ["--prompt-file", "/dev/stdin"]
ODD = "@BASE@/odd \"\\\t é"
A, B = "@BASE@/a", "@BASE@/b"
PLAIN = {"command": "plain", "args": ["chat"]}


def case(file, roots, base=PLAIN, **fields):
    spec = dict(base)
    spec["roots"] = roots
    spec.update(fields)
    with open(os.path.join(out, file + ".case"), "w", encoding="utf-8") as f:
        json.dump(spec, f, ensure_ascii=False, indent=1)
        f.write("\n")


def folders():
    case("root_one", [A])
    case("root_trailing_slash", [A + "/"])
    case("root_double_slash", ["@BASE@//a"])
    case("root_dots", ["@BASE@/./a/."])
    case("root_parent", ["@BASE@/a/sub/.."])
    case("root_link", ["@BASE@/link"])
    case("root_through_link", ["@BASE@/link/sub"])
    case("root_file", ["@BASE@/file"])
    case("root_missing", ["@BASE@/missing"])
    case("root_relative", ["a"])
    case("root_empty", [""])
    case("root_slash", ["/"])
    case("root_none", [])
    case("root_second_bad", [A, "@BASE@/link"])
    case("root_both_bad", ["@BASE@/missing", "@BASE@/file"])
    case("root_odd", [ODD])


def several():
    case("roots_plain", [A, B, ODD])
    case("roots_claude", [A, B, ODD], {"command": "claude", "args": ["-p"]})
    case("roots_claude_model", [A, B], {"command": "claude", "args": ["-p", "--model", "m"]})
    case("roots_agy", [A, B], {"command": "agy", "args": []})
    case("roots_agy_printed", [A, B], {"command": "agy", "args": ["-p"]})
    case("roots_codex_exec", [A, B], {"command": "codex", "args": ["exec", "-"]})
    case("roots_opencode", [A, B], {"command": "opencode", "args": ["run"]})
    case("roots_codex", [A, B, ODD], {"command": "codex", "args": CODEX_ARGS})
    case("roots_grok", [A, B, ODD], {"command": "grok", "args": GROK_ARGS})
    case("root_codex_bad", ["@BASE@/link"], {"command": "codex", "args": CODEX_ARGS})
    case("root_grok_bad", ["@BASE@/missing"], {"command": "grok", "args": GROK_ARGS})


def environments():
    claude = {"command": "claude", "args": ["-p"]}
    case("unwatched", [A], watch=False)
    case("unwatched_claude", [A], claude, watch=False)
    case("unwatched_codex", [A], {"command": "codex", "args": CODEX_ARGS}, watch=False)
    case("delegated", [A], delegated=True)
    case("delegated_claude_home", [A], claude, delegated=True, home="@BASE@/home")
    case("home_claude", [A], claude, home="@BASE@/home")
    case("home_codex_exec", [A], {"command": "codex", "args": ["exec", "-"]}, home="@BASE@/home")
    case("home_plain", [A], home="@BASE@/home")
    case("home_missing", [A], home="@BASE@/nohome")
    case("home_file", [A], home="@BASE@/file")
    case("home_and_root_bad", ["@BASE@/link"], home="@BASE@/nohome")
    case("home_codex", [A], {"command": "codex", "args": CODEX_ARGS}, home="@BASE@/home")
    case("home_grok", [A], {"command": "grok", "args": GROK_ARGS}, home="@BASE@/home")


def failures():
    case("missing_program", [A], {"command": "nosuch", "args": []})
    case("noexec", [A], {"command": "noexec", "args": []})
    case("badexec", [A], {"command": "badexec", "args": []})
    case("name_odd", [A], {"command": "nosuch", "args": []}, name="Café \"x\"\t\\")
    case("missing_codex", [A], {"command": "codex", "args": CODEX_ARGS}, unlink=["codex"])
    case("missing_grok", [A], {"command": "grok", "args": GROK_ARGS}, unlink=["grok"])
    case("unwatched_hang", [A], {"command": "plain", "args": ["hang"]}, watch=False)
    case("agy_roots_limit", [A, B], {"command": "agy", "args": []}, prompt="x", times=119990)
    case("agy_roots_fit", [A, B], {"command": "agy", "args": []}, prompt="x", times=119000)


def brainshell():
    bs = {"command": "bs", "args": []}
    case("bs_roots", [A, B], bs)
    case("bs_second_bad", [A, "@BASE@/link"], bs)
    case("bs_first_bad", ["@BASE@/link", A], bs)
    case("bs_missing", [A], bs, unlink=["bs"])
    case("bs_delegated", [A], bs, delegated=True)
    case("bs_none", [], bs)
    case("bs_roots_limit", [A, B], bs, prompt="x", times=119990)
    case("bs_home_missing", [A], bs, home="@BASE@/nohome")


MIB = 1024 * 1024
CAPS = ["turn", "text", "tool", "tool_done", "progress", "usage", "permission", "cancel", "resume", "result"]
USAGE_TEXT = "Usage:\n  bs protocol\n  bs rpc [ARGS]\n"
PNG = b"\x89PNG\r\n\x1a\n"


def attached(name, data=b"hello\n", pad=0, fill=0):
    """One attached file: `data`, then `pad` bytes `fill`."""
    item = {"name": name, "hex": data.hex()}
    if pad:
        item["pad"] = pad
        item["fill"] = fill
    return item


def kinds():
    """A file of each type the attachments tell apart, and near misses."""
    ftyp = lambda brand: b"\x00\x00\x00\x18ftyp" + brand + b"\x00\x00\x00\x00"
    return [
        attached("a.png", PNG + b"rest"),
        attached("bare.png", PNG),
        attached("b.jpg", b"\xff\xd8\xff\xe0rest"),
        attached("bare.jpg", b"\xff\xd8\xff"),
        attached("c.gif", b"GIF87a"),
        attached("d.gif", b"GIF89a;"),
        attached("e.webp", b"RIFF\x10\x00\x00\x00WEBPVP8 "),
        attached("heic", ftyp(b"heic")),
        attached("heix", ftyp(b"heix")),
        attached("hevc", ftyp(b"hevc")),
        attached("hevx", ftyp(b"hevx")),
        attached("mif1", ftyp(b"mif1")),
        attached("msf1", ftyp(b"msf1")),
        attached("avif", ftyp(b"avif")),
        attached("avis", ftyp(b"avis")),
        attached("brand", b"abcdftypisom"),
        attached("ftyp short", b"\x00\x00\x00\x18ftyphei"),
        attached("wave", b"RIFF\x24\x00\x00\x00WAVEfmt "),
        attached("riff text", b"RIFFabcdWEBX"),
        attached("png short", b"\x89PNG"),
        attached("empty", b""),
        attached("nul", b"a\x00b"),
        attached("latin1", b"caf\xe9"),
        attached("emoji.txt", "h\u00e9llo \U0001f642\n".encode()),
        attached("overlong", b"\xc0\x80"),
        attached("surrogate", b"\xed\xa0\x80"),
        attached("max", b"\xf4\x8f\xbf\xbf"),
        attached("beyond", b"\xf4\x90\x80\x80"),
        attached("cut", b"ab\xe2\x82"),
        attached("del", b"a\x7fb"),
    ]


def files():
    text, png = attached("notes.txt"), attached("shot.png", PNG + b"pixels")
    images = [text, png, attached("photo.jpg", b"\xff\xd8\xffjpeg"), attached("live.heic", b"\x00\x00\x00\x18ftypheic"),
              attached("anim.gif", b"GIF89a"), attached("pic.webp", b"RIFF\x00\x00\x00\x00WEBP")]
    codex = {"command": "codex", "args": ["exec", "-"]}
    opencode = {"command": "opencode", "args": ["run"]}
    case("files_text", [A], files=[text])
    case("files_kinds", [A], files=kinds())
    case("files_codex_exec", [A], codex, files=images)
    case("files_codex_exec_rest", [A], {"command": "codex", "args": ["exec", "--json", "-"]}, files=images, watch=False)
    case("files_codex_exec_last", [A], {"command": "codex", "args": ["exec", "--json"]}, files=images)
    case("files_codex_exec_roots", [A, B], codex, files=[png])
    case("files_opencode", [A], opencode, files=images)
    case("files_opencode_model", [A], {"command": "opencode", "args": ["run", "--model", "m"]}, files=[text, png])
    case("files_opencode_unwatched", [A], opencode, files=[text, png], watch=False)
    case("files_opencode_serve", [A], {"command": "opencode", "args": ["serve"]}, files=[text, png])
    case("files_claude", [A, B], {"command": "claude", "args": ["-p"]}, files=[text, png])
    case("files_agy", [A], {"command": "agy", "args": []}, files=[text])
    case("files_bs", [A], {"command": "bs", "args": []}, files=[text])
    case("files_codex", [A], {"command": "codex", "args": CODEX_ARGS}, files=images)
    case("files_codex_roots", [A, B, ODD], {"command": "codex", "args": CODEX_ARGS}, files=[png])
    case("files_grok", [A], {"command": "grok", "args": GROK_ARGS}, files=[text, png])
    case("files_delegated", [A], files=[text], delegated=True)
    case("files_unwatched", [A], files=[text], watch=False)
    case("files_root_bad", ["@BASE@/link"], files=[text])
    case("files_missing_program", [A], {"command": "nosuch", "args": []}, files=[text])
    case("files_hundred", [A], files=[attached(f"n{i}.txt", f"{i}\n".encode()) for i in range(100)])
    case("files_too_many", [A], files=[attached(f"n{i}.txt") for i in range(101)])
    case("files_names", [A], files=[attached("q\"b\\s \u00e9 \U0001f642 ..."), attached("n" * 251 + ".txt"), attached("a b")])
    bad = {"empty": "", "dot": ".", "dots": "..", "slash": "a/b", "backslash": "a\\b", "tab": "a\tb",
           "del": "a\x7fb", "c1": "a\u0085b", "long": "n" * 256}
    for key, name in bad.items():
        case("files_name_" + key, [A], files=[text, attached(name)])
    case("files_big", [A], files=[attached("big", b"x", 50 * MIB)])
    case("files_image_big", [A], files=[attached("big.png", PNG, 10 * MIB + 1 - len(PNG))])
    case("files_image_fit", [A], files=[attached("fit.png", PNG, 10 * MIB - len(PNG))])
    deep = "tmp/" + "/".join(["d" * 100] * 5)
    case("files_list_long", [A], tmp="@BASE@/" + deep, mkdir=[deep],
         files=[attached('"' * 255) for _ in range(100)])
    case("files_tmp_missing", [A], tmp="@BASE@/nosuch", files=[text])
    case("files_tmp_file", [A], tmp="@BASE@/file", files=[text])
    case("files_tmp_odd_missing", [A], tmp="@BASE@/no\"pe\\", files=[text])
    case("files_tmp_odd", [A], tmp="@BASE@/tmp/q\"b\\", mkdir=["tmp/q\"b\\"], files=[text])
    case("files_tmp_dots", [A], tmp="@BASE@//tmp/./", files=[text])
    case("files_tmp_slash", [A], tmp="@BASE@/tmp/", files=[text])


def lean():
    claude = {"command": "claude", "args": ["-p"]}
    codex = {"command": "codex", "args": CODEX_ARGS}
    case("lean_claude", [A], claude, lean=True)
    case("lean_claude_roots", [A, B], claude, lean=True)
    case("lean_claude_model", [A], {"command": "claude", "args": ["-p", "--model", "m", "--effort", "high"]}, lean=True)
    case("lean_claude_unwatched", [A], claude, lean=True, watch=False)
    case("lean_claude_text", [A], {"command": "claude", "args": ["chat"]}, lean=True)
    case("lean_codex", [A], codex, lean=True)
    case("lean_codex_roots", [A, B, ODD], codex, lean=True)
    case("lean_codex_exec", [A], {"command": "codex", "args": ["exec", "-"]}, lean=True)
    case("lean_opencode", [A], {"command": "opencode", "args": ["run"]}, lean=True)


def ev(kind, **fields):
    """A structured brainshell event of type kind."""
    return dict(type=kind, **fields)


START = ev("start", session="s1", model="m1")
RESULT = ev("result", session="s1", text="done")
USAGE = ev("usage", input=1, output=2, cached=3, window=4, budget=5)
STREAM = 32 * MIB


def line(item, ident="turn"):
    """The bytes fake/launch writes for an event."""
    return len(json.dumps(dict(item, id=ident, version=1), ensure_ascii=False, separators=(",", ":")).encode()) + 1


def shell(file, roots=(A,), base=None, **fields):
    """A structured brainshell case: `events` plays after the request, and
    `help`, `protocol` and their statuses replace the defaults."""
    script = {}
    for key in ("events", "help", "help_status", "protocol", "protocol_status", "status"):
        if key in fields:
            script[key] = fields.pop(key)
    case(file, list(roots), base or {"command": "bs", "args": []}, shell=script, **fields)


def shells():
    full = [START, ev("text", text="Hel"), ev("text", text="lo"), ev("tool", name="bash"),
            ev("tool_done", name="bash", failed=False, lines=1), ev("tool_done", name="grep", failed=True, lines=3),
            ev("tool_done", name="ls", failed=False), ev("progress", message="Thinking\tabout\nit"), USAGE,
            ev("result", session="s1", text="Hello")]
    shell("shell_basic", events=full)
    shell("shell_reply_only", events=[START, RESULT])
    shell("shell_unwatched", events=[START, ev("text", text="hi"), RESULT], watch=False)
    shell("shell_unwatched_usage", events=[START, USAGE, RESULT], watch=False)
    shell("shell_wait_input", events=[START, RESULT, {"do": "wait"}])
    shell("shell_model_short", base={"command": "bs", "args": ["-m", "big"]}, events=[START, RESULT])
    shell("shell_model_run", base={"command": "bs", "args": ["run", "--model", "x", "more"]}, events=[START, RESULT])
    shell("shell_model_last", base={"command": "bs", "args": ["-m"]}, events=[START, RESULT])
    shell("shell_model_twice", base={"command": "bs", "args": ["-m", "a", "--model", "b"]}, events=[START, RESULT])
    shell("shell_run_twice", base={"command": "bs", "args": ["run", "run"]}, events=[START, RESULT])
    shell("shell_context", events=[START, RESULT], context="History.\n")
    shell("shell_context_unwatched", events=[START, RESULT], context="History.\n", watch=False)
    shell("shell_delegated", events=[START, RESULT], context="History.\n", delegated=True)
    shell("shell_session", events=[START, RESULT], session="s0")
    shell("shell_session_delegated", events=[START, RESULT], session="s0", context="History.\n", delegated=True)
    shell("shell_session_scope", events=[START, RESULT], session="s0", scope="other", context="History.\n",
          delegated=True)
    shell("shell_session_odd", events=[START, RESULT], session="s\"0\\\té")
    shell("shell_files", events=[START, RESULT], files=[attached("a.txt")])
    shell("shell_files_unwatched", events=[START, RESULT], files=[attached("a.txt")], watch=False)
    shell("shell_roots", [A, B], events=[START, RESULT])
    shell("shell_odd_prompt", events=[START, RESULT], prompt="tab\tquote\" é \u0001 \u2028 end")
    shell("shell_permission", events=[START, ev("permission", what="rm -rf x"), {"do": "read"}, RESULT],
          watch=False)
    shell("shell_permission_twice", events=[START, ev("permission", what="a"), {"do": "read"},
                                            ev("permission", what="b"), {"do": "read"}, RESULT], watch=False)
    shell("shell_permission_label", events=[START, ev("permission", what="")], watch=False)
    shell("shell_crlf", events=[START, {"do": "raw", "hex": (json.dumps(dict(RESULT, id="turn", version=1)) + "\r\n").encode().hex()}])
    shell("shell_partial_last", events=[START, {"do": "raw", "hex": json.dumps(dict(RESULT, id="turn", version=1)).encode().hex()}])
    shell("shell_partial_bad", events=[START, {"do": "raw", "hex": b'{"id":"turn"'.hex()}])
    shell("shell_error_event", events=[ev("error", message="bad\u0007 thing\nhere\u0085!")])
    shell("shell_error_long", events=[START, ev("error", message="é" * 600)])
    shell("shell_error_empty", events=[ev("error", message="")])
    shell("shell_error_no_message", events=[ev("error")])
    shell("shell_error_number", events=[ev("error", message=5)])
    shell("shell_error_mismatched", events=[ev("error", message="x", id="other")])
    shell("shell_mismatch_id", events=[dict(START, id="other")])
    shell("shell_mismatch_id_number", events=[dict(START, id=1)])
    shell("shell_mismatch_version", events=[dict(START, version=2)])
    shell("shell_mismatch_version_text", events=[dict(START, version="1")])
    shell("shell_mismatch_version_float", events=[{"do": "raw", "hex": b'{"id":"turn","version":1.0,"type":"start"}\n'.hex()}])
    shell("shell_mismatch_array", events=["[1]"])
    shell("shell_mismatch_string", events=['"turn"'])
    shell("shell_duplicate_keys", events=['{"id":"x","id":"turn","version":2,"version":1,"type":"text","type":"start","session":"s1","model":"m1"}', RESULT])
    shell("shell_invalid_json", events=['{"id":'])
    shell("shell_invalid_trailing", events=['{} x'])
    shell("shell_blank_line", events=[START, ""])
    shell("shell_bad_utf8", events=[START, {"do": "raw", "hex": b'{"type":"te\xffxt"}\n'.hex()}])
    shell("shell_bad_utf8_end", events=[START, {"do": "raw", "hex": b'{"a":1}\xe2\x82\n'.hex()}])
    shell("shell_no_type", events=[{}])
    shell("shell_type_number", events=[START, ev(5)])
    shell("shell_expected_start", events=[ev("text", text="hi")])
    shell("shell_start_no_session", events=[ev("start", model="m1")])
    shell("shell_start_no_model", events=[ev("start", session="s1")])
    shell("shell_start_empty_session", events=[ev("start", session="", model="m1")])
    shell("shell_start_control", events=[ev("start", session="a\u0001", model="m1")])
    shell("shell_start_c1", events=[ev("start", session="s1", model="a\u0085b")])
    shell("shell_start_del", events=[ev("start", session="s1", model="a\u007fb")])
    shell("shell_start_tab", events=[ev("start", session="s\t1\n", model="m\t1\n"), ev("result", session="s\t1\n", text="ok")])
    shell("shell_start_label_fit", events=[ev("start", session="s1", model="é" * 4096), RESULT])
    shell("shell_start_label_long", events=[ev("start", session="s1", model="m" * 8193)])
    shell("shell_start_twice", events=[START, START])
    shell("shell_unknown", events=[START, ev("thinking", text="x")])
    shell("shell_text_number", events=[START, ev("text", text=1)])
    shell("shell_text_empty", events=[START, ev("text", text=""), RESULT])
    shell("shell_text_limit", events=[START, {"do": "text", "bytes": 2 * MIB}, ev("text", text="x")])
    shell("shell_text_fit", events=[START, {"do": "text", "bytes": 2 * MIB - 1}, ev("text", text="x"), RESULT])
    shell("shell_tool_no_status", events=[START, ev("tool_done")])
    shell("shell_tool_status_text", events=[START, ev("tool_done", name="a", failed="yes")])
    shell("shell_tool_empty_name", events=[START, ev("tool", name="")])
    shell("shell_tool_no_name", events=[START, ev("tool_done", failed=True)])
    shell("shell_tool_odd_name", events=[START, ev("tool", name="  a\tb\u202ec  "), RESULT])
    shell("shell_tool_lines", events=[START, ev("tool_done", name="a", failed=False, lines=0),
                                      ev("tool_done", name="b", failed=False, lines=-1),
                                      {"do": "raw", "hex": b'{"type":"tool_done","name":"c","failed":false,"lines":1.0,"id":"turn","version":1}\n'.hex()},
                                      ev("tool_done", name="d", failed=False, lines="2"),
                                      ev("tool_done", name="e", failed=False, lines=18446744073709551615),
                                      ev("tool_done", name="f", failed=False, lines=18446744073709551616),
                                      ev("tool_done", name="g", failed=False, lines=None), RESULT])
    shell("shell_progress_empty", events=[START, ev("progress", message="")])
    shell("shell_usage_missing", events=[START, ev("usage", input=1, output=2, cached=3, window=4)])
    shell("shell_usage_negative", events=[START, ev("usage", input=-1, output=2, cached=3, window=4, budget=5)])
    shell("shell_usage_float", events=[START, {"do": "raw", "hex": b'{"type":"usage","input":1,"output":2,"cached":3,"window":4e0,"budget":5,"id":"turn","version":1}\n'.hex()}])
    shell("shell_usage_big", events=[START, ev("usage", input=18446744073709551615, output=0, cached=0, window=0, budget=0), RESULT])
    shell("shell_usage_twice", events=[START, USAGE, ev("usage", input=9, output=8, cached=7, window=6, budget=5), RESULT])
    shell("shell_session_changed", events=[START, ev("result", session="s2", text="done")])
    shell("shell_result_bad_session", events=[START, ev("result", session="", text="done")])
    shell("shell_result_no_text", events=[START, ev("result", session="s1")])
    shell("shell_result_blank", events=[START, ev("result", session="s1", text=" \n\u3000\u2028")])
    shell("shell_result_nul", events=[START, ev("result", session="s1", text="a\u0000b")])
    shell("shell_result_spaced", events=[START, ev("result", session="s1", text="\u3000x\n")])
    shell("shell_result_first", events=[RESULT])
    shell("shell_data_after", events=[START, RESULT, ev("progress", message="late")])
    shell("shell_blank_after", events=[START, RESULT, ""])
    shell("shell_bad_utf8_after", events=[START, RESULT, {"do": "raw", "hex": "ff0a"}])
    shell("shell_partial_after", events=[START, RESULT, {"do": "raw", "hex": "78"}])
    shell("shell_bad_session_after", events=[START, ev("result", session="s2", text="x"), "late"])
    shell("shell_ended", events=[START])
    shell("shell_ended_empty", events=[])
    shell("shell_ended_status", events=[START], status=1)
    shell("shell_too_many", events=[START, {"do": "repeat", "count": 262144, "event": USAGE}])
    shell("shell_many_fit", events=[START, {"do": "repeat", "count": 262143, "event": USAGE}, RESULT])
    fill = STREAM - line(START) - line(RESULT)
    shell("shell_stream_fit", events=[START, {"do": "pad", "event": USAGE, "size": fill}, RESULT])
    shell("shell_stream_over", events=[START, {"do": "pad", "event": USAGE, "size": fill + 1}, RESULT])
    shell("shell_stream_cut", events=[START, {"do": "pad", "event": USAGE, "size": fill + 2}, RESULT])
    shell("shell_stderr_fit", events=[{"do": "stderr", "bytes": 8 * MIB}, START, RESULT])
    shell("shell_stderr_limit", events=[{"do": "stderr", "bytes": 8 * MIB + 1}, {"do": "wait"}])
    shell("shell_exit_status", events=[START, RESULT], status=3)
    shell("shell_killed", events=[START, RESULT, {"do": "kill", "signal": 15}])
    shell("shell_help_partial", help="Usage:\n  bs protocol\n")
    shell("shell_help_words", help="  bs\tprotocol  now\nbs   rpc\n", events=[START, RESULT])
    shell("shell_help_described", help="Usage:\n  bs protocol  Print it\n  bs rpc\n", events=[START, RESULT])
    shell("shell_help_unicode", help="bs\u2003protocol\r\n\u00a0bs\u0085rpc x", events=[START, RESULT])
    shell("shell_help_status", help_status=1)
    shell("shell_help_bad_utf8", help={"hex": (USAGE_TEXT + "\xff").encode("latin-1").hex()})
    shell("shell_protocol_version", protocol='{"version":2,"capabilities":[]}')
    shell("shell_protocol_version_text", protocol='{"version":"1"}')
    shell("shell_protocol_version_float", protocol='{"version":1.0}')
    shell("shell_protocol_array", protocol='[{"version":1}]')
    shell("shell_protocol_no_caps", protocol='{"version":1}')
    shell("shell_protocol_caps_object", protocol='{"version":1,"capabilities":{"turn":1}}')
    shell("shell_protocol_missing_cap", protocol=json.dumps({"version": 1, "capabilities": CAPS[:7] + CAPS[8:]}))
    shell("shell_protocol_escaped", events=[START, RESULT], protocol='{"capabilities":[1,{"a":["turn"]},null,"\\u0074urn","text","tool","tool_done",' '"progress","usage","permission","cancel","resume","result","turn ","\\"x"],"version":2,"version":1}')
    shell("shell_protocol_spaced", events=[START, RESULT], protocol=' \n{ "version" : 1 , "capabilities" : %s }\n ' % json.dumps(CAPS))
    shell("shell_protocol_invalid", protocol='{"version":1,')
    shell("shell_protocol_trailing", protocol='{} x')
    shell("shell_protocol_empty", protocol="")
    shell("shell_protocol_status", protocol_status=2)
    shell("shell_protocol_big", protocol=" " * MIB + "{}")
    shell("shell_protocol_fit", events=[START, RESULT], protocol=" " * (MIB - 2 - len(json.dumps({"version": 1, "capabilities": CAPS}))) + json.dumps({"version": 1, "capabilities": CAPS}) + "\n")
    shell("shell_protocol_bad_utf8", protocol={"hex": "7b22ff227d"})
    shell("shell_root_bad", ["@BASE@/link"], events=[START, RESULT])


def dispatched():
    """Profiles at the edges of the shapes execute runs on Codex's app
    server and Grok's stdio agent; every other one runs as text."""
    fixed = CODEX_ARGS[:4]
    effort, tier = "model_reasoning_effort=high", "service_tier=fast"
    for name, args in [
        ("codex_model", fixed + ["--model", "m", "-"]),
        ("codex_settings", fixed + ["--model", "m", "-c", effort, "-c", tier, "-"]),
        ("codex_tier_only", fixed + ["-c", tier, "-"]),
        ("codex_effort_prefix", fixed + ["-c", "model_reasoning_effort=", "-"]),
        ("codex_three_settings", fixed + ["-c", effort, "-c", tier, "-c", effort, "-"]),
        ("codex_other_setting", fixed + ["-c", "model=x", "-"]),
        ("codex_odd_setting", fixed + ["-c", "-"]),
        ("codex_model_twice", fixed + ["--model", "a", "--model", "b", "-"]),
        ("codex_model_alone", fixed + ["--model", "-"]),
        ("codex_no_dash", fixed + ["--model", "m"]),
        ("codex_fixed_only", fixed),
        ("codex_settings_first", fixed + ["-c", effort, "--model", "m", "-"]),
        ("codex_read_only", ["exec", "--skip-git-repo-check", "--sandbox", "read-only", "-"]),
    ]:
        case("dispatch_" + name, [A], {"command": "codex", "args": args})
    case("dispatch_codex_path", [A], {"command": "@BASE@/bin/codex", "args": CODEX_ARGS})
    for name, args in [
        ("grok_model", GROK_ARGS + ["--model", "m"]),
        ("grok_model_effort", GROK_ARGS + ["--model", "m", "--reasoning-effort", "high"]),
        ("grok_effort_only", GROK_ARGS + ["--reasoning-effort", "high"]),
        ("grok_effort_first", GROK_ARGS + ["--reasoning-effort", "high", "--model", "m"]),
        ("grok_extra", GROK_ARGS + ["--model", "m", "--reasoning-effort", "high", "x"]),
        ("grok_model_alone", GROK_ARGS + ["--model"]),
        ("grok_other_file", ["--prompt-file", "/dev/fd/0"]),
    ]:
        case("dispatch_" + name, [A], {"command": "grok", "args": args})
    case("dispatch_grok_unwatched", [A], {"command": "grok", "args": GROK_ARGS}, watch=False)


def main():
    shutil.rmtree(out, ignore_errors=True)
    os.makedirs(out)
    folders()
    several()
    environments()
    failures()
    brainshell()
    files()
    lean()
    shells()
    dispatched()


if __name__ == "__main__":
    main()
