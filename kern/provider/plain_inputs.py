#!/usr/bin/env python3
"""Write transcripts/plain: outputs of command lines that are not stream-json.

Each NAME.out holds the bytes the fake writes to standard output, and
NAME.case the command, arguments and behavior (see fake/claude). The events
come from Rust, never from this script:
`P3_KERN_REFERENCE=write cargo test --lib kern_reference` writes them to
reference/plain.
"""
import json
import pathlib

HERE = pathlib.Path(__file__).resolve().parent
OUT = HERE / "transcripts" / "plain"
REFUSED = "permission required: Bash(ls) cannot ask for approval"

CASES = {
    # Profiles that Format::detect does not take as stream-json.
    "basic": (b"Hello there.\n", {}),
    "print": (b"Hello from print.\n", {"args": ["--print"]}),
    "agent": (b"Agent says hi.\n", {"command": "agent", "args": ["run", "--quiet"]}),
    "opencode_chat": (b"chat reply\n", {"command": "opencode", "args": ["chat"]}),
    "opencode_effort": (b"effort reply\n", {"command": "opencode", "args": ["run", "--effort", "high"]}),
    "claude_odd": (b"odd\n", {"args": ["-p", "--model"]}),
    "claude_tools": (b"tools\n", {"args": ["-p", "--tools", "Bash"]}),
    "claude_pairs": (b"pairs\n", {"args": ["-p", "--model", "a", "--model", "b", "--model", "c", "--model", "d"]}),
    "claude_unknown": (b"unknown\n", {"args": ["-p", "--verbose", "x"]}),
    "claude_upper": (b"upper\n", {"args": ["-P"]}),
    "codex_exec": (b"codex plain\n", {"command": "codex", "args": ["exec", "--json", "-"]}),
    "grok_prompt": (b"grok plain\n", {"command": "grok", "args": ["--prompt", "x"]}),
    # Endings.
    "empty": (b"", {}),
    "blank": (" \n\t　 \r\n".encode(), {}),
    "exit": (b"partial", {"exit": 3, "stderr": "first line\nsecond line\n\n  \n"}),
    "exit_255": (b"", {"exit": 255, "stderr": "only\r\n"}),
    "exit_reply": (b"a full reply\n", {"exit": 1}),
    "signal_kill": (b"half", {"signal": 9}),
    "signal_term": (b"", {"signal": 15, "stderr": "terminated\n"}),
    "signal_usr1": (b"x", {"signal": 10}),
    "signal_hup": (b"x", {"signal": 1}),
    "signal_alarm": (b"x", {"signal": 14}),
    "signal_rt": (b"x", {"signal": 40}),
    "hint_long": (b"", {"exit": 1, "stderr": "é" * 300 + "x" * 300}),
    "hint_lossy": (b"", {"exit": 1, "stderr_hex": (b"warn\n\xff\xfebad\xe2\x82\n   \n\xc2\xa0\n").hex()}),
    "hint_cr": (b"", {"exit": 2, "stderr": "a\r\nlast\r"}),
    "hint_blank_lines": (b"", {"exit": 4, "stderr": "real\n 　 \n\n"}),
    "hint_only_blank": (b"", {"exit": 5, "stderr": " \n\t\n"}),
    "refused": (b"Done.\n", {"stderr": "note\n" + REFUSED + "\n"}),
    "refused_cr": (b"Done.\n", {"stderr": REFUSED + " now\r\n"}),
    "refused_exit": (b"Done.\n", {"exit": 1, "stderr": REFUSED + "\n"}),
    "refused_blank": (b"  \n", {"stderr": REFUSED + "\n"}),
    "refused_late": (b"Done.\n", {"stderr": "x\n" * 4096 + REFUSED + "\n"}),
    "refused_long": (b"Done.\n", {"stderr": REFUSED + " " + "é" * 500 + "\n"}),
    # Text as tokio reads it.
    "bad_utf8": (b"ab\xffcd", {"whole": True}),
    "bad_utf8_two": (b"ok \xe2\x28\xa1", {"whole": True}),
    "bad_utf8_three": (b"\xf0\x9f\x98\x28", {"whole": True}),
    "bad_utf8_surrogate": (b"x\xed\xa0\x80", {"whole": True}),
    "bad_utf8_after": (b"hello \xf0\x28", {"pause": [6, 0.5], "whole": True}),
    "incomplete_end": (b"abc\xe2\x82", {}),
    "split_chars": (("日本語 é \U0001f389 done\n" * 20).encode(), {"chunk": 1}),
    "crlf_nul": (b"line one\r\nline\x00two\r\n", {}),
    "reply_limit": (b"@BIG@", {"expand": [["@BIG@", "a", 2097152]]}),
    "reply_over": (b"@BIG@", {"expand": [["@BIG@", "a", 2097153]], "pause": [2097152, 0.5], "chunk": 65536}),
    "diag_limit": (b"after", {"diag": ["d", 8388609]}),
    "diag_exact": (b"", {"exit": 1, "diag": ["d", 8388608]}),
    "unread_big": (b"fine\n", {"unread": True, "times": 100000}),
    "prompt_big": (b"read it\n", {"times": 100000}),
    # Cancellation through execute.
    # Antigravity takes the prompt as an argument unless a print flag is
    # given. That happens in `command`, so these run the whole `execute`.
    "agy_basic": (b"antigravity reply\n", {"command": "agy", "cancel": "never"}),
    "agy_print": (b"printed\n", {"command": "agy", "args": ["--print"], "cancel": "never"}),
    "agy_prompt_flag": (b"prompted\n", {"command": "agy", "args": ["-m", "x", "--prompt"], "cancel": "never"}),
    "agy_print_value": (b"valued\n", {"command": "agy", "args": ["--print=x"], "cancel": "never"}),
    "agy_edge": (b"edge\n", {"command": "agy", "prompt": "x", "times": 119999, "cancel": "never"}),
    "agy_long": (b"never\n", {"command": "agy", "prompt": "x", "times": 120000, "cancel": "never"}),
    "cancel_hung": (b"partial ", {"hang": True, "cancel": "hung"}),
    "cancel_before": (b"x\n", {"cancel": "before"}),
}


def main():
    OUT.mkdir(parents=True, exist_ok=True)
    for old in OUT.iterdir():
        old.unlink()
    for name, (data, case) in CASES.items():
        (OUT / f"{name}.out").write_bytes(data)
        if case:
            (OUT / f"{name}.case").write_text(json.dumps(case, indent=1, ensure_ascii=False) + "\n")
    print(f"{len(CASES)} plain transcripts in {OUT.relative_to(HERE)}")


if __name__ == "__main__":
    main()
