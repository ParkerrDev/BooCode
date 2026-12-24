#!/usr/bin/env python3
"""Build one temporary P3 test program for AArch64 and run it through QEMU."""
import os
from pathlib import Path
from shlex import quote
import shutil
import subprocess
import sys


def main(args):
    if len(args) < 3 or args[-2] != "-o" or "build" not in args:
        raise SystemExit("expected a test build ending in -o OUTPUT")
    tree = Path(os.environ["KERN_TREE"])
    compiler = tree / "slop-cross"
    if not compiler.is_file():
        compiler = tree / "kern-cross"
    emulator = shutil.which("qemu-aarch64-static")
    if not emulator:
        raise SystemExit("AArch64 replay needs qemu-aarch64-static")
    output = Path(args[-1]).absolute()
    image = str(output) + ".arm"
    subprocess.run([compiler, *args[:-2], "--target", "aarch64", "-o", image], check=True)
    # Preserve PID and pipe ownership across cancellation. Some fixtures
    # clear PATH and change directory before starting the next task.
    command = f'exec {quote(str(Path(emulator).absolute()))} -0 "$0" {quote(image)} "$@"'
    output.write_text("#!/bin/sh\n" + command + "\n")
    output.chmod(0o700)


if __name__ == "__main__":
    main(sys.argv[1:])
