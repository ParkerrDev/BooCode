"""Exercise the live reader with a synthetic app-server and disposable workspaces."""
from concurrent.futures import CancelledError
from contextlib import ExitStack, closing
from pathlib import Path
import subprocess
from tempfile import TemporaryDirectory
import time

from catalog_test import click
from codex_limits import CHANGED, Live, State, profiles, split_profiles
from host import HERE, connect
from limits import limits_page
from limits_profiles_test import profile, query, reject
from limits_test import IGNORE, frame, has, repaint
from panes_test import fixture, image
from statistics_test import labels, redraw

PEER = HERE.parent / "limits/peer.py"


def mock(root, name, scenario):
    folder = root / name
    folder.mkdir(mode=0o700)
    (folder / "case").write_text(scenario)
    return folder


def show(page, size=(480, 360)):
    w = page.window
    w.send(16, 0, *size)
    frame(page.scene, w)
    return w


def refresh(page):
    page.batch.future.result(timeout=15)
    name, args = page.window.action(79)
    assert name == "limit-at"
    updated = page.refreshed(args)
    assert updated.batch.future is None
    assert b"PRIVATE" not in updated.snapshot and b"/" not in updated.snapshot
    return updated


def flow(root, size):
    scene = fixture(root, f"local-{size[0]}")
    folder = mock(root, f"Codex 雪 {size[0]}", "32")
    with ExitStack() as stack:
        def keep(resource):
            return stack.enter_context(closing(resource))
        live = keep(Live(PEER, home=root))
        workspace = stack.enter_context(connect(scene))
        workspace.send(14, 0, 0, 0, "Uncommitted prompt")
        workspace.send(14, 0, 0, 0, "!")
        workspace.send(0, 1)
        saved = workspace.handover()
        page = keep(limits_page(scene, live))
        w = show(page, size)
        assert "No folder linked" in labels(w) and page.batch.future is None
        redraw(w, "limits-profile-1")
        frame(scene, w)
        cmd = click(w, "limits-link")
        assert cmd[0] == "limit-link"
        reject(scene, "inside your home", page.bind, *cmd, root)
        pending = keep(page.bind(*cmd, folder))
        w = show(pending, size)
        assert "Checking…" in labels(w)
        assert w.action(80, 0, 65) == IGNORE
        redraw(w, "limits-profile-1")
        before = image(scene)
        ready = keep(refresh(pending))
        w = show(ready, size)
        assert {"Unlink", "Signed in", "Pro", "68% left", "Hide"} <= set(labels(w)), labels(w)
        assert any("2 reset credits" in text for text in labels(w))
        assert not has(w, "limits-use-reset") and image(scene) == before
        assert (folder/"calls").read_text().splitlines() == [
            "initialize", "initialized", "account/read", "account/rateLimits/read"]
        redraw(w, "limits-back")
        redraw(w, "limits-windows")
        frame(scene, w)
        assert {"Codex · 5h", "68% left"} <= set(labels(w)), labels(w)
        redraw(w, "limits-member-1")
        hidden = keep(ready.change(*click(w, "limits-visibility")))
        w = show(hidden, size)
        hidden = keep(refresh(hidden))
        w = show(hidden, size)
        assert "Hidden" in labels(w)
        redraw(w, "limits-profile-1")
        assert {"Show", "Signed in", "68% left"} <= set(labels(w))
        reject(scene, "Account settings changed", page.bind, *cmd, folder)
        unlinked = keep(hidden.bind(*click(w, "limits-unlink")))
        assert "No folder linked" in labels(show(unlinked, size))
        assert not unlinked.batch.future and (folder/"case").read_text() == "32"
        assert workspace.handover() == saved
        workspace.send(11, 2, 0, 0, "z")
        assert workspace.record()[1] == b"Uncommitted prompt"


def attach(scene, row, folder):
    data = str(folder).encode()
    query(scene, "link-codex", row.name, str(row.version),
          data=len(data).to_bytes(4, "little") + data)


def rows(scene):
    return profiles(split_profiles(query(scene, "limits-profiles"))[0])


def isolation(root):
    scene = fixture(root, "mixed")
    for name in (b"Work", "Café 雪".encode(), b"Expired", b"Unsupported"):
        with closing(limits_page(scene)) as editor:
            editor.change("limit-add", (), name).close()
    modes = ("0", "100", "anon", "invalid", "apikey")
    for row, mode in zip(rows(scene), modes, strict=True):
        attach(scene, row, mock(root, mode, mode))
    with closing(Live(PEER, home=root)) as live:
        with closing(limits_page(scene, live)) as initial:
            w = show(initial)
            assert "Checking linked Codex accounts…" in labels(w)
            redraw(w, "limits-accounts")
            redraw(w, "limits-add")
            w.send(14, 0, 0, 0, "Unsaved")
            initial.batch.future.result(timeout=8)
            assert w.action(79) == IGNORE and w.record()[1] == b"Unsaved"
            repaint(w, w.action(15))
            with closing(refresh(initial)) as ready:
                w = show(ready, (1420, 860))
                assert {"Signed out", "Signed in", "No reading", "Not a ChatGPT account"} <= set(labels(w))
                redraw(w, "limits-windows")
                assert "50% left" in labels(w) and any("Partial usage" in s for s in labels(w))
                assert b'2 "5h" 100' in ready.snapshot
        with closing(limits_page(scene, live)) as stale:
            stale.batch.future.result(timeout=8)
            row = rows(scene)[0]
            query(scene, "hide", row.name, str(row.version))
            reject(scene, CHANGED, stale.refreshed, (0, 0))
        replacement = mock(root, "replaced", "32")
        row = rows(scene)[0]
        attach(scene, row, replacement)
        with closing(limits_page(scene, live)) as moved:
            assert moved.batch.results[0] == (State.MOVED, b"")
            assert not (replacement/"calls").exists()


def shared(root):
    scene = fixture(root, "shared")
    folder = mock(root, "same home 雪", "25")
    raw = str(folder).encode()
    home = str(len(raw)).encode() + b":" + raw
    records = [profile(name).replace(b"[] -", b"[] " + home) for name in ("First", "Second")]
    query(scene, "import", data=b"=" + b"".join(records))
    query(scene, "hide", "First", "1")
    with closing(Live(PEER, home=root)) as live:
        with closing(limits_page(scene, live)) as page:
            assert page.batch.results == [(State.MOVED, b"")] * 2
            assert page.batch.future is None and not (folder / "calls").exists()
            assert raw not in page.snapshot
            query(scene, "unlink-codex", "First", "2")
            reject(scene, CHANGED, page.batch.validate)
        with closing(limits_page(scene, live)) as page:
            with closing(refresh(page)) as result:
                assert [status for status, _ in result.batch.results] == [State.UNLINKED, State.READY]
                assert "75% left" in labels(show(result))


def cancelled(root):
    scene = fixture(root, "cancel")
    query(scene, "import", data=b"=" + profile("Early") + profile("Slow"))
    folder = mock(root, "wait", "wait")
    attach(scene, rows(scene)[0], mock(root, "early", "25"))
    attach(scene, rows(scene)[1], folder)
    with closing(Live(PEER, home=root)) as live:
        with closing(limits_page(scene, live)) as page:
            future = page.batch.future
            for _ in range(400):
                if (folder/"calls").exists():
                    break
                time.sleep(0.01)
            assert (folder/"calls").exists()
            assert page.batch.ready() and not future.done()
            partial = page.refreshed(page.window.action(79)[1])
        with closing(partial):
            w = show(partial)
            assert "75% left" in labels(w) and any("Checking more" in s for s in labels(w))
            redraw(w, "limits-accounts")
            assert {"Signed in", "Checking…"} <= set(labels(w))
            assert not partial.batch.ready() and not partial.batch.stop.is_set()
        try:
            future.result(timeout=3)
        except CancelledError:
            pass
        else:
            raise AssertionError("Reader survived page close")
        assert not Path("/proc", (folder/"pid").read_text()).exists()


def capacity(root):
    scene = fixture(root, "maximum")
    names = [f"Account {i}" for i in range(63)] + ["W" * 48]
    query(scene, "import", data=b"=" + b"".join(map(profile, names)))
    query(scene, "hide", names[-1], "1")
    for index, row in enumerate(rows(scene)):
        folder = mock(root, f"capacity-{index}", "0" if index < 32 else "100")
        attach(scene, row, folder)
    with closing(Live(PEER, home=root)) as live, closing(limits_page(scene, live)) as page:
        with closing(refresh(page)) as full:
            w = show(full)
            seen = []
            for _ in names:
                frame(scene, w)
                assert "50% left" in labels(w)
                seen.extend(s for s in labels(w) if s in names)
                if not has(w, "limits-next"):
                    break
                redraw(w, "limits-next")
            assert seen == names
            redraw(w, "limits-member-64")
            frame(scene, w)
            assert {"Hidden", "Signed in", "0% left"} <= set(labels(w))
            assert not full.batch.ready() and full.batch.next_check > time.monotonic() + 280
            full.batch.next_check = time.monotonic()
            assert full.batch.ready()
            with closing(full.refreshed(w.action(79)[1])) as updating:
                assert {"Checking…", names[-1]} <= set(labels(show(updating)))


def cli():
    for args in ([], ["--limits-snapshot", "unused"]):
        p = subprocess.run([HERE/"window.py", "--limits-codex", PEER, *args],
                           capture_output=True, timeout=10)
        assert p.returncode == 2 and b"usage:" in p.stderr, p.stderr


with TemporaryDirectory() as directory:
    base = Path(directory)
    for viewport in [(480, 360), (1420, 860)]:
        flow(base, viewport)
    isolation(base)
    shared(base)
    cancelled(base)
    capacity(base)
    cli()
print("live limits: link, hide, unlink, pooling, private drafts, stale reads, cancellation and CLI passed")
