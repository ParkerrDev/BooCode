"""Run every case in reference/cases.txt against the Kern store.

A case line is `NAME COMMAND [ARGUMENT ...]`. A find argument is hex encoded so
that any bytes survive the line format. A trailing `!` marks a request the
Rust store refuses: the Kern store must exit nonzero with no output. The
cases run on a temporary copy of reference/store, because reading takes
the store's lock file.
"""
import os
import pathlib
import shutil
import subprocess
import sys
import tempfile


def case_args(line):
    name, command, *args = line.split(" ")
    refused = args[-1:] == ["!"]
    if refused:
        args.pop()
    if command == "find":
        args = [bytes.fromhex(args[0]).decode("utf-8")]
    return name, [command, *args], refused


def run(store, reference, data, line):
    name, args, refused = case_args(line)
    result = subprocess.run([store, data, *args], capture_output=True, timeout=60)
    if refused:
        if result.returncode == 0 or result.stdout:
            return f"{name}: expected a refusal, got status {result.returncode}"
        return None
    expected = (reference / f"{name}.out").read_bytes()
    if result.returncode != 0:
        return f"{name}: status {result.returncode}: {result.stderr.decode(errors='replace').strip()}"
    if result.stdout != expected:
        got = result.stdout.decode(errors="replace").splitlines()
        want = expected.decode().splitlines()
        for i, (a, b) in enumerate(zip(got, want)):
            if a != b:
                return f"{name}: line {i + 1} differs\n  kern: {a[:200]}\n  rust: {b[:200]}"
        return f"{name}: {len(got)} lines from kern, {len(want)} from rust"
    return None


def main():
    store, reference = sys.argv[1], pathlib.Path(sys.argv[2])
    lines = (reference / "cases.txt").read_text().splitlines()
    with tempfile.TemporaryDirectory(dir=os.environ.get("STORE_TMP")) as work:
        data = os.path.join(work, "store")
        shutil.copytree(reference / "store", data)
        failures = [f for f in (run(store, reference, data, line) for line in lines) if f]
    for failure in failures:
        print(failure)
    print(f"store: {len(lines) - len(failures)} of {len(lines)} cases match the rust store")
    sys.exit(1 if failures else 0)


if __name__ == "__main__":
    main()
