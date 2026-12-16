"""Exercise two native renderers and a real checked rewind over disposable tables."""
from contextlib import closing
import json
from pathlib import Path
from struct import pack
import subprocess
import sys
from tempfile import TemporaryDirectory
from unittest.mock import patch

from catalog_test import click, paint
from host import Display, HERE, Workspace, connect
from panes_test import check_order, editors, fixture, image, store
from recovery import Recovery
from rewind import Rewind, command, review, staged
import rewind_material_test as material
from search import Search
from transfer_test import materialize, split_state
from forms.storage import decode, encode
from forms.table import Table, parse

sys.path.append(str(HERE.parent / "store"))
from workspace_fixture import empty_conversations

RUST = parse((HERE/"reference/rewind.kn").read_text()).rows
ORDER = (101, 102)
ARGS = (1, 50003, 0, 50004, 0, *ORDER)
THREADS = ((101, 1, None, "Parser", "Codex", "idle", None),
           (102, 1, None, "Second", "Codex", "idle", None))
MESSAGES = ((50001, 101, "user", "keep this", None), (50002, 101, "assistant", "earlier answer", None),
            (50003, 101, "user", "Fix the parser 漢字", None), (50004, 101, "assistant", "done", None),
            (50005, 102, "user", "Start a draft", None), (50006, 102, "assistant", "second answer", None))
TURNS = ((1, "prior", 101, 50001, 50002, 0, 0), (2, "latest", 101, 50003, 50004, 0, 0),
         (3, "single", 102, 50005, 50006, 0, 0))


def replace(scene, name, rows):
    path = scene.directory/f"{name}.ktb"
    path.write_bytes(encode(Table(decode(path.read_bytes()).columns, rows)))


def sample(root, name):
    scene = fixture(root, name)
    empty_conversations(scene.directory)
    for table, rows in (("threads", THREADS), ("panes", ((0, 101), (1, 102))), ("messages", MESSAGES),
                        ("reply_turns", TURNS), ("context_versions", ((101, 2),)),
                        ("message_versions", ((50002, 2),))):
        replace(scene, table, rows)
    return scene


def refused(call, *args):
    try:
        call(*args)
    except ValueError:
        return
    raise AssertionError(f"unexpected success for {call}")


def rows(scene, *args):
    return parse(store(scene, *args).decode()).rows


def snapshot(page):
    head = page.proof.split(b"\n}\n", 1)[0].split(b"\n", 1)[1]
    data, = parse(head.decode()).rows
    return data[:7] + data[8:]


def rust_case(root, case):
    thread, branch, revision, prompt, _, _, _, _, body, title, original, copied = case
    scene = sample(root, f"positive {thread}")
    before = [rows(scene, "messages", i) for i in ORDER]
    search = Search(scene)
    owner = Rewind(search)
    with connect(scene) as source:
        action, args = click(source, f"rewind-{thread}")
        assert action == "rewind" and source.action(71, args[0]) == (action, args)
        with closing(owner.open(source, args)) as page:
            assert snapshot(page) == case[:9]
            w = page.window
            assert page.target == (thread, branch, prompt, revision)
            assert any(n.text == body for n in w.tree)
            name, target = click(w, "rewind-confirm")
            assert name == "confirm-rewind" and target == page.target
            with closing(owner.confirm(page, source, target)) as result:
                assert result.window.active == args[0] and editors(result.window) == ["", ""]
                assert result.window.action(71)[0] in ("rewind", "unavailable")
                refused(owner.open, result.window)
                refused(owner.confirm, page, source, target)
    check_order(scene, *(branch if t == thread else t for t in ORDER))
    assert [rows(scene, "messages", i) for i in ORDER] == before
    old = before[ORDER.index(thread)]
    new = rows(scene, "messages", branch)
    assert (len(old), len(new)) == (original, copied)
    assert [m[1:3] for m in new] == [m[1:3] for m in old[:-2]]
    assert rows(scene, "threads")[0][:6] == (branch, 1, None, title, "Codex", "idle")
    assert rows(scene, "table", "conversation_branches", 1)[-1] == (branch, thread, thread, prompt, 0, "branch")
    return scene


def cancel_and_page(scene):
    text = ('  "a" \\ αβ漢字 e\u0301 🐿️ ' * 42) + '\nsecond\n\nfinal  '
    replace(scene, "messages", MESSAGES[:2] + ((50003, 101, "user", text, None),) + MESSAGES[3:])
    owner = Rewind(Search(scene))
    before = image(scene)
    with connect(scene) as source:
        source.send(14, value="private draft")
        state = source.handover()
        assert source.action(71) == ("rewind", ARGS)
        for width, height in ((320, 240), (1440, 900)):
            page = owner.open(source)
            try:
                w = page.window
                w.send(16, 0, width, height)
                assert snapshot(page)[-1] == text and not any(n.role == 5 for n in w.tree)
                assert w.action(18) == w.action(74) == ("ignore", ())
                refused(owner.confirm, page, source, page.target)
                assert any("provider" in n.text and "recall" in n.text for n in w.tree)
                assert any("external actions" in n.text for n in w.tree)
                paint(scene, w)
                captured = []
                for _ in range(100):
                    for n in w.tree:
                        if n.key.startswith("rewind-line-"):
                            assert n.key == f"rewind-line-{len(captured)}"
                            captured.append(n.text)
                        if n.role in (1, 2):
                            x, y, dx, dy = n.rect
                            assert 0 <= x <= x+dx <= width and 0 <= y <= y+dy <= height, n
                    if not any(n.key == "rewind-next" for n in w.tree):
                        break
                    assert click(w, "rewind-next") == ("page", (2,))
                    w.send(75, 2)
                assert "".join(captured) == text.replace("\n", "")
                if width == 320:
                    assert click(w, "rewind-prev") == ("page", (1,))
                    w.send(75, 1)
                assert click(w, "rewind-confirm")[0] == "confirm-rewind"
                w.send(16, 0, 720, 540)
                assert w.action(74)[0] == "ignore"
                assert (w.action(15) if width == 320 else click(w, "rewind-cancel")) == ("back", ())
                refused(owner.confirm, page, source, page.target)
            finally:
                owner.close(page)
        assert source.handover() == state and image(scene) == before


def go_back(search, w, rec):
    with closing(search.open(w)) as page:
        name, args = click(page.window, "thread-101")
        assert name == "open-thread"
        return search.apply(page, w, args, rec)


def recovery(root):
    scene = sample(root, "recovery")
    search = Search(scene)
    owner = Rewind(search)
    with closing(Recovery(scene, root/"private")) as rec, connect(scene) as source:
        source.send(29, 2)
        source.send(14, value="independent")
        source.send(11, 2, value="z")
        source.send(29, 1)
        source.send(14, value="keep 雪")
        source.send(0, 1)
        rec.save(source.editors())
        state = source.handover()
        before = image(scene)
        for failing in (True, False):
            with closing(owner.open(source)) as page:
                target = click(page.window, "rewind-confirm")[1]
                if failing:
                    with patch.object(rec, "restore", side_effect=ValueError("failed replacement")) as failed:
                        refused(owner.confirm, page, source, target, rec)
                        failed.assert_called_once()
                    assert source.handover() == state and image(scene) == before and not search.parked
                else:
                    changed = owner.confirm(page, source, target, rec)
        with closing(changed):
            w = changed.window
            assert editors(w) == ["", ""] and w.active == 1
            assert split_state(w.handover(), (103, 102))[102] == split_state(state, ORDER)[102]
            w.send(14, value="new draft")
            rec.save(w.editors())
            with closing(go_back(search, w, rec)) as back:
                assert back.window.handover()[40:] == state[40:] and back.window.selection() == "雪"
                back.window.send(11, 2, value="z")
                assert back.window.record()[1] == b""
                back.window.send(29, 2)
                back.window.send(11, 3, value="z")
                assert back.window.record()[1] == b"independent"
        store(scene, "save-layout", 103, 102)
        with closing(Display(scene, recovery=rec)) as reopened:
            assert reopened.window.record()[1] == b"new draft"
            with closing(go_back(Search(scene), reopened.window, rec)) as back:
                assert back.window.selection() == "雪" and back.window.record()[1].decode() == "keep 雪"
    assert b"new draft" not in store(scene, "messages", 103)
    assert "keep 雪".encode() not in (scene.directory/"log.ktl").read_bytes()


def reject_stage(scene, args, proof):
    with staged(scene, args, proof):
        raise AssertionError("unexpected replacement preview")


def stale(root):
    for name, table, rows_ in (
        ("turn", "reply_turns", (TURNS[0], (2, "changed", 101, 50003, 50004, 0, 0), TURNS[2])),
        ("body", "messages", MESSAGES[:2] + ((50003, 101, "user", "changed", None),) + MESSAGES[3:]),
        ("trailing", "messages", MESSAGES + ((50007, 101, "user", "new", None),)),
        ("version", "message_versions", ((50004, 1),)),
        ("missing", "reply_turns", (TURNS[0], TURNS[2])),
        ("live", "live_turns", ((101, "latest", 1, 0),)),
        ("running", "threads", (THREADS[0][:5]+("running", None), THREADS[1])),
        ("branch", "threads", THREADS + ((103, 1, None, "Other", "Codex", "idle", None),)),
        ("quoted", "message_citations", ((50003, "quote"),)),
        ("file", "attachments", ((1, 50003, "local", "note", "text/plain", 1, b"x"),)),
        ("layout", None, None),
        ("edit undo", None, None),
    ):
        scene = sample(root, name)
        owner = Rewind(Search(scene))
        with connect(scene) as source, closing(owner.open(source)) as page:
            source.send(14, value="unsent")
            state = source.handover()
            if name == "layout":
                store(scene, "save-layout", 102, 101)
            elif name == "edit undo":
                store(scene, "edit", 50001, 0, data=b"temporary")
                store(scene, "undo", 50001, 1)
                assert rows(scene, "messages", 101)[0][2] == "keep this"
            else:
                replace(scene, table, rows_)
            before = image(scene)
            target = click(page.window, "rewind-confirm")[1]
            refused(owner.confirm, page, source, target)
            if name not in ("turn", "body", "branch", "edit undo", "file"):
                refused(review, scene, ARGS)
            assert image(scene) == before and not owner.search.parked and source.handover() == state, name


def interruption(scene, committed):
    before = image(scene)
    proof = review(scene, ARGS)
    for bad in (b"", proof[:-1], proof.replace(b"latest", b"forged"), proof+b"x"):
        refused(reject_stage, scene, ARGS, bad)
    for payload in (b"", pack("<I", len(proof))+proof, pack("<I", len(proof))+proof+b"\x02"):
        attempt = subprocess.run(command(scene, "confirm", ARGS), input=payload, capture_output=True, timeout=10)
        assert attempt.returncode and bool(attempt.stdout) == bool(payload)
    with patch("rewind.Display", side_effect=ValueError("failed renderer")) as failed:
        owner = Rewind(Search(scene))
        with connect(scene) as source, closing(owner.open(source)) as page:
            target = click(page.window, "rewind-confirm")[1]
            refused(owner.confirm, page, source, target)
            failed.assert_called_once()
    assert image(scene) == before
    # A process stopped during the append can leave a partial frame. No
    # part of either the branch or the pane update should be visible.
    saved = (committed.directory/"log.ktl").read_bytes()
    path = scene.directory/"log.ktl"
    for length in (6, 15, len(saved)-1):
        path.write_bytes(saved[:length])
        check_order(scene, *ORDER)
        assert not rows(scene, "messages", 103)
        assert review(scene, ARGS) == proof and path.read_bytes() == saved[:length]
    with connect(scene) as w, closing(owner.open(w)) as page:
        with closing(owner.confirm(page, w, click(page.window, "rewind-confirm")[1])):
            check_order(scene, 103, 102)
    assert path.read_bytes() == saved


def blocked(scene):
    before = image(scene)
    refused(review, Workspace(scene.directory), ARGS)
    for args in ((), (0, *ARGS[1:]), (*ARGS[:-1], 101), (*ARGS[:-1], True), (2, *ARGS[1:])):
        refused(review, scene, args)
    owner = Rewind(Search(scene))
    with connect(scene) as source:
        with patch("rewind.review", return_value=b"table rewind {\n"):
            refused(owner.open, source)
        assert owner.current is None
        page = owner.open(source)
        target = click(page.window, "rewind-confirm")[1]
        source.send(44, 1, 5)
        assert source.action(71) == ("unavailable", ())
        refused(owner.confirm, page, source, target)
        owner.close(page)
        refused(owner.confirm, page, source, target)
    assert image(scene) == before


def limits(scene):
    body = "雪"*43690 + "ab"
    for value in (body, body+"c"):
        replace(scene, "messages", MESSAGES[:2] + ((50003, 101, "user", value, None),) + MESSAGES[3:])
        before = image(scene)
        if value == body:
            assert body.encode() in review(scene, ARGS)
        else:
            refused(review, scene, ARGS)
        assert image(scene) == before


def four(scene):
    other = 4294967320
    extra = tuple((i, 1, None, "Other", "Codex", "idle", None) for i in (103, other))
    replace(scene, "threads", THREADS + extra)
    order = (103, 102, 101, other)
    replace(scene, "panes", tuple(enumerate(order)))
    owner = Rewind(Search(scene))
    with connect(scene) as source:
        for i in range(1, 5):
            source.send(29, i)
            source.send(14, value=f"draft {i}")
        state = source.handover()
        name, args = source.action(71, 3)
        assert name == "rewind" and args[5:] == order
        with closing(owner.open(source, args)) as page:
            assert page.target[1] == other + 1
            with closing(owner.confirm(page, source, click(page.window, "rewind-confirm")[1])) as result:
                new = (103, 102, other+1, other)
                check_order(scene, *new)
                before = split_state(state, order)
                after = split_state(result.window.handover(), new)
                assert result.window.active == 3
                assert materialize(owner.search.parked)[101] == before[101]
                assert all(after[t] == before[t] for t in (103, 102, other))


if __name__ == "__main__":
    from unittest import TestCase, main

    class Cases(TestCase):
        def setUp(self):
            folder = TemporaryDirectory()
            self.addCleanup(folder.cleanup)
            self.root = Path(folder.name)

        def test_checked(self):
            completed = rust_case(self.root, RUST[0])
            interruption(sample(self.root, "interrupted"), completed)

        def test_rust_material(self):
            scene = sample(self.root, "files and quotes")
            material.install(scene.directory)
            owner = Rewind(Search(scene))
            with connect(scene) as source:
                source.send(14, value="private note")
                with closing(owner.open(source, ARGS)) as page:
                    assert b"archive:" not in page.proof and b"unavailable.txt" not in page.proof
                    assert b"second answer" not in page.proof
                    for width, height in ((1440, 900), (320, 240)):
                        w = page.window
                        w.send(16, 0, width, height)
                        labels = [node.text for node in w.tree]
                        assert "Branch 103 · 3 files · 1 quote" in labels
                        assert "Original only · 2 files · 1 quote" in labels
                        for node in w.tree:
                            if node.role in (1, 2):
                                x, y, dx, dy = node.rect
                                assert 0 <= x <= x+dx <= width and 0 <= y <= y+dy <= height, node
                        paint(scene, w)
                    target = click(w, "rewind-confirm")[1]
                    with closing(owner.confirm(page, source, target)) as result:
                        assert editors(result.window) == ["", ""]
                    assert source.record()[1] == b"private note"
            check_order(scene, 103, 102)
            material.verify(lambda name: store(scene, "table", name, 1))
            assert b"private note" not in (scene.directory/"log.ktl").read_bytes()

        def test_material_changes(self):
            scene = sample(self.root, "changed data")
            material.install(scene.directory)
            proof = review(scene, ARGS)
            for name, index, column, value in (
                    ("attachments", 0, 6, b"\0\x01\xfe\x00"),
                    ("attachments", 1, 5, 722),
                    ("attachments", 2, 6, None),
                    ("attachments", 3, 3, "else.bin"),
                    ("attachments", 4, 6, b"hi"),
                    ("message_citations", 0, 1, material.citations(101)[0][1].replace("50006", "50002")),
                    ("message_citations", 1, 1, material.citations(101)[1][1].replace('"version":0', '"version":1'))):
                table = list(decode((scene.directory / f"{name}.ktb").read_bytes()).rows)
                row = table[index]
                table[index] = (*row[:column], value, *row[column+1:])
                replace(scene, name, tuple(table))
                before = image(scene)
                assert review(scene, ARGS) != proof
                refused(reject_stage, scene, ARGS, proof)
                assert image(scene) == before
                material.install(scene.directory)
            assert review(scene, ARGS) == proof

        def test_file_blocks(self):
            scene = sample(self.root, "blob boundary")
            data = bytes(range(256))*512 + b"tail"
            row = (1, 50001, "archive", "big.bin", "application/octet-stream", len(data))
            replace(scene, "attachments", ((*row, data),))
            proof = review(scene, ARGS)
            assert len(proof) < 1024
            for offset in (0, 131071, 131072, len(data)-1):
                other = data[:offset] + bytes([data[offset]^1]) + data[offset+1:]
                replace(scene, "attachments", ((*row, other),))
                before = image(scene)
                refused(reject_stage, scene, ARGS, proof)
                assert before == image(scene)
            replace(scene, "attachments", ((*row, data),))
            with staged(scene, ARGS, proof):
                pass
            assert store(scene, "table", "attachments", 1).count(b"0x"+data.hex().encode()) == 2

        def test_streamed_file(self):
            # The preview carries block digests. The stored copy must
            # still contain the original bytes through the final block.
            scene = sample(self.root, "streamed attachment")
            data = bytes(range(256))*4096 + b"tail"
            row = (1, 50001, "archive", "stream.bin", "application/octet-stream", len(data))
            replace(scene, "attachments", ((*row, data),))
            proof = review(scene, ARGS)
            assert len(proof) < 1024
            for offset in (0, 65535, 65536, 131071, 131072, len(data)-1):
                other = data[:offset] + bytes([data[offset]^1]) + data[offset+1:]
                replace(scene, "attachments", ((*row, other),))
                before = image(scene)
                refused(reject_stage, scene, ARGS, proof)
                assert before == image(scene)
            replace(scene, "attachments", ((*row, data),))
            with staged(scene, ARGS, proof):
                pass
            store(scene, "compact")
            saved = decode((scene.directory / "attachments.ktb").read_bytes()).rows
            assert len(saved) == 2 and saved[0][1] != saved[1][1]
            assert [r[2:] for r in saved] == [(*row[2:], data)] * 2

        def test_stream_quotes(self):
            scene = sample(self.root, "stream")
            quote = dict(thread=102, turn="ab"*16, prefix_hash="A0"*32, span=dict(start=1, end=9),
                         text="雪\nline", comment=" \n remember \u3000")
            def install(quotes):
                replace(scene, "message_citations", ((50001, json.dumps(quotes)),))

            install([quote])
            # Keep the row when an edit has hidden its quoted Markdown.
            hidden = review(scene, ARGS)
            assert hidden.endswith(b" 0 0 0 0\n}\n")
            prefix = "> 雪\n> line\nremember\n\n"
            replace(scene, "messages", ((50001, 101, "user", prefix+"keep this", None),)+MESSAGES[1:])
            proof = review(scene, ARGS)
            assert proof.endswith(b" 0 1 0 0\n}\n") and b"remember" not in proof
            for bad in (dict(turn="x"*32), dict(prefix_hash="0"*63), dict(span=dict(start=5, end=5)),
                        dict(span=dict(start=-1, end=1)), dict(span=dict(start=0, end=33554433)),
                        dict(text="\u3000"), dict(text="a\0b"), dict(comment="a\0b"), dict(text="🐈"*4001)):
                install([quote | bad])
                refused(review, scene, ARGS)
            install([quote]*17)
            refused(review, scene, ARGS)
            install([quote]*16)
            review(scene, ARGS)
            install([quote | dict(text="🐈"*4000)])
            review(scene, ARGS)
            install([quote])
            with staged(scene, ARGS, proof):
                pass
            assert rows(scene, "table", "message_citations", 1) == (
                (50001, json.dumps([quote])), (50007, json.dumps([quote])))

        def test_first(self):
            rust_case(self.root, RUST[1])

        def test_layout(self):
            cancel_and_page(sample(self.root, "page"))

        def test_blocked(self):
            blocked(sample(self.root, "blocked"))

        def test_stale(self):
            stale(self.root)

        def test_recovery(self):
            recovery(self.root)

        def test_limits(self):
            limits(sample(self.root, "limits"))

        def test_four(self):
            four(sample(self.root, "four"))

    main()
