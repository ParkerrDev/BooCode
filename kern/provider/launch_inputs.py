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
`mkdir` names folders under BASE to make first. `@BASE@` in a string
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


if __name__ == "__main__":
    main()
