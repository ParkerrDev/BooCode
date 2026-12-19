"""Run negative protocol cases inside the same compiled viewer procedures."""
import os
from pathlib import Path
from struct import pack
from subprocess import run
from tempfile import TemporaryDirectory

from build import HERE, change, viewer_source


def check():
    with TemporaryDirectory() as tmp:
        src = Path(tmp) / "viewer.kn"
        out = src.with_suffix("")
        viewer = change(viewer_source(), "  proc main() {", "  proc launcher() {")
        src.write_text(viewer.rstrip().removesuffix("}") + (HERE / "native_wire_test.kn").read_text() + "}\n")
        run([os.environ["KERN"], "--json", "build", src, "--include", HERE, "--io", "--files", "--spawn",
             "-o", out], check=True, timeout=30)
        stage = Path(tmp) / ("0123456789" * 5)
        other = stage.with_name("1" + stage.name[1:])
        for directory in (stage, other):
            directory.mkdir(mode=0o700)
        (stage / "file-0.log").write_bytes(b"unrelated")
        (other / "file-0.txt").write_bytes(b"replacement")
        result = run([out], cwd=tmp, capture_output=True, timeout=10)
        assert (stage / "file-0.log").read_bytes() == b"unrelated"
        assert (other / "file-0.txt").read_bytes() == b"replacement"
        assert result.returncode == 0, (result.returncode, result.stderr[:240])
        assert result.stdout == pack("<cq32s32s", b"Y", 61, b"a" * 32, b"b" * 32)
        assert not result.stderr
        print("native wire passed directory identity, unrelated file, fragment, identity, bounds, expiry, replay, collision and single-write checks")


if __name__ == "__main__":
    check()
