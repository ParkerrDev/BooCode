"""Replay offscreen Rune editor transitions and refuse unsupported actions."""
import json
import re
import subprocess
import tempfile
from pathlib import Path

from compare import parse_kern, rune_boxes

scene = Path("reference/split-black.kn").read_text()
rows = Path("reference/split-black.edits.kn").read_text().splitlines()
event = re.compile(r'  (\d+ \d+ -?\d+ -?\d+ "(?:[^"\\]|\\.)*") (\d+) (\d+) (\d+) (".*")')


def replay(path, actions):
    path.write_text(scene + "\ntable events {\n  key mods x y value\n" + "\n".join(actions) + "\n}\n")
    return subprocess.run(["build/desktop", path], timeout=10, capture_output=True)


def check(path):
    actions, expected = [], bytearray()
    if rows[:2] != ["table edits {", "  key mods x y value pane anchor focus draft"] or rows[-1] != "}":
        raise ValueError("invalid editor table")
    for line in rows[2:-1]:
        match = event.fullmatch(line)
        if not match:
            raise ValueError(line)
        action, pane, anchor, focus, draft = match.groups()
        actions.append(action)
        text = json.loads(draft).encode()
        expected.extend(f"{pane}\t{anchor}\t{focus}\t{len(text)}\n".encode() + text)
    result = replay(path, actions)
    if not actions or result.returncode or result.stderr or not result.stdout.startswith(expected):
        raise SystemExit(f"editor mismatch: {result.returncode} {result.stderr!r} {result.stdout!r}")
    final = parse_kern(result.stdout[len(expected):].decode())
    reference = rune_boxes("reference/edited-black.boxes.kn")
    if final != reference or list(final[0]) != list(reference[0]):
        raise SystemExit("edited tree or text width differs after replay")
    for bad in [['13 0 -1 -1 ""'], ['12 0 0 0 "ab"'], ['1 0 0 0 ""', '15 0 0 0 ""'],
                ['6 0 0 0 ""'] * 257]:
        result = replay(path, bad)
        if result.returncode <= 0 or result.stdout or not result.stderr:
            raise SystemExit(f"expected editor refusal for {bad[0]}")
    print(f"desktop editor: {len(actions)} snapshots, edited tree and four refusals passed")


with tempfile.TemporaryDirectory() as tmp:
    check(Path(tmp) / "editor.kn")
