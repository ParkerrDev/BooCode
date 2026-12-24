"""Select the private release digest block implementation for the target compiler."""
from functools import cache
import os
from pathlib import Path
import subprocess
import sys
from tempfile import TemporaryDirectory

HERE = Path(__file__).resolve().parent
PROBE = """task {
  buf state_[44];
  buf input_[64];
  proc main() { return b3compress(state_,input_,0,64); }
}
"""


@cache
def has_compression(compiler, arm):
    with TemporaryDirectory(dir=os.environ.get("TMPDIR", HERE)) as folder:
        root = Path(folder)
        probe = root / "block.kn"
        probe.write_text(PROBE)
        target = ["--target", "aarch64"] if arm else []
        result = subprocess.run([compiler, "build", probe, "--io", *target, "-o", root / "block"],
                                capture_output=True, text=True, timeout=30)
        if not result.returncode:
            return True
        if f"{probe}:4: E17 unknown name or forward call" in result.stderr:
            return False
        raise RuntimeError(result.stderr or result.stdout or "Cannot compile the digest probe.")


def digest_source(*, arm=False):
    source = (HERE / "digest.kn").read_text()
    compiler = Path(os.environ["KERN"])
    if arm:
        tree = Path(os.environ["KERN_TREE"])
        compiler = tree / "slop-cross"
        if not compiler.is_file():
            compiler = tree / "kern-cross"
    if has_compression(compiler, arm):
        return source
    fields, body = source.split("  proc ", 1)
    for call, replacement in (
        ("b3compress(b3_state,arena,off+b3_at,b3_size)", "b3_portable(off+b3_at,b3_size,0)"),
        ("b3compress(b3_state,b3_tree,j*32,64)", "b3_portable(j*32,64,1)"),
    ):
        if body.count(call) != 1:
            raise ValueError("Release digest block interface changed")
        body = body.replace(call, replacement)
    return fields + (HERE / "compress.kn").read_text() + "  proc " + body


if __name__ == "__main__":
    with TemporaryDirectory(dir=os.environ.get("TMPDIR", HERE)) as folder:
        root = Path(folder)
        (root / "digest.kn").write_text(digest_source())
        subprocess.run([os.environ["KERN"], "build", HERE / "digests.kn", "--include", root,
                        "--io", "-o", sys.argv[1]], check=True)
