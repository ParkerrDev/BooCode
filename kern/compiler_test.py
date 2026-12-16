"""Exercise both public tool names from disposable checkout paths."""
import os
from shutil import copytree, which
from pathlib import Path
import subprocess
from tempfile import TemporaryDirectory

from grapheme_source import scanner

PORT = Path(__file__).resolve().parent
COMPILER = Path(os.environ["KERN"])
TREE = Path(os.environ["KERN_TREE"])
SCRIPT = """
set -euo pipefail
source "$1/env.sh"
cd "$1/core"
source ../env.sh
[[ $KERN == "$SLOP" && $KERN_TREE == "$SLOP_TREE" && $P3_KERN == "$1" ]]
printf '%s\\n' "$KERN" "$KERN_TREE"
"""


def resolve(root, expected, **options):
    env = dict(HOME=str(root), PATH=str(root), **options)
    p = subprocess.run([which("bash"), "-c", SCRIPT, "test", PORT], cwd=root, env=env,
                       capture_output=True, timeout=10, text=True)
    if not expected:
        assert p.returncode and "Set SLOP or KERN" in p.stderr, p
        return
    assert not p.returncode and not p.stderr, p
    assert p.stdout.splitlines() == [str(root/expected), str(root)], p
    return Path(p.stdout.splitlines()[0])


def build(root, compiler):
    binary = root/"core"
    subprocess.run([compiler, "build", PORT/"core/core.kn", "--include", root,
                    "--io", "-o", binary], timeout=30, check=True)
    reference = PORT/"core/reference"
    result = subprocess.run([binary, "body_valid"], input=(reference/"body_valid.in").read_bytes(),
                            capture_output=True, timeout=10, check=True)
    assert result.stdout == (reference/"body_valid.out").read_bytes() and not result.stderr


def check_scanner():
    # The terminal extracts the forward scan. The desktop also needs Backspace.
    source = scanner(TREE / "rune")
    assert 'include "grapheme/' not in source
    markers = ("  proc gb_entry(", "  proc gb_scan(", "  proc gb_delete(", "  proc gb_seek(")
    assert all(source.count(marker) == 1 for marker in markers)
    positions = [source.index(marker) for marker in markers]
    assert positions == sorted(positions)


def check(root):
    (root/"dirname").symlink_to(which("dirname"))
    (root/"slop").symlink_to(COMPILER)
    resolve(root, None)  # No adjacent Rune tree, so an unrelated command is ignored.
    (root/"rune").mkdir()
    copytree(TREE/"text", root/"text")
    resolve(root, "slop", SLOP="./slop")
    resolve(root, "slop", KERN_TREE=".")
    build(root, resolve(root, "slop"))
    (root/"kern").symlink_to(COMPILER)
    resolve(root, "slop", SLOP_TREE=".")
    resolve(root, "kern", KERN="./kern")
    resolve(root, "slop", KERN="./slop")
    resolve(root, None, SLOP="./missing")
    (root/"slop").unlink()
    resolve(root, "kern", SLOP_TREE=".")
    build(root, resolve(root, "kern", KERN_TREE="."))
    (root/"kern").unlink()
    resolve(root, None, KERN_TREE=".")


if __name__ == "__main__":
    check_scanner()
    with TemporaryDirectory(prefix="p3 tools ") as folder:
        check(Path(folder))
    print("compiler discovery, relative paths and two core replays passed")
