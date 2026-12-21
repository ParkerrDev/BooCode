import sys
from pathlib import Path
from struct import pack
from subprocess import run
from tempfile import TemporaryDirectory


def launch(program, root, child, body, limit=3000):
    cwd = bytes(root)
    command = root / "command"
    command.write_text("#!/usr/bin/python3 -I\nimport sys,time\n" + child)
    command.chmod(0o700)
    header = pack("<IIqIIIIII", 1, 0, 61, 1, 0, 0, 0, 0, len(body))
    packet = header + body + pack("<I", len(cwd)) + cwd
    return run(
        [program, "stdin", command, str(limit)],
        input=packet,
        timeout=12,
        check=False,
        capture_output=True,
    )


if __name__ == "__main__":
    with TemporaryDirectory() as d:
        program = Path(sys.argv[1]).resolve().with_name("provider")
        root = Path(d)
        base = "assert len(sys.argv)==1\nx=sys.stdin.buffer.read()\n"
        data = "夏".encode() * 43690 + b"ab"
        for reply in [b'"raw"\nsecond line\n\n', b"x" * 2097152]:
            child = base + (
                'sys.stdout.buffer.write(b"x"*2097152)'
                if len(reply) > 1000
                else f"sys.stdout.buffer.write({reply!r})"
            )
            result = launch(program, root, child, data)
            assert result.returncode == 0 and result.stdout == reply, result.returncode
        print("PASS exact raw UTF-8, quote, multi-line, blank line and 2 MiB inclusive")
        for body in [
            "b''",
            "b' '",
            "b'\\x00'",
            "b'\\xff'",
            "b'x'*2097153",
            "b'\\xe2\\x80\\x83'",
        ]:
            result = launch(
                program,
                root,
                base + "sys.stdout.buffer.write(" + body + ")",
                b"original",
            )
            assert result.returncode == 1 and not result.stdout, (
                body,
                result.returncode,
            )
        for child in ["raise SystemExit(4)", "time.sleep(1)"]:
            result = launch(program, root, base + child, b"original", 100)
            assert result.returncode == 1 and not result.stdout, result.returncode
        print(
            "PASS empty, Unicode whitespace, NUL, invalid UTF-8, overlong, nonzero exit and deadline rejected"
        )
