"""Compare bytes, exit codes and live events with frozen Rust runs."""
import fcntl
from pathlib import Path
import time
import selectors
import subprocess
import sys

HERE = Path(__file__).resolve().parent
RUN = Path(sys.argv[1]).resolve()


def check_group(cwd):
    with (cwd / "live-group").open("rb") as lock:
        for _ in range(100):
            try:
                fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
                return
            except BlockingIOError:
                time.sleep(.01)
    raise AssertionError("cancelled process group still holds the lock")


def exercise(provider, case, expected):
    prompt = case + ' "π"\n' + ("x" * 96000 if case in ("pressure", "earlyclose") else "")
    deadline = "500" if case == "timeout" else "5000"
    cwd = RUN.parent
    fixture = HERE / "fixture.py"
    if provider == "grok":
        cwd = RUN.parent / case
        cwd.mkdir()
        fixture = HERE / "grok_fixture.py"
    args = [RUN, provider, fixture, deadline, prompt, cwd]
    with subprocess.Popen(args, cwd=RUN.parent, env={}, stdin=subprocess.PIPE,
                          stdout=subprocess.PIPE, stderr=subprocess.PIPE, bufsize=0) as proc:
        prefix = b""
        try:
            if case == "cancel":
                # A buffered replay after process exit cannot pass this check.
                with selectors.DefaultSelector() as poll:
                    poll.register(proc.stdout, selectors.EVENT_READ)
                    until = time.monotonic() + 3
                    while not prefix.endswith(b"\n") and len(prefix) < 64:
                        if not poll.select(max(0, until - time.monotonic())):
                            raise AssertionError("missing live preview")
                        chunk = proc.stdout.read(64)
                        if not chunk:
                            break
                        prefix += chunk
                    if prefix != b"preview 7:waiting\n" or proc.poll() is not None:
                        raise AssertionError(f"unexpected live preview {prefix!r}")
            out, err = proc.communicate(b"!" if case == "cancel" else b"", timeout=8)
        except BaseException:
            proc.kill()
            proc.wait()
            raise
        if (case == "cancel" and provider in ("claude", "grok")) or case == "brokenrpc":
            check_group(cwd)
        status = {b"idle": 0, b"stopped": 130, b"timeout": 124}.get(expected.splitlines()[-1], 1)
        if (prefix + out, err, proc.returncode) != (expected, b"", status):
            raise AssertionError(f"{provider} {case}: expected {status} {expected[:500]!r}, "
                                 f"got {proc.returncode} {(prefix + out)[:500]!r} {err[:500]!r}")


def invalid_arguments():
    args = ["claude", HERE / "fixture.py", "5000", "prompt", RUN.parent]
    checks = [(0, "unknown", 64), (1, "relative", 64), (2, "0", 64),
              (2, "3600001", 64), (3, b"\xff", 64), (4, "relative", 64),
              (1, RUN.parent / "absent", 127), (4, RUN.parent / "absent", 127)]
    for index, value, status in checks:
        changed = args.copy()
        changed[index] = value
        result = subprocess.run([RUN, *changed], input=b"", cwd=RUN.parent, env={},
                                capture_output=True, timeout=3)
        if (result.returncode, result.stdout, result.stderr) != (status, b"", b""):
            raise AssertionError(result)
    return len(checks)


cases = (HERE / "reference" / "cases.txt").read_text().splitlines()
files = {f"{name.replace(' ', '-')}.out" for name in cases}
if not files or len(files) != len(cases) or files | {"cases.txt", "launch", "review", "receipt", "opencode"} != {p.name for p in (HERE / "reference").iterdir()}:
    raise SystemExit("provider cases and reference files disagree")
for line in cases:
    provider, case = line.split()
    expected = (HERE / "reference" / f"{provider}-{case}.out").read_bytes()
    exercise(provider, case, expected)
exercise("codex", "brokenrpc", b"failed Provider pipe unavailable\n")
exercise("grok", "brokenrpc", b"failed Provider pipe unavailable\n")
exercise("grok", "interactive", (HERE / "reference" / "grok-permission.out").read_bytes())
print(f"ok   provider ({len(cases)} Rust traces, {invalid_arguments()} launch checks, RPC cleanup)")
