"""Drive the native Reply pick, source check, edit and private handover offscreen."""
from hashlib import sha256
import json
from pathlib import Path
import subprocess
from struct import pack
from tempfile import TemporaryDirectory

from harness_test import draw, sample, text
from host import HERE, Workspace, connect, scene_file
from navigation_test import visual
from panes_test import click, editors, fixture, image, point, store
from reply import CHANGED, LIMIT, Reply
from forms.storage import encode
from forms.table import Table


def write(scene, table, columns, rows):
    (scene.directory / (table+".ktb")).write_bytes(encode(Table(tuple(columns.split()), tuple(rows))))


def setup(root, name, body, version=1, message=7):
    scene = fixture(root, name)
    write(scene, "messages", "id thread role body source",
          [(message, 2, "assistant", body, None), (message+1, 11, "assistant", "second", None)])
    # An untouched message has no version row. Its first edit creates version 1.
    revisions = [] if version == 0 else [(message, version)]
    write(scene, "message_versions", "message version", revisions)
    return scene


def pick(scene, w, key="reply-7"):
    pending = Reply.pick(scene, w, *point(w, key))
    assert pending is not None, (key, point(w, key))
    return pending


def refuse(reason, operation, *args):
    try:
        operation(*args)
    except ValueError as err:
        assert str(err) == reason, err
        return
    raise AssertionError("accepted stale or oversized reply")


def snapshot(w):
    data = w.record()[1]
    assert next(n.text.encode() for n in w.tree if n.key == f"pane-{w.active}/prompt") == data
    return f"{w.anchor} {w.focus} {len(data)} {sha256(data).hexdigest()}"


def frozen():
    lines = (HERE / "reference/reply/actions.kn").read_text().split("\n")
    assert lines[:2] == ["table replies {", "  body repeat draft copies anchor focus version note changed snapshots"]
    decoder = json.JSONDecoder()
    for line in lines[2:-2]:
        row = []
        while line.strip():
            item, end = decoder.raw_decode(line.lstrip())
            line = line.lstrip()[end:]
            row.append(item)
        yield row


def replay(root):
    count = 0
    for body, times, draft, copies, a, b, version, note, changed, expected in frozen():
        scene = setup(root, f"case-{count}", body*times, version)
        before = image(scene)
        with connect(scene) as w:
            if draft:
                w.send(31, 1, a, b, draft*copies)
            assert (w.anchor, w.focus) == (a, b)
            prior = w.handover()
            pending = pick(scene, w)
            assert pending.target == (1, 2, 7, version)
            assert w.handover() == prior
            if version == 0:
                # A stored zero is invalid even though an absent row resolves to zero.
                write(scene, "message_versions", "message version", [(7, 0)])
                damaged = image(scene)
                refuse("store: invalid stored value", pending.check)
                assert not pending.checked and image(scene) == damaged
                # Rust sees a newer message in its current history.
                write(scene, "message_versions", "message version", [(7, 1)])
                before = image(scene)
                assert note == CHANGED and not changed
                refuse(note, pending.check)
            else:
                pending.check()
                if changed:
                    assert not note
                    pending.apply(w)
                else:
                    assert note == LIMIT
                    refuse(note, pending.apply, w)
            if not changed:
                assert w.handover() == prior
            results = [snapshot(w)]
            for mods in (2, 3):
                w.send(11, mods, value="z")
                results.append(snapshot(w))
            assert " ".join(results) == expected, (count, results, expected)
        assert image(scene) == before
        count += 1
    assert count == 11
    return count


def prefixes(root):
    # Legacy Rust evidence only. A single untrimmed excerpt with no comment
    # agrees with Reply when its edges already have no whitespace.
    count = 0
    for line in (HERE.parent / "core/reference/quote_prefix.jsonl").read_text().split("\n"):
        if not line:
            continue
        row = json.loads(line)
        number, body, comment = row["in"][:3]
        expected = row["out"]
        if (number != "1" or comment or not isinstance(expected, str) or
                not expected.startswith("=ok\n") or body != body.strip() or len(body) > 600):
            continue
        scene = setup(root, f"prefix-{count}", body)
        with connect(scene) as w:
            pending = pick(scene, w)
            pending.check()
            pending.apply(w)
            assert w.record()[1] == expected[4:].encode(), row["case"]
        count += 1
    assert count == 17


def first_context(root):
    scene = sample(root, "first", 1, 2)
    before = image(scene)
    with connect(scene) as w:
        painter = draw(scene, w)
        assert painter.pointer_event(w, *point(w, "reply-3"))[0] == 13
        caption = text(w, "first-request-3")
        switch = click(w, "harness-switch-3")
        assert switch[0] == "set-harness" and "42 tokens" in caption
        assert click(w, "reply-3") == ("pass", ())
        pending = pick(scene, w, "reply-3")
        assert pending.target == (2, 2, 3, 0)
        pending.check()
        pending.apply(w)
        assert w.active == 2 and editors(w)[1].startswith("> ")
        assert caption not in editors(w)[1] and text(w, "first-request-3") == caption
        assert click(w, "harness-switch-3") == switch
        draw(scene, w)
    assert image(scene) == before


def panes(root):
    scene = setup(root, "panes", "First\nAnswer")
    before = image(scene)
    with connect(scene) as w:
        w.send(14, value="My question")
        w.send(0, 1)
        w.send(29, 2)
        w.send(14, value="one\nx\none")
        w.send(2, 1)
        other = visual(w)
        assert other[3] > 0
        pending = pick(scene, w)
        pending.check()
        pending.apply(w)
        quote = "> First\n> Answer\n\n"
        assert w.active == 1 and editors(w) == [quote+"My question", "one\nx\none"]
        assert visual(w)[2:4] == (0, -1)
        assert w.action(12) == ("draft", ()) and click(w, "pane-1/close") == ("draft", ())
        assert (quote+"My question").encode() in w.editors()
        assert w.record(19)[1] == b"First\nAnswer"
        w.send(29, 2)
        assert visual(w) == other
        pending = pick(scene, w, "reply-8")
        pending.check()
        pending.apply(w)
        assert editors(w)[1] == "> second\n\none\nx\none"
        state = w.handover()
        assert image(scene) == before
        store(scene, "save-layout", 11, 2)
        before = image(scene)
    with connect(scene, state=state) as w:
        assert w.active == 1 and editors(w)[1] == quote+"My question"
        w.send(11, 2, value="z")
        assert editors(w)[0] == "one\nx\none" and w.anchor == w.focus == 0
        w.send(29, 2)
        w.send(11, 2, value="z")
        assert editors(w)[1] == "My question" and w.anchor == w.focus == 0
        w.send(11, 3, value="z")
        assert w.anchor == w.focus == len(quote) and editors(w)[1] == quote+"My question"
        pending = pick(scene, w)
        pending.check()
        pending.apply(w)
        assert editors(w)[1] == quote*2+"My question"
        w.send(12, value="!")
        w.send(11, 2, value="z")
        assert editors(w)[1] == quote*2+"My question"
        w.send(11, 2, value="z")
        assert editors(w)[1] == quote+"My question"
    assert image(scene) == before


def source_check(root):
    # Split a UTF-8 scalar across the reader boundary. The last byte is
    # outside the quote even when the first 600 scalars are identical.
    body = "a" * 16383 + "界" + "b" * 65536 + "x"
    scene = setup(root, "source-check", body)
    raw = body.encode()
    before = image(scene)
    for data in (raw, raw[:-1], raw + b"x", raw[:-1] + b"y", b""):
        with scene_file(scene) as (path, handles):
            command = [HERE/"build/desktop", path, "--reply-check", "1", "2", "7", "1"]
            result = subprocess.run(command, input=data, capture_output=True, pass_fds=handles, timeout=15)
        if data == raw:
            assert result.returncode == 0 and result.stdout == b"match" and not result.stderr
        else:
            assert result.returncode == 2 and not result.stdout and b"response changed" in result.stderr
    assert image(scene) == before


def stale(root):
    scene = setup(root, "stale", "original")
    with connect(scene) as w:
        w.send(14, value="untouched")
        w.send(0, 1)
        initial = w.handover()
        pending = pick(scene, w)
        refuse(CHANGED, pending.apply, w)
        pending.check()
        pending.cancel(w)
        w.send(40, pending.ticket)
        assert w.action(19) == ("warning", (5,)) and initial == w.handover()
        pending = pick(scene, w)
        pending.check()
        w.send(25, 1, 7, 0, "stream replacement")
        refuse(CHANGED, pending.apply, w)
        w.send(40, pending.ticket)
        assert w.action(19) == ("warning", (5,)) and initial == w.handover()
        refuse(CHANGED, pick(scene, w).check)
        w.send(25, 1, 7, 0, "original")
        pending = pick(scene, w)
        pending.check()
        with connect(scene, state=initial) as fresh:
            refuse(CHANGED, pending.apply, fresh)
            fresh.send(40, pending.ticket)
            assert fresh.action(19) == ("warning", (5,)) and fresh.handover() == initial
        for rows in [[], [(7, 2, "user", "original", None)], [(7, 11, "assistant", "original", None)],
                     [(7, 2, "assistant", "changed", None)], [(7, 2, "assistant", "  ", None)]]:
            write(scene, "messages", "id thread role body source", rows)
            refuse(CHANGED, pick(scene, w).check)
        assert initial == w.handover()


def revision(root):
    scene = fixture(root, "revision")
    with connect(scene) as w:
        w.send(16, 0, 1600, 1500)
        w.send(14, value="unsent 雪")
        w.send(0, 1)
        pending = pick(scene, w, "reply-1126")
        initial = w.handover()
        store(scene, "edit", 1126, 0, data=b"changed by a second editor")
        before = image(scene)
        refuse(CHANGED, pending.check)
        assert w.handover() == initial
        with connect(scene, state=initial) as fresh:
            current = pick(scene, fresh, "reply-1126")
            assert current.target == (1, 2, 1126, 1)
            current.check()
            current.apply(fresh)
            assert fresh.record()[1].decode() == "> changed by a second editor\n\nunsent 雪"
            fresh.send(11, 2, value="z")
            assert fresh.record()[1].decode() == "unsent 雪"
        assert image(scene) == before


def capacity(root):
    scene = setup(root, "capacity", "x")
    with connect(scene) as w:
        w.send(31, 1, 0, 0, "a"*131067)
        w.send(31, 2, 0, 0, "b"*131073)
        prior = w.handover()
        pending = pick(scene, w)
        pending.check()
        refuse(LIMIT, pending.apply, w)
        assert w.handover() == prior


def edges(root):
    scene = setup(root, "edges", "unused")
    rows = [(1, 2, "user", "prompt", None), (2, 2, "error", "error", None),
            (3, 2, "assistant", "\u2003\t\r\n\u3000", None)]
    write(scene, "messages", "id thread role body source", rows)
    with connect(scene) as w:
        assert not any(n.key.startswith("reply-") for n in w.tree)
        assert Reply.pick(scene, w, *point(w, "copy-1")) is None
        assert click(w, "copy-1") == ("copy-message", (19,))
    scene = setup(root, "wide", "界" * 601, 2**36, 2**40)
    with connect(Workspace(scene.directory)) as w:
        assert w.action(40, *point(w, f"reply-{2**40}")) == ("pass", ())
    with connect(scene) as w:
        pending = pick(scene, w, f"reply-{2**40}")
        pending.check()
        pending.apply(w)
        assert w.record()[1] == ("> " + "界"*600 + "…\n\n").encode()
        saved = w.handover()
        w.send(40, pending.ticket)
        assert w.action(19) == ("warning", (5,)) and saved == w.handover()
    result = subprocess.run([HERE / "build/desktop", HERE / "reference/compact-black.kn", "--live"],
                            input=pack("<5I", 40, 1, 0, 0, 1)+b"x", capture_output=True, timeout=5)
    assert result.returncode == 2 and result.stderr


if __name__ == "__main__":
    with TemporaryDirectory() as directory:
        root = Path(directory)
        count = replay(root)
        prefixes(root)
        first_context(root)
        panes(root)
        source_check(root)
        stale(root)
        revision(root)
        capacity(root)
        edges(root)
    print(f"desktop reply: {count} Rust traces, 17 prefixes, first context, undo, handover, cancellation and stale picks passed")
