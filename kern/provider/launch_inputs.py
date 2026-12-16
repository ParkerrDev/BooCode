#!/usr/bin/env python3
"""Write transcripts/launch: requests that check how execute starts a
provider command line.

Usage: launch_inputs.py [DIR]

Each NAME.case holds one request. `command` and `args` are the profile's,
`roots` its project folders, `name` the profile name, `home` its account
folder, `watch` false for a request without a watched thread, `delegated`
true for a delegated one, `prompt` repeated `times` times, and `unlink` the
names to take out of BASE/bin before the run. `@BASE@` in a string stands
for the case's fresh folder, laid out by `layout` in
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


def main():
    shutil.rmtree(out, ignore_errors=True)
    os.makedirs(out)
    folders()
    several()
    environments()
    failures()
    brainshell()


if __name__ == "__main__":
    main()
