"""Exercise the Reports inbox using only synthetic table rows and journals."""
from contextlib import closing
from hashlib import sha256
import json
import os
from pathlib import Path
import sqlite3
import subprocess
import sys
from tempfile import TemporaryDirectory
from unittest.mock import patch

from diagnose import diagnose_report, prompt, query, reports_page
from diagnose_test import INFO, LIST, journal, refused
from harness_test import draw
from host import HERE, Workspace, connect
from panes_test import click, fixture, image, point, store
from forms.log import read
from forms.storage import decode, encode
from forms.table import Table

REFERENCE = HERE / "reference/reports.sha256"


def samples():
    for i in range(1, 151):
        status = ("open", "closed", "submitting", "published", "open", "unconfirmed")[i % 6]
        yield (i, f"tag{i}", "Tool", f"Report {i}", "Unavailable", None, None,
               i + 1, 1, i % 12, status, None, None)
    yield (151, "a", "Provider", 'Worker "a" 漢字', "Turn failed", None, None, 3, 1, 21, "open", None, None)
    yield (152, "b", "Application", "example", "Process terminated by signal SIGABRT",
           843, None, 2, 1, 21, "open", None, None)
    yield (153, "c", "Application", "Ignored", "Dismissed", 843, None, 4, 1, 22, "closed", None, None)


def replace(scene, rows):
    table = scene.directory / "incidents.ktb"
    table.write_bytes(encode(Table(decode(table.read_bytes()).columns, tuple(rows))))


def digest(order, draft):
    return sha256((" ".join(map(str, order)) + "\n" + draft).encode()).hexdigest() + "\n"


def rust(root, cli):
    state = root / "rust"
    def inbox(*args):
        env = {"HOME": str(root), "TASTO_HOME": str(state), "PATH": "/usr/bin:/bin"}
        return subprocess.run([cli, "inbox", *args], cwd=root, env=env, timeout=10,
                              check=True, capture_output=True).stdout.decode().removesuffix("\n")

    assert json.loads(inbox("list")) == []
    with closing(sqlite3.connect(state / "state.db")) as db:
        db.executemany("INSERT INTO incidents VALUES (?,?,?,?,?,?,?,?,?,?,?,?,?)", samples())
        db.commit()
    rows = json.loads(inbox("list"))
    assert len(rows) == 100 and [r["id"] for r in rows[:2]] == [152, 151]
    return digest([r["id"] for r in rows], inbox("draft", "151"))


def traverse(w, width, height):
    w.send(16, 0, width, height)
    assert w.tree[0].key == "reports"
    assert w.action(15) == w.action(73) == click(w, "reports-back") == ("back", ())
    assert w.action(7) == click(w, "reports-reload") == ("reports", ())
    assert w.action(8) == ("ignore", ())
    order = []
    for _ in range(100):
        ids = [int(n.key[7:]) for n in w.tree if n.key.startswith("report-")]
        assert ids
        for ident in ids:
            x, y = point(w, f"report-{ident}")
            assert 0 < x < width and 0 < y < height
            action, target = click(w, f"report-{ident}")
            assert action == "diagnose" and target[0] == ident
        order.extend(ids)
        if not any(n.key == "reports-next" for n in w.tree):
            break
        assert click(w, "reports-next") == ("redraw", ())
        w.send(16, 0, width, height)
    assert len(order) == len(set(order)) == 100
    for _ in range(100):
        if not any(n.key == "reports-prev" for n in w.tree):
            break
        assert click(w, "reports-prev") == ("redraw", ())
        w.send(16, 0, width, height)
    assert click(w, "report-152") == ("diagnose", (152, 2, 21, 843, 1))
    return order


def checks(root, expected):
    scene = fixture(root, "reports")
    replace(scene, [])
    with closing(reports_page(scene)) as page:
        assert any(n.text == "No open reports on this device." for n in page.window.tree)
    refused(reports_page, Workspace(scene.directory))
    rows = list(samples())
    replace(scene, rows)
    with connect(scene) as workspace, closing(reports_page(scene)) as page:
        assert workspace.action(73) == click(workspace, "inbox") == ("reports", ())
        workspace.send(14, value="keep 🐈")
        saved = workspace.editors()
        w = page.window
        details = query(scene, "report-target", 151, 3, 21, 0, 1)
        assert details.startswith(b"0\n")
        for size in [(1420, 900), (480, 360), (320, 240)]:
            order = traverse(w, *size)
            assert digest(order, details[2:].decode()) == expected
            draw(scene, w)
        assert workspace.editors() == saved
        crash = click(w, "report-152")[1]
        tool = click(w, "report-151")[1]
        for i in range(5):
            bad = list(crash)
            bad[i] += 1
            refused(diagnose_report, scene, workspace, bad)
        before = image(scene)
        def changed(*_):
            replace(scene, rows[:-2])
            return ""
        with patch("diagnose.journal", changed):
            refused(diagnose_report, scene, workspace, crash)
        replace(scene, rows)
        assert image(scene) == before and workspace.editors() == saved
        journal(root)
        (root / "info").write_text(INFO)
        (root / "list").write_bytes(LIST)
        with patch.dict(os.environ, {"HOME": str(root), "PATH": str(root)}):
            reference = prompt(scene, report="152")
            with closing(diagnose_report(scene, workspace, crash)) as draft:
                assert draft.window.active == 3 and draft.window.record()[1] == reference.encode()
                draft.window.send(29, 1)
                assert draft.window.record()[1] == "keep 🐈".encode()
                draft.window.send(11, 2, value="z")
                assert not draft.window.record()[1]
                with patch("diagnose.journal", side_effect=AssertionError("unexpected journal")):
                    with closing(diagnose_report(scene, draft.window, tool)) as other:
                        assert other.window.active == 4 and other.window.record()[1] == details[2:]
        log = (scene.directory / "log.ktl").read_bytes()
        assert b"Stack trace" not in log and b"Turn failed" not in log and b"keep" not in log
        transactions = read(log)
        assert len(transactions.transactions) == 2 and not transactions.torn
        assert {op.table for tx in transactions.transactions for op in tx} == {"threads", "panes"}
        refused(diagnose_report, scene, workspace, tool)
        assert store(scene, "layout").decode().split()[1:3] == ["2", "11"]
        assert workspace.editors() == saved


if __name__ == "__main__":
    with TemporaryDirectory(dir=os.environ.get("TMPDIR", "/var/tmp")) as folder:
        root = Path(folder)
        if len(sys.argv) > 1:
            capture = rust(root, Path(sys.argv[1]).resolve(strict=True))
            if "--freeze" in sys.argv:
                REFERENCE.write_text(capture)
            assert REFERENCE.read_text() == capture
        checks(root, REFERENCE.read_text())
        print("desktop reports: Rust ordering, 100 rows at three sizes, private drafts, undo and stale targets passed")
