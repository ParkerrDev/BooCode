"""Two independent desktop catalogs sharing only explicitly saved project drafts."""
from contextlib import closing
from pathlib import Path
import subprocess
from tempfile import TemporaryDirectory

from catalog import Catalog
from catalog_test import click, paint
from delivery_test import private, rows
from forms.table import parse
from host import Display, HERE, Workspace
from outbox_test import screen
from panes_test import image, store
from project_form import fields, ProjectForm
from recovery import Recovery

SYNC = HERE / "build/sync"
SAVED = '  École 雪\nnotes e\u0301  '.encode()
PRIVATE = ("left private 🥝", "right private 🌳")
HELD = "unsent private queue"
KEYS = (HERE.parent / "sync/reference/keys.kn").read_text()
ALPHA = dict(parse(KEYS.split("{", 1)[1].split("}", 1)[0]).rows)["Alpha"]
SCOPE = b"DSP1\x01\0\0\0" + ALPHA.encode()


def peer(root, name):
    scene = Workspace(root / name, editable=True)
    folder = root / (name + "-project")
    folder.mkdir()
    form = ProjectForm(scene, None)
    with closing(form.page()) as page:
        page.window.send(14, value="Alpha")
        page.window.send(29, 2)
        page.window.send(14, value=str(folder))
        with closing(form.submit(None, fields(page.window))) as first:
            assert first.window.record()[1] == b""
    return Catalog(scene, 1, "Alpha")


def call(cat, *args, data=b""):
    result = subprocess.run([SYNC, cat.scene.directory, *map(str, args)], input=data,
                            capture_output=True, timeout=10, check=True)
    assert not result.stderr
    assert all(text.encode() not in result.stdout for text in (*PRIVATE, HELD))
    assert str(cat.scene.directory.parent).encode() not in result.stdout
    return result.stdout


def exchange(a, b):
    # Each synthetic catalog explicitly approves the one frozen project.
    # The fixture always fits one page. Rescan from zero to test replay.
    for cat in (a, b):
        assert call(cat, "projects") == SCOPE
    upload = call(a, "export", 0, data=SCOPE)
    reply = call(b, "reconcile", 0, 0, data=SCOPE + upload)
    assert int.from_bytes(reply[:8], "little") > 0
    assert int(call(a, "import", 0, data=SCOPE + reply[8:])) >= 0


class Approved:
    """Pin both identities and the last observed checkpoint outside the stores."""
    def __init__(self, a, b):
        self.a, self.b = a, b
        self.ids = tuple(store(cat.scene, "workspace-id").decode().strip() for cat in (a, b))
        assert self.ids[0] != self.ids[1]
        self.last = self.position("approve")
        assert self.last[1:] == (0, 0, 0)

    def position(self, action, *args, frame=b""):
        result = call(self.a, action, self.b.scene.directory, *self.ids, *args, data=SCOPE + frame)
        table = parse(result.decode())
        assert table.columns == ("epoch", "generation", "sent", "received")
        row, = table.rows
        return row

    def __call__(self, a, b):
        assert (a, b) in ((self.a, self.b), (self.b, self.a))
        assert self.last == self.position("status")
        for _ in range(4):
            start = self.last
            for direction in ("ab", "ba"):
                args = (*self.last[:2], direction)
                frame = call(self.a, "offer", self.b.scene.directory, *self.ids, *args, data=SCOPE)
                assert frame.startswith(b"DPG1")
                next_row = self.position("apply", *args, frame=frame)
                assert next_row[0] == self.last[0] and self.last[1] <= next_row[1] <= self.last[1] + 1
                self.last = next_row
            if self.last == start:
                return
        raise AssertionError("two small catalogs did not converge")


class Automatic(Approved):
    """Use one bounded two-way run with the previously approved identities."""

    resumed = False

    def __call__(self, a, b):
        assert (a, b) in ((self.a, self.b), (self.b, self.a))
        for _ in range(4):
            if self.step() == "complete":
                return
            self.resumed = True
        raise AssertionError("the two catalogs did not finish within four runs")

    def step(self):
        result = call(self.a, "run", self.b.scene.directory, *self.ids, *self.last[:2], 1, data=SCOPE)
        report = parse(result.decode())
        assert report.columns == tuple(
            "left right epoch generation sent received rounds pages_ab pages_ba rows_ab rows_ba outcome".split())
        row, = report.rows
        assert row[:3] == (*self.ids, self.last[0]) and row[-1] in ("complete", "resume")
        assert max(row[7:9]) == row[6] <= 1
        if row[-1] == "resume":
            assert row[3] > self.last[1]
        assert row[3] == self.last[1] + row[7] + row[8]
        assert row[4] >= self.last[2] and row[5] >= self.last[3]
        assert row[2:6] == self.position("status")
        self.last = row[2:6]
        return row[-1]


def checkpoint(cat, text):
    with screen(cat.scene, provider="Codex") as view:
        view.type(HELD)
        assert view.press("submit").outcome == "held"
        view.type(text)
        paused = view.press("undo").pane
        assert paused.count == 1 and not paused.running and paused.queue[0].text == HELD
        w = view.window
        w.send(0, 1)
        view.save()
        return w.editors()


def queues(peers):
    files = [next(private(cat.scene).glob("send.*.ktb")).read_bytes() for cat in peers]
    assert all(HELD.encode() in data for data in files)
    return files


def branches(a, b, transfer):
    with closing(Display(a.scene)) as main:
        w = main.window
        w.send(14, value=SAVED.decode())
        assert w.action(13) == ("catalog", (1, 1, 1))
        assert w.record()[1] == SAVED
        a.request("save", None, w.record()[1])
    transfer(a, b)
    with closing(a.page()) as left, closing(b.page()) as right, closing(b.page()) as stale:
        for page, suffix in ((left, " west"), (right, " east"), (stale, " stale")):
            w = page.window
            assert w.record(1)[1] == SAVED
            assert click(w, "edit-draft-0") == ("revise", (1,))
            w.send(32, 1)
            w.send(14, value=suffix)
            assert w.action(13) == ("commit", (1,))
        for cat, page in ((a, left), (b, right)):
            cat.request(*cat.change(page.window, "commit", 1))
        transfer(a, b)
        try:
            b.request(*b.change(stale.window, "commit", 1))
        except ValueError as error:
            assert "changed elsewhere" in str(error)
        else:
            raise AssertionError("stale save overwrote a parallel draft")
        assert stale.window.record()[1] == SAVED + b" stale"


def reuse(cat, snapshot):
    store(cat.scene, "compact")
    with closing(Recovery(cat.scene, private(cat.scene), 1)) as session, \
            closing(Display(cat.scene, recovery=session)) as main, closing(cat.page()) as page:
        source, w = main.window, page.window
        assert source.editors() == snapshot
        records = dict(w.record(n) for n in (1, 2))
        assert set(records.values()) == {SAVED + b" west", SAVED + b" east"}
        assert sum(node.text.startswith("Parallel edit") for node in w.tree) == 2
        paint(cat.scene, w)
        assert click(w, "draft-0") == ("insert", (1,))
        source.send(14, value=w.record(1)[1].decode())
        assert source.record()[1].endswith(w.record(1)[1])
        source.send(11, 2, value="z")
        assert source.editors() == snapshot
        return records


def check(root, driver=None):
    peers = [peer(root, name) for name in ("left", "right")]
    a, b = peers
    snapshots = [checkpoint(cat, text) for cat, text in zip(peers, PRIVATE)]
    paused = queues(peers)
    transfer = driver(a, b) if driver else exchange
    branches(a, b, transfer)
    if driver is Automatic:
        assert transfer.resumed
    left, right = (reuse(cat, state) for cat, state in zip(peers, snapshots))
    assert left == right
    removed = next(uid for uid, text in left.items() if text.endswith(b" west"))
    a.request("remove", removed)
    transfer(a, b)
    transfer(b, a)
    committed = [image(cat.scene) for cat in peers]
    transfer(a, b)
    for cat, original in zip(peers, committed):
        assert image(cat.scene) == original
        with closing(cat.page()) as page:
            assert page.window.record(1)[1] == SAVED + b" east"
            assert not any(n.text.startswith("Parallel edit") or n.key == "draft-1" for n in page.window.tree)
        assert not rows(cat.scene, "messages") and not rows(cat.scene, "live_turns")
        assert all(text.encode() not in data for text in (*PRIVATE, HELD) for data in original.values())
    assert queues(peers) == paused


if __name__ == "__main__":
    for driver in (None, Approved, Automatic):
        with TemporaryDirectory() as tmp:
            check(Path(tmp), driver)
    print("draft peers: rescans, approved pages and two-way runs, stale save, sibling reuse, restart and deletion passed")
