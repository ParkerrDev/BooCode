"""Exercise the compiled reader, Search page and staged pane replacement offscreen."""
from contextlib import closing, contextmanager
import fcntl
import os
from pathlib import Path
from struct import pack_into
import subprocess
from tempfile import TemporaryDirectory
from unittest.mock import patch

from catalog_test import paint
from host import Display, HERE, connect, scene_file, staged_change
from panes_test import check_order, click, editors, fixture, image, point, store
from recovery import Recovery
from search import Search, request
from transfer_test import materialize, split_state
from search_reference import REFERENCE, cases
from window import replace_workspace
from forms.storage import decode, encode
from forms.table import Table, parse


def refuse(operation, *args):
    try:
        operation(*args)
    except ValueError:
        return
    raise AssertionError(f"accepted invalid {operation}")


def results(data):
    _, body = data.split(b"\n}\ntable results {\n")
    return parse(body.decode().rsplit("}", 1)[0]).rows


def reference(scene):
    before = image(scene)
    threads = parse((REFERENCE/"threads.out").read_text()).rows
    labels = {i: (project, title.replace("\t", " "), provider, status)
              for i, project, _, title, provider, status, *_ in threads}
    initial = results(request(scene, (2, 11)))
    assert [r[0] for r in initial] == [r[0] for r in threads[:30]]
    for name, query, answer in cases():
        if answer is None:
            refuse(request, scene, (2, 11), query)
            continue
        data = request(scene, (2, 11), query)
        rows = results(data)
        assert [r[0] for r in rows] == [r[0] for r in parse(answer.decode()).rows], name
        assert store(scene, "find", query.decode()) == answer
        for i, project, title, text, provider, status, pane in rows:
            assert (project, text, provider, status) == labels[i], (name, i, text)
            assert title == ("alpha" if project == 1 else "Beta Ünïcode NeEdLe")
            assert pane == {2: 1, 11: 2}.get(i, 0)
    for bad in (b"x\0", b"\xff", b"x"*513):
        task = subprocess.run([HERE/"build/search", scene.directory, "search", "500", "2", "11"],
                              input=bad, capture_output=True, timeout=10)
        assert task.returncode and not task.stdout and b"512" in task.stderr
        refuse(request, scene, (2, 11), bad)
    for panes in ((), (2, 2), (11, 2), (0, 11), (2, 2**63), (2, 11, 1, 3, 4)):
        refuse(request, scene, panes)
    assert image(scene) == before


def visible(w):
    return [int(n.key[7:]) for n in w.tree if n.role == 1 and n.key.startswith("thread-")]


def selected(w):
    return [int(n.key[7:]) for n in w.tree if n.kind == 2 and n.key.startswith("thread-")]


def move(w, action):
    name, args = action
    assert name == "move"
    w.send(60, *args)


def layout(scene, search, source, width, height):
    with closing(search.open(source)) as page:
        w = page.window
        w.send(16, 0, width, height)
        assert selected(w) == [60]
        assert w.action(15) == click(w, "search-back") == ("back", ())
        assert w.action(18) == click(w, "search") == ("lookup", ())
        assert click(w, "pane-1/prompt") == ("pass", ())
        assert any(n.text == "Beta Ünïcode NeEdLe · Codex" for n in w.tree)
        paint(scene, w)
        move(w, w.action(62))
        assert selected(w) == [59] and w.action(18) == ("open-thread", (2, 59))
        move(w, w.action(61))
        captured = []
        for _ in range(30):
            ids = visible(w)
            assert 1 <= len(ids) <= 14 and selected(w) == ids[:1]
            for thread in ids:
                node = next(n for n in w.tree if n.key == f"thread-{thread}")
                x, y, dx, dy = node.rect
                assert 0 <= x < x+dx <= width and 0 <= y < y+dy <= height and dy == 54
                assert click(w, node.key) == ("open-thread", (61-thread, thread))
            captured.extend(ids)
            if not any(n.key == "search-next" for n in w.tree):
                break
            assert selected(w) == ids[:1]
            assert w.action(18) == ("open-thread", (61-ids[0], ids[0]))
            move(w, click(w, "search-next"))
        assert captured == list(range(60, 30, -1)), captured
        move(w, w.action(64))
        assert selected(w) == [31]
        move(w, click(w, "search-prev"))
        assert selected(w)[0] > 31
        w.send(16, 0, 480, 360)
        assert selected(w)[0] in visible(w)
        paint(scene, w)


def submit(search, source, query):
    with closing(search.open(source)) as old:
        w = old.window
        at = point(w, "thread-60")
        for ch in query:
            w.send(12, value=ch)
        if query:
            assert not visible(w) and w.action(0, *at)[0] != "open-thread"
        assert w.action(18) == ("lookup", ())
        return search.submit(old)


def queries(scene, search, source):
    with closing(submit(search, source, "\u2003cOdEX\u3000")) as page:
        w = page.window
        assert w.record()[1].decode() == "\u2003cOdEX\u3000"
        ids = [int(s) for s in (REFERENCE/"find-provider.out").read_text().split()[1:]]
        assert visible(w) == ids[:len(visible(w))]
        picked = click(w, "thread-56")[1]
        assert picked == (2, 56) and selected(w) == [60]
        refuse(search.apply, page, source, (2, 60))
        assert w.action(18) == ("open-thread", (1, 60))
        refuse(search.apply, page, source, picked)
        old = click(w, "thread-60")[1]
        w.send(16, 0, 480, 360)
        refuse(search.apply, page, source, old)
        old = click(w, "thread-60")[1]
        w.send(14, value="missing")
        assert w.action(18) == ("lookup", ()) and not visible(w)
        refuse(search.apply, page, source, old)
        with closing(search.submit(page)) as new:
            assert not visible(new.window)
            assert any(n.text.startswith("No matches") for n in new.window.tree)
            assert new.window.action(18) == ("ignore", ())
            refuse(search.apply, page, source, old)
    with closing(search.open(source)) as page:
        w = page.window
        w.send(14, value="invalid\0query")
        w.send(15, 1)
        assert not w.record()[1] and visible(w)
        w.send(14, value="é"*256)
        assert w.action(16, 1) == ("limit", ())
        w.send(12, value="z")
        assert w.action(19) == ("warning", (3,)) and len(w.record()[1]) == 512
        w.send(11, 2, value="z")
        assert visible(w)[0] == 60
        w.send(11, 3, value="z")
        assert not visible(w)


def navigation(scene):
    search = Search(scene)
    before = image(scene)
    with connect("chat-black") as sample:
        refuse(search.open, sample)
    with connect(scene) as source:
        source.send(14, value="private 雪")
        source.send(0, 1)
        snapshot = source.handover()
        assert click(source, "find") == source.action(60) == ("find", (1, 2, 11))
        for width, height in ((320, 240), (480, 360), (1500, 960)):
            layout(scene, search, source, width, height)
        queries(scene, search, source)
        assert source.handover() == snapshot
    assert image(scene) == before


def choose(search, source, thread, recovery=None, in_flight=None):
    with closing(submit(search, source, "")) as page:
        w = page.window
        for _ in range(60):
            if thread in visible(w):
                name, args = click(w, f"thread-{thread}")
                assert name == "open-thread"
                return search.prepare(page, source, args, recovery, in_flight)()
            move(w, w.action(64))
    raise AssertionError(thread)


def switching(scene):
    search = Search(scene)
    with connect(scene) as source:
        source.send(14, value="a🙂")
        source.send(0, 1)
        first = split_state(source.handover(), (2, 11))[2]
        before = image(scene)
        assert choose(search, source, 11, in_flight=lambda t: t == 2) is None
        assert source.active == 2 and image(scene) == before
        source.send(14, value="other")
        source.send(11, 2, value="z")
        assert choose(search, source, 2) is None
        assert source.selection() == "🙂"
        with closing(choose(search, source, 60)) as changed:
            w = changed.window
            check_order(scene, 60, 11)
            assert w.active == 1 and editors(w) == ["", ""]
            w.send(14, value="brand new")
            with closing(choose(search, w, 2)) as restored:
                w = restored.window
                check_order(scene, 2, 11)
                assert split_state(w.handover(), (2, 11))[2] == first
                assert w.selection() == "🙂"
                w.send(11, 2, value="z")
                assert w.record()[1] == b""
                w.send(11, 3, value="z")
                assert w.record()[1].decode() == "a🙂"
                w.send(29, 2)
                w.send(11, 3, value="z")
                assert w.record()[1] == b"other"
                w.send(29, 1)
                with closing(choose(search, w, 60)) as parked:
                    assert editors(parked.window) == ["brand new", "other"]


def sidebar_redo(scene):
    search = Search(scene)
    with connect(scene) as source:
        source.send(14, value="type here")
        source.send(11, 2, value="z")
        assert source.record()[1] == b""
        action, change = click(source, "thread-59")
        assert action == "change" and change == (6, 1, 59, 0, 1, 2, 11)
        state = source.handover()
        before = image(scene)
        original = type(source).handover

        def wrong_focus(window):
            wire = bytearray(original(window))
            pack_into("<q", wire, 32, 11)
            return bytes(wire)

        with patch.object(type(source), "handover", wrong_focus):
            refuse(replace_workspace, scene, search, state, change, None, None, None)
        assert image(scene) == before and source.handover() == state and not search.parked
        with closing(replace_workspace(scene, search, state, change, None, None, None)) as active:
            assert search.parked and not search.parked.dirty
            back = (6, 1, 2, 0, 1, 59, 11)
            with closing(replace_workspace(scene, search, active.window.handover(), back, None, None, None)) as old:
                assert old.window.handover() == state and not search.parked
                old.window.send(11, 3, value="z")
                assert old.window.record()[1] == b"type here"
        check_order(scene, 2, 11)


def desktop_switch(scene):
    search = Search(scene)
    with connect(scene) as source:
        source.send(14, value="type here")
        source.send(0, 1)
        state = source.handover()
        before = image(scene)
        with closing(search.load(source, source.action(60)[1], None)) as page:
            args = click(page.window, "thread-60")[1]
            assert page.window.action(60, args[0], 2) == ("ignore", ())
            assert page.window.action(60, args[0], 1) == ("sending", args)
            refuse(search.prepare, page, source, args, None, lambda thread: thread == 2)
            assert image(scene) == before and source.handover() == state
            abandoned = search.prepare(page, source, args)
            search.close(page)
            refuse(abandoned)
            assert image(scene) == before
        with closing(search.open(source)) as page:
            args = click(page.window, "thread-60")[1]
            switch = search.prepare(page, source, args, None, lambda thread: thread == 11)
            # GTK can paint the query after preparation. Worker calls must
            # never race a geometry read from the same visible pipe.
            with patch.object(page.window, "request", side_effect=AssertionError("renderer race")):
                changed = switch()
        with closing(changed) as active:
            back = (6, 1, 2, 0, 1, 60, 11)
            # A hidden renderer returns a different selection byte. The
            # staged pane order and displaced editor must both roll back.
            live = active.window.handover()
            saved = materialize(search.parked)
            original = type(active.window).handover
            observed = []

            def wrong_selection(window):
                assert window is not active.window
                wire = bytearray(original(window))
                wire[56] ^= 1
                observed.append(True)
                return bytes(wire)

            with patch.object(type(active.window), "handover", wrong_selection):
                refuse(search.switch, live, back, None)
            assert observed and materialize(search.parked) == saved and active.window.handover() == live
            check_order(scene, 60, 11)
            with closing(search.switch(active.window.handover(), back, None)) as previous:
                assert previous.window.handover() == state and previous.window.selection() == "e"
                assert not search.parked
                previous.window.send(11, 2, value="z")
                assert previous.window.record()[1] == b""
        check_order(scene, 2, 11)


def recovery_switch(root):
    scene = fixture(root, "recovery")
    search = Search(scene)
    with closing(Recovery(scene, root/"private")) as rec, closing(Display(scene, recovery=rec)) as source:
        w = source.window
        w.send(14, value="keep 雪")
        w.send(0, 1)
        before = w.handover()
        rec.save(w.editors())
        saved = image(scene)
        with patch.object(rec, "restore", side_effect=ValueError("cannot restore preview")) as failed:
            refuse(choose, search, w, 60, rec)
            failed.assert_called_once()
        assert not search.parked and w.handover() == before and image(scene) == saved
        check_order(scene, 2, 11)
        with closing(choose(search, w, 60, rec)) as other:
            w = other.window
            w.send(14, value="other draft")
            rec.save(w.editors())
            with closing(choose(search, w, 2, rec)) as back:
                assert back.window.selection() == "雪"
                assert back.window.handover()[40:] == before[40:]
                back.window.send(11, 2, value="z")
                assert back.window.record()[1] == b""
        # A fresh owner has no undo memory. Recovery still restores
        # the last private checkpoint for the newly opened thread.
        fresh = Search(scene)
        with closing(Display(scene, recovery=rec)) as reopened:
            assert reopened.window.selection() == "雪"
            with closing(choose(fresh, reopened.window, 60, rec)) as restored:
                assert restored.window.record()[1] == b"other draft"


def races(scene):
    search = Search(scene)
    with connect(scene) as source, closing(search.open(source)) as page:
        source.send(14, value="keep this")
        state = source.handover()
        args = click(page.window, "thread-60")[1]
        refuse(search.apply, page, source, (1, 59))
        source.send(29, 2)
        refuse(search.apply, page, source, args)
        source.send(29, 1)
        messages = decode((scene.directory/"messages.ktb").read_bytes()).rows
        first = next(i for i, thread, role, *_ in messages if thread == 60 and role == "user")
        store(scene, "title", 60, first, data=b"Changed")
        refuse(search.apply, page, source, args)
        assert source.handover() == state
        check_order(scene, 2, 11)
    with connect(scene) as source, closing(search.open(source)) as page:
        args = click(page.window, "thread-60")[1]
        state = source.handover()

        @contextmanager
        def compete(scene, change):
            store(scene, "save-layout", 11, 2)
            with staged_change(scene, change) as preview:
                yield preview

        with patch("search.staged_change", compete):
            refuse(search.apply, page, source, args)
        check_order(scene, 11, 2)
        refuse(search.apply, page, source, args)
        assert source.handover() == state and not search.parked


def routes(scene):
    def run(args, data, expected=None, handles=()):
        result = subprocess.run([HERE/"build/search", scene.directory, *map(str, args)],
                                input=data, capture_output=True, timeout=10, pass_fds=handles)
        if expected is None:
            assert result.returncode and not result.stdout and result.stderr, args
        else:
            assert not result.returncode and not result.stderr, (args, result.stderr)
            assert result.stdout == (" ".join(map(str, expected))+"\n").encode(), args

    def pick(mode, active, rank, target, order, query, page, expected=None):
        with os.fdopen(os.memfd_create("search-test"), "w+b") as snapshot:
            snapshot.write(page)
            snapshot.seek(0)
            fd = snapshot.fileno()
            run(("pick", mode, active, rank, target, fd, *order), query, expected, (fd,))

    # An imported workspace with no identity must stay that way.
    before = image(scene)
    run(("link", 1, 60, 2, 11), b"p3code://thread/"+b"0"*32+b"/60")
    assert image(scene) == before
    prefix = b"p3code://thread/"+store(scene, "workspace-id").strip()+b"/"
    count = 0
    for size in range(1, 5):
        order = (59, 58, 57, 56)[:size]
        store(scene, "save-layout", *order)
        before = image(scene)
        snapshot = request(scene, order)
        for active in range(1, size+1):
            for target in (*order, 60):
                expected = ((29, order.index(target)+1) if target in order
                            else (6, active, target, 0, active, *order))
                run(("link", active, target, *order), prefix+str(target).encode(), expected)
                run(("choose", 30, active, 61-target, target, 0, *order), snapshot, expected)
                pick("recent", active, 61-target, target, order, b"", snapshot, expected)
                count += 3
        assert image(scene) == before
    for query in (b"", "  Ünïcode  ".encode(), b" "*512):
        page = request(scene, order, query)
        rank = len(results(page))
        target = results(page)[-1][0]
        args = ("choose", 500, 4, rank, target, len(query), *order)
        expected = (29, order.index(target)+1) if target in order else (6, 4, target, 0, 4, *order)
        run(args, query+page, expected)
        pick("lookup", 4, rank, target, order, query, page, expected)
        pick("recent", 4, rank, target, order, query, page)
        pick("unknown", 4, rank, target, order, query, page)
        for bad in (page[:-1], page+b"!", page.replace(b"table", b"Table", 1)):
            run(args, query+bad)
            pick("lookup", 4, rank, target, order, query, bad)
    for active, rank, target in ((0, 1, 60), (5, 1, 60), (1, 0, 60), (1, 1, 59), (1, 31, 30)):
        run(("choose", 30, active, rank, target, 0, *order), snapshot)
    for url in (prefix+b"060", prefix+b"59", prefix+b"60\n", prefix+b"60\0", prefix[:-2]+b"z/60"):
        run(("link", 1, 60, *order), url)
    run(("link", 1, 9999, *order), prefix+b"9999")
    run(("link", 1, 60, *reversed(order)), prefix+b"60")
    run(("choose", 30, 1, 1, 60, 0, *reversed(order)), snapshot)
    assert image(scene) == before
    print("search:", count, "focus and replacement routes, query bounds and stale snapshots")


def malformed(scene):
    data = request(scene, (2, 11))
    rows = data.splitlines(keepends=True)
    assert rows[6].startswith(b"60 ")
    for bad in (data.replace(b"60 2 ", b"0 2 ", 1), data.replace(b"30 ", b"12 ", 1),
                data.replace(b"59 1 ", b"60 1 ", 1), data[:-3]):
        refuse(lambda: Display(scene, page=(HERE/"catalog.kn").read_bytes()+bad))
    path = scene.directory/"threads.ktb"
    table = decode(path.read_bytes())
    extra = tuple((n, 1, None, "test", "Codex", "idle", None) for n in range(61, 4701))
    path.write_bytes(encode(Table(table.columns, table.rows+extra)))
    assert [row[0] for row in results(request(scene, (2, 11), b""))] == list(range(4700, 4200, -1))
    assert not results(request(scene, (2, 11), b"alpha search"))
    # The last visible hit can be beyond one comparison buffer.
    large = tuple((n, 1, None, "t"*256, "Codex", "idle", None) for n in range(61, 561))
    path.write_bytes(encode(Table(table.columns, table.rows+large)))
    page = request(scene, (2, 11), b"")
    assert len(page) > 131072
    cmd = [HERE/"build/search", scene.directory, "choose", "500", "2", "500", "61", "0", "2", "11"]
    assert subprocess.check_output(cmd, input=page, timeout=10) == b"6 2 61 0 2 2 11\n"
    bad = subprocess.run(cmd, input=page[:-2]+b"!\n", capture_output=True, timeout=10)
    assert bad.returncode and not bad.stdout
    with connect(scene) as source:
        search = Search(scene)
        with closing(search.load(source, source.action(60)[1], b"")) as current:
            fd = current.snapshot.fileno()
            seals = fcntl.F_SEAL_WRITE | fcntl.F_SEAL_SHRINK | fcntl.F_SEAL_GROW
            assert fcntl.fcntl(fd, fcntl.F_GET_SEALS) & seals == seals
            assert os.pread(fd, len(page)+1, current.start) == page
            cmd[2:8] = ["pick", "lookup", "2", "500", "61", str(fd)]
            current.snapshot.seek(current.start)
            assert subprocess.check_output(cmd, input=b"", pass_fds=(fd,), timeout=10) == b"6 2 61 0 2 2 11\n"
        assert current.snapshot.closed
        # Failure after retaining the file must release it even if the renderer never starts.
        retained = []

        def reject(display, scene, *, page):
            with scene_file(scene, page):
                retained.append(display.snapshot)
                raise ValueError("renderer refused")

        with patch.object(Display, "__init__", reject):
            refuse(search.load, source, source.action(60)[1], b"")
        assert len(retained) == 1 and retained[0].closed
    path.write_bytes(b"damaged")
    refuse(request, scene, (2, 11))


if __name__ == "__main__":
    with TemporaryDirectory() as directory:
        root = Path(directory)
        scene = fixture(root, "workspace")
        routes(fixture(root, "routes"))
        reference(scene)
        navigation(scene)
        switching(scene)
        sidebar_redo(fixture(root, "sidebar"))
        desktop_switch(fixture(root, "desktop"))
        recovery_switch(root)
        races(fixture(root, "competing"))
        malformed(fixture(root, "bad"))
    print("workspace search: 17 Rust cases, 3 layouts, paging, focus, parked undo, races and refusals passed")
