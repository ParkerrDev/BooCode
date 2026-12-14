"""Compare bytes, exit codes and live events with frozen Rust runs."""
from pathlib import Path
import selectors
import subprocess
import sys

HERE = Path(__file__).resolve().parent
RUN = Path(sys.argv[1]).resolve()


def exercise(provider, case, expected):
    prompt = case + ' "π"\n' + ("x" * 96000 if case == "pressure" else "")
    deadline = "500" if case == "timeout" else "5000"
    args = [RUN, provider, HERE / "fixture.py", deadline, prompt, RUN.parent]
    with subprocess.Popen(args, cwd=RUN.parent, env={}, stdin=subprocess.PIPE,
                          stdout=subprocess.PIPE, stderr=subprocess.PIPE, bufsize=0) as proc:
        prefix = b""
        try:
            if case == "cancel":
                # A buffered replay after process exit cannot pass this check.
                with selectors.DefaultSelector() as poll:
                    poll.register(proc.stdout, selectors.EVENT_READ)
                    if not poll.select(3):
                        raise AssertionError("missing live preview")
                    prefix = proc.stdout.readline()
                    if prefix != b"preview 7:waiting\n" or proc.poll() is not None:
                        raise AssertionError(f"unexpected live preview {prefix!r}")
            out, err = proc.communicate(b"!" if case == "cancel" else b"", timeout=8)
        except BaseException:
            proc.kill()
            proc.wait()
            raise
        status = {b"idle": 0, b"stopped": 130, b"timeout": 124}.get(expected.splitlines()[-1], 1)
        if (prefix + out, err, proc.returncode) != (expected, b"", status):
            raise AssertionError(f"{provider} {case}: expected {status} {expected[:500]!r}, "
                                 f"got {proc.returncode} {(prefix + out)[:500]!r} {err[:500]!r}")


cases = (HERE / "cases").read_text().splitlines()
files = {f"{name.replace(' ', '-')}.out" for name in cases}
if not files or len(files) != len(cases) or files != {p.name for p in (HERE / "reference").iterdir()}:
    raise SystemExit("provider cases and reference files disagree")
for line in cases:
    provider, case = line.split()
    expected = (HERE / "reference" / f"{provider}-{case}.out").read_bytes()
    exercise(provider, case, expected)
print(f"ok   provider ({len(cases)} Rust traces)")
