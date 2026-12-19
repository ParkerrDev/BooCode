"""Run each launcher against the same local, deliberately limited child protocol."""

import json
import os
import pty
import select
import shutil
import signal
import subprocess
import sys
import termios
from pathlib import Path
from struct import pack
from tempfile import TemporaryDirectory

BASE = Path(sys.argv[1]).resolve()
USAGE = (
    b"usage: viewer [--edit PRIVATE [--slot N] [--send PROFILE /path/to/executable [--preview] [--review-grok]]] STORE [THREAD ...]\n"
    b"       viewer --edit PRIVATE [--slot N] --codex THREAD NAME=/absolute/program VERSION /absolute/home [--codex ...] STORE [THREAD ...]\n"
    b"       viewer [--edit PRIVATE [--slot N]] --new-workspace /absolute/store\n"
)
ENTER = b"\x1b[?1049h\x1b[?25l\x1b[?2004h"
LEAVE = b"\x1b[0m\x1b[?25h\x1b[?2004l\x1b[?1049l"


def launch(
    root, opts, *, greeting=None, frame=bytes(8), diagnostic=None, sig=None, status=2
):
    master, slave = pty.openpty()
    original = termios.tcgetattr(slave)
    try:
        renderer = root / ".build/terminal"
        renderer.parent.mkdir(exist_ok=True)
        private = root / "private"
        store = root / "workspace"
        store.mkdir(exist_ok=True)
        args = [
            str(private)
            if a == "P"
            else str(store)
            if a == "S"
            else str(store / "inside")
            if a == "BAD"
            else a
            for a in opts
        ]
        cmd = [root / ".build/viewer"]
        if not cmd[0].exists():
            shutil.copy2(BASE / ".build/viewer", cmd[0])
        captured = root / "argv"
        captured.unlink(missing_ok=True)
        if greeting is None:
            greeting = b"a" * 32 + b"\n" if "--edit" in opts else b"view\n"
        renderer.write_text(f"""#!/usr/bin/python3 -I
import sys,os,json,time
from pathlib import Path
assert sys.argv[-3]=='--tty'
assert all(os.isatty(int(fd)) for fd in sys.argv[-2:])
Path({str(captured)!r}).write_text(json.dumps(sys.argv[1:-2]))
if {diagnostic is not None}:
    os.write(2,{diagnostic!r})
    raise SystemExit({status})
if '--new-workspace' not in sys.argv:
    for x in {greeting!r}:os.write(1,bytes([x]))
if os.read(0,1)!=bytes([1]):raise SystemExit(3)
if {sig is not None}:os.read(0,1)
else:os.write(1,{frame!r})
""")
        renderer.chmod(0o700)
        with subprocess.Popen(
            cmd + args,
            stdin=slave,
            stdout=slave,
            stderr=subprocess.PIPE,
            start_new_session=True,
            cwd=root,
            env={"PATH": ""},
        ) as child:
            try:
                out = b""
                if sig is not None:
                    assert select.select([master], [], [], 4)[0]
                    out = os.read(master, 512)
                    assert out == ENTER
                    child.send_signal(sig)
                result = child.wait(timeout=6)
                while select.select([master], [], [], 0)[0]:
                    out += os.read(master, 512)
                err = child.stderr.read()
                assert termios.tcgetattr(slave) == original
            finally:
                if child.poll() is None:
                    child.kill()
                    child.wait()
        argv = json.loads(captured.read_text()) if captured.exists() else None
        return result, out, err, argv
    finally:
        os.close(master)
        os.close(slave)


def suite(root):
    def run(*args, **kwargs):
        return launch(root, args, **kwargs)

    s = str(root / "workspace")
    for args, wanted in [
        (("S", "81"), [s, "--open-view", "81", "--tty"]),
        (
            ("--edit", "P", "--slot", "16", "S", "81"),
            [
                s,
                "--edit",
                "--local",
                "16",
                str(root / ".build/session"),
                "--rewind",
                str(root / ".build/rewind"),
                str(root / "private"),
                "81",
                "--tty",
            ],
        ),
        (("--new-workspace", "S"), [s, "--new-workspace", "--tty"]),
    ]:
        status, out, err, argv = run(*args)
        assert (status, out, err, argv) == (0, ENTER + LEAVE, b"", wanted), (
            status,
            out,
            err,
            argv,
        )
    print(
        "PASS",
        "fragmented view, slot 16 editor and workspace creation with exact argv, input and output TTYs, single ENTER and LEAVE",
    )
    for args in (
        ("--edit", "P", "--slot", "00", "S"),
        ("--edit", "P", "--slot", "17", "S"),
        ("--edit", "P", "--slot", "+1", "S"),
        ("--edit", "P", "--slot", "2", "S", "1", "2", "3", "4", "5"),
    ):
        code, out, err, argv = run(*args)
        assert code == 64 and not out and err == USAGE and argv is None, (
            args,
            code,
            err,
        )
    print("PASS", "four invalid option shapes refused before renderer")
    for args in (("--edit", "", "S"), ("--edit", "BAD", "S")):
        code, out, err, argv = run(*args)
        assert code in [64, 2] and not out and argv is None, (args, code, err)
        if not args[1]:
            assert code == 64 and err == USAGE
        else:
            assert code == 2 and b"Cannot edit" in err
    print("PASS empty and nested recovery paths refused before renderer")
    for args, bad in [
        (("S",), b"VIEW\n"),
        (("--edit", "P", "S"), b"A" * 32 + b"\n"),
        (("--edit", "P", "S"), b"a" * 32 + b"!"),
    ]:
        status, out, err, _ = run(*args, greeting=bad)
        assert status == 2 and not out and err, (status, out, err)
    print("PASS", "three invalid greetings refused before raw mode")
    for frame in (
        b"X",
        pack("<II", 1, 0) + b"X",
        pack("<II", 0, 7),
        pack("<II", 4294967295, 1),
    ):
        status, out, err, _ = run("S", frame=frame)
        assert status == 2 and out == ENTER + LEAVE and err, (status, out, err)
    print(
        "PASS",
        "short, nonzero, invalid pending and unsolicited relay records refused, terminal restored",
    )
    for msg in (
        b"ok\n",
        b"x" * 240 + b"\n",
        b"y" * 241 + b"\n",
        b"a\x1b[mb\n",
        b"\xff\n",
        b"\n",
        b"no newline",
        b"Z" * 240,
        b"W" * 241,
    ):
        code, out, err, _ = run("S", diagnostic=msg)
        assert code == 2 and not out
        visible = err.startswith(b"P3 Code: " + msg.rstrip(b"\n")) and msg != b"\n"
        if msg == b"no newline":
            assert visible and err == b"P3 Code: no newline\n"
        elif msg in (b"ok\n", b"x" * 240 + b"\n", b"Z" * 240):
            assert visible, (msg, err)
        else:
            assert msg.rstrip(b"\n") not in err or msg == b"\n", (msg, err)
    print(
        "PASS",
        "printable and 240-byte startup diagnostics relayed, 241-byte, escape and UTF-8 errors suppressed",
    )
    code, out, err, _ = run("S", diagnostic=b"wrong status", status=3)
    assert code == 2 and not out and b"wrong status" not in err
    print("PASS unexpected child status cannot supply a trusted startup diagnostic")
    for sig in (
        signal.SIGHUP,
        signal.SIGTERM,
        signal.SIGINT,
        signal.SIGQUIT,
        signal.SIGTSTP,
    ):
        status, out, err, _ = run("S", sig=sig)
        assert status == 128 + sig and out == ENTER + LEAVE, (sig, status, out, err)
    print("PASS", "five signal statuses and exact restoration")


if __name__ == "__main__":
    with TemporaryDirectory(dir=BASE) as d:
        suite(Path(d))
