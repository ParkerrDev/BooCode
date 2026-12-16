"""Assemble the private send task, retaining the file-free controller entry point."""
import os
from pathlib import Path
import re
import runpy
import subprocess
import sys
import tempfile

HERE = Path(__file__).resolve().parent


def split(source, marker):
    if source.count(marker) != 1:
        raise ValueError(f"expected one {marker!r} in private source")
    return source.split(marker)


def scoped(text):
    # Kern forbids shadowing across includes. Qualify the controller
    # fields that are also local names in the native table codec.
    fields = r'\b(count|base|previous|started|length|size|token|slot)\b'
    return re.sub(r'"[^"]*"|#[^\n]*|' + fields,
                  lambda m: "send_" + m[1] if m[1] else m[0], text)


def source(*, arm=False):
    # Reuse private session directory checks, lock, slot allocation and atomic
    # publication. Keep a separate file namespace even in the same directory.
    recovery = (HERE.parent / "recovery/session.kn").read_text()
    private, _ = split(recovery, "  # Candidate columns")
    _, private = split(private, "task {")
    globals_, rest = split(private, "  buf header[")
    _, files = split(rest, '  include "forms/native/storage.kn"')
    before, after = split(files, 'put(path,directory_n,"/")')
    files = before + 'put(path,directory_n,"/send.")' + after
    controller = (HERE / "controller.kn").read_text()
    prefix, _ = split(controller, "  proc main()")
    data, actions = split(prefix, "  proc offset(r)")
    blocks = runpy.run_path(str(HERE / "digest_source.py"))
    digest_fields, digest = blocks["digest_source"](arm=arm).split("  proc ", 1)
    bridge_fields, bridge = (HERE / "bridge.kn").read_text().split("  proc ", 1)
    live, receipts = split((HERE / "durable.kn").read_text(), "  proc receipt()")
    return "".join([scoped(data), globals_, (HERE / "state.kn").read_text(),
                    digest_fields, bridge_fields, '  include "forms/native/storage.kn"\n', files,
                    "  proc offset(r)", scoped(actions), scoped((HERE / "snapshot.kn").read_text()),
                    "  proc ", digest, scoped(live), "  proc ", scoped(bridge),
                    "  proc receipt()", scoped(receipts), "}\n"])



def build(output, program, *, arm=False):
    tree = Path(os.environ["KERN_TREE"])
    compiler = Path(os.environ["KERN"])
    target = []
    if arm:
        compiler = tree / "slop-cross"
        if not compiler.is_file():
            compiler = tree / "kern-cross"
        target = ["--target", "aarch64"]
    with tempfile.TemporaryDirectory(dir=os.environ.get("TMPDIR", "/var/tmp")) as work:
        task = Path(work) / "private.kn"
        task.write_text(program)
        subprocess.run([compiler, "--json", "build", task, "--include", tree,
                        "--io", "--files", *target, "-o", output], check=True)


if __name__ == "__main__":
    build(sys.argv[1], source())
