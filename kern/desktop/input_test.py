"""Replay offscreen Rune editor transitions and refuse unsupported actions."""
import json
import re
import subprocess
import tempfile
from pathlib import Path

from compare import parse_kern, rune_boxes
from host import HERE, connect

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


def search_fixture(folder):
    path = Path(folder) / "search.kn"
    source = (HERE / "reference/draft-black.kn").read_text().split("table messages {")[0]
    path.write_text(source + """table messages {
  thread id role body
}
table search {
  limit query
  30 ""
}
table results {
  id pane project name title provider status
}
""")
    return path


def alt_chords_type_nothing_off_macos():
    with connect("empty-light") as w:
        for mods, value in ((4, "d"), (5, "D")):
            w.send(12, mods, value=value)
            assert (w.record()[1], w.anchor, w.focus) == (b"", 0, 0)
        w.send(12, value="d")
        w.send(12, 1, value="D")
        assert (w.record()[1], w.anchor, w.focus) == (b"dD", 2, 2)


def clipboard():
    with connect("split-black") as w:
        w.send(11, 2, value="a")
        old = w.tree
        assert w.paste(old, "a\tb\r\nc\u2028d\r🙂") == "inserted"
        assert w.record()[1] == "a\tb\nc\u2028d\r🙂".encode()
        assert w.paste(old, "stale") == "changed"
        w.send(11, 2, value="z")
        assert w.selection() == "Keep this draft."
        frame = w.tree
        for text, status in (("", "empty"), ("x\0y", "limit"), ("x"*131073, "limit")):
            assert w.paste(frame, text) == status
            assert w.tree is frame and w.selection() == "Keep this draft."
        assert w.paste(frame, "a🙂béc") == "inserted"
        w.send(0)
        w.send(0, 1)
        assert w.anchor > w.focus and w.selection(cut=True) == w.selection() == "é"
        assert w.record()[1] == "a🙂béc".encode()
        w.send(6)
        assert w.record()[1] == "a🙂bc".encode()
        w.send(11, 2, value="z")
        assert w.selection() == "é"
        w.send(11, 2, value="a")
        assert w.paste(w.tree, "\r\n"*65536) == "inserted"
        assert w.record()[1] == b"\n"*65536

    with tempfile.TemporaryDirectory() as folder, connect(search_fixture(folder)) as w:
        assert w.paste(w.tree, "a\tb\r\nc\u2028d\u2029") == "inserted"
        assert w.record()[1] == b"a\tbcd"
        w.send(11, 2, value="a")
        assert w.paste(w.tree, "\r\n\u2028\u2029") == "empty"
        assert w.selection() == "a\tbcd"
        assert w.paste(w.tree, "é"*256+"\r\n") == "inserted"
        assert w.paste(w.tree, "z") == "limit"
        assert w.record()[1] == ("é"*256).encode()


with tempfile.TemporaryDirectory() as tmp:
    check(Path(tmp) / "editor.kn")
alt_chords_type_nothing_off_macos()
clipboard()
