"""Exercise the native scene reader without opening a window."""
from pathlib import Path
import subprocess
import tempfile

from compare import parse_kern

split = Path("reference/split-black.kn").read_bytes()
scene = Path("reference/compact-black.kn").read_bytes()
marker = b'1 1 8 "Claude"'
history = scene.split(b"table messages {", 1)[0] + b"table messages {\n  thread id role body\n"


def messages(n):
    rows = [f'  8 {i} "user" "hi"\n'.encode() for i in range(1, n + 1)]
    return history + b"".join(rows) + b"}\n"


def run(path, data):
    path.write_bytes(data)
    return subprocess.run(["build/desktop", path], capture_output=True, timeout=5)


def pane(path, data, n):
    result = run(path, data)
    result.check_returncode()
    tables = parse_kern(result.stdout.decode())
    return tuple({key: v for key, v in t.items() if f"/pane-{n}/" in key} for t in tables)


def isolation(path):
    left, right = (pane(path, split, i) for i in (1, 2))
    follow = split.replace(b"41000 ~", b"~ ~")
    edit = split.replace(b"Keep this draft.", br"One\nTwo\nThree")
    if not left[0] or not right[0] or pane(path, follow, 1) == left or pane(path, follow, 2) != right:
        raise SystemExit("scroll changed the wrong pane")
    if pane(path, edit, 2) == right or pane(path, edit, 1) != left:
        raise SystemExit("editing a draft changed the wrong pane")


def check(path):
    isolation(path)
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
        (split.replace(b'2 1 7 "Codex"', b'1 1 7 "Codex"'), b"duplicate pane"),
        (split.replace(b"41000 ~", b"-1 ~"), b"scroll offset"),
        (split.replace(b"41000 ~", b"17179869184001 ~"), b"scroll offset"),
        (split.replace(b'"black" 2 0 0', b'"black" 2 2 0'), b"window flag"),
        (split.replace(b'  7 201 ', b'  7 201 "user" "hi"\n' * 129 + b'  7 201 '), b"too many messages"),
        (scene.replace(b'  1 1 8 "Claude" "" ~ ~', b'  1 1 8 "Claude" "" ~ ~\n' * 5), b"one to four panes"),
    ]
    for share in (b"0 1056964608", b"1056964608 1062836635", b"-1 1", b"2143289344 0"):
        invalid.append((split + b"\ntable splits {\n  columns rows\n  " + share + b"\n}\n", b"split share"))
    invalid.append((split + b"\ntable splits {\n  columns rows\n  1 2\n  3 4\n}\n", b"split table"))
    for data, reason in invalid:
        result = run(path, data)
        if result.returncode <= 0 or result.stdout or reason not in result.stderr:
            raise SystemExit(f"expected refusal {reason!r}, got {result.returncode}, {result.stderr!r}")
    print(f"desktop state: {len(invalid)} refusals, equivalent layouts, pane isolation and message limit passed")


with tempfile.TemporaryDirectory() as tmp:
    check(Path(tmp) / "scene.kn")
