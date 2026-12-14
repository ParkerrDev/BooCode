"""Exercise the native scene reader without opening a window."""
from pathlib import Path
import subprocess
import tempfile

scene = Path("reference/compact-black.kn").read_bytes()
marker = b'1 1 8 "Claude"'
history = scene.split(b"table messages {", 1)[0] + b"table messages {\n  thread id role body\n"


def messages(n):
    rows = [f'  8 {i} "user" "hi"\n'.encode() for i in range(1, n + 1)]
    return history + b"".join(rows) + b"}\n"


def run(path, data):
    path.write_bytes(data)
    return subprocess.run(["build/desktop", path], capture_output=True, timeout=5)


def check(path):
    baseline = run(path, scene)
    baseline.check_returncode()
    if not baseline.stdout or baseline.stderr:
        raise SystemExit("expected a complete compact scene")
    for data in (scene.replace(b"reopen", br"reop\u0065n"),
                 scene + b"# end"):
        result = run(path, data)
        if result.returncode or result.stdout != baseline.stdout or result.stderr:
            raise SystemExit(f"equivalent scene changed layout: {result.stderr!r}")
    full = run(path, messages(128))
    if full.returncode or b"edit-128\t" not in full.stdout:
        raise SystemExit(f"lost the last supported message: {full.stderr!r}")
    invalid = [
        (scene.rstrip()[:-1], b"closing brace"),
        (scene.replace(b"table window", b"data window"), b"expected table"),
        (scene.replace(b"table panes {", b"table panes {\n}"), b"column name"),
        (scene.replace(marker, b"1 1 8"), b"wrong number"),
        (scene.replace(marker, b'2 1 8 "Claude"'), b"active pane"),
        (scene.replace(b"reopen", b"\xff"), b"UTF-8"),
        (scene.replace(b"reopen", br"\q"), b"bad escape"),
        (scene.replace(b"reopen", br"\ud800\u0058"), b"surrogate"),
        (scene.replace(b"reopen", br"\udc00"), b"surrogate"),
        (scene + b"#" * (1024 * 1024), b"too large"),
        (messages(129), b"too many messages"),
    ]
    for data, reason in invalid:
        result = run(path, data)
        if result.returncode <= 0 or result.stdout or reason not in result.stderr:
            raise SystemExit(f"expected refusal {reason!r}, got {result.returncode}, {result.stderr!r}")
    print(f"desktop state: {len(invalid)} refusals, equivalent layouts and message limit passed")


with tempfile.TemporaryDirectory() as tmp:
    check(Path(tmp) / "scene.kn")
