"""Exercise the Reports inbox using only synthetic table rows and journals."""
from contextlib import closing, contextmanager
from hashlib import sha256
import json
import os
from pathlib import Path
import sqlite3
import subprocess
import sys
from tempfile import TemporaryDirectory
from unittest.mock import patch

from diagnose import diagnose_report, dismiss_report, prompt, reports_page
from diagnose_test import INFO, LIST, executable, journal, query, refused
from harness_test import draw
from host import HERE, Workspace, connect
from paint import PangoCairo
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


def draw_reports(scene, w):
    labels = {"Diagnose with AI", "Dismiss locally", "Reload", "Back"}
    shown = set()
    render = PangoCairo.show_layout

    def inspect(ctx, layout):
        text = layout.get_text()
        if text in labels:
            assert not layout.is_ellipsized(), (text, w.tree[0].rect)
            shown.add(text)
        render(ctx, layout)

    with patch.object(PangoCairo, "show_layout", inspect):
        draw(scene, w)
    assert shown == labels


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
            key = f"dismiss-report-{ident}"
            buttons = [n for n in w.tree if n.key == key]
            if target[-1] == 2:
                assert not buttons
                continue
            dismiss, = buttons
            left, top, wide, tall = dismiss.rect
            assert 0 <= left < left + wide <= width and 0 <= top < top + tall <= height
            assert wide >= 80 and tall >= 28
            assert click(w, key) == ("dismiss-report", (ident, target[1]))
            diagnose = next(n for n in w.tree if n.key == f"report-{ident}")
            dx, dy, dw, dh = diagnose.rect
            if width < 520:
                assert dy + dh <= top and dx == left
            else:
                assert dx + dw <= left and dy == top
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


@contextmanager
def no_journal(root):
    with TemporaryDirectory(dir=root) as tmp:
        marker = Path(tmp) / "unexpected"
        executable(Path(tmp) / "coredumpctl", 'echo called > "$HOME/unexpected"')
        with patch.dict(os.environ, {"HOME": tmp, "PATH": tmp}):
            yield
        assert not marker.exists()


def dismissal(root):
    scene = fixture(root, "dismiss")
    capture = ("capture-crash", 843, "/private/bin/editor", "SIGABRT")
    assert store(scene, *capture) == b"id occurrences\n1 1\n"
    with connect(scene) as workspace, closing(reports_page(scene)) as first:
        workspace.send(14, value="private original")
        original = workspace.editors()
        action, stale = click(first.window, "dismiss-report-1")
        assert (action, stale) == ("dismiss-report", (1, 1))
        assert store(scene, *capture) == b"id occurrences\n1 2\n"
        before = image(scene)
        with no_journal(root):
            refused(dismiss_report, scene, stale)
            refused(dismiss_report, Workspace(scene.directory), (1, 2))
            for invalid in ((), (True, 2), (1, 0), (1, "2"), (1, 2**31), (2**63, 1), (1, 2, 3)):
                refused(dismiss_report, scene, invalid)
            assert image(scene) == before
            assert click(first.window, "dismiss-report-1") == (action, stale)
            assert click(first.window, "reports-reload") == ("reports", ())
            with closing(reports_page(scene)) as updated:
                _, current = click(updated.window, "dismiss-report-1")
                assert current == (1, 2)
                wrong = root / "wrong-receipt"
                executable(wrong, """test "$2" = dismiss-incident && test "$3" = 1 && test "$4" = 2 || exit 1
echo called > "$HOME/checked"
printf 'id occurrences\n1 1\n'
""")
                with patch("diagnose.STORE", wrong), patch.dict(os.environ, {"HOME": str(root)}):
                    refused(dismiss_report, scene, current)
                assert (root / "checked").is_file()
                assert image(scene) == before
                with closing(dismiss_report(scene, current)) as empty:
                    assert any(n.text == "No open reports on this device." for n in empty.window.tree)
                    assert not any(n.key.startswith("dismiss-report-") for n in empty.window.tree)
                refused(dismiss_report, scene, current)
                refused(diagnose_report, scene, workspace, click(updated.window, "report-1")[1])
        assert workspace.editors() == original
        ops = read((scene.directory / "log.ktl").read_bytes()).transactions
        assert len(ops) == 3 and all(len(tx) == 1 and tx[0].table == "incidents" for tx in ops)
        last, closed = ops[-2][0].row, ops[-1][0].row
        assert closed == (*last[:10], "closed", *last[11:])
        store(scene, "compact")
        assert store(scene, *capture) == b"id occurrences\n2 1\n"
        assert workspace.editors() == original


def dismissal_failures(root):
    scene = fixture(root, "dismiss-failures")
    pending = (1, "a", "Tool", "Pending", "test", None, None, 1, 1, 2, "submitting", None, None)
    unknown = (2, "b", "Tool", "Review", "test", None, 2, 3, 1, 2, "unconfirmed", "example/project", 76)
    replace(scene, [pending, unknown])
    with closing(reports_page(scene)) as page:
        assert not any(n.key == "dismiss-report-1" for n in page.window.tree)
        _, target = click(page.window, "dismiss-report-2")
        before = image(scene)
        refused(dismiss_report, scene, (1, 1))
        assert image(scene) == before
        log = scene.directory / "log.ktl"
        log.write_bytes(b"broken")
        refused(dismiss_report, scene, target)
        assert log.read_bytes() == b"broken"
        log.unlink()
        # The command may commit even when the new page cannot be built.
        with patch("diagnose.reports_page", side_effect=OSError("offline")):
            try:
                dismiss_report(scene, target)
            except ValueError as error:
                assert str(error).startswith("Report dismissed locally.")
            else:
                raise AssertionError("expected a reload failure")
        assert click(page.window, "reports-reload") == ("reports", ())
        with closing(reports_page(scene)) as fresh:
            assert click(fresh.window, "report-1") == ("diagnose", (1, 1, 2, 0, 2))
            assert not any(n.key == "report-2" for n in fresh.window.tree)
        change, = read(log.read_bytes()).transactions
        assert change[0].row == (*unknown[:10], "closed", *unknown[11:])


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
            draw_reports(scene, w)
        assert workspace.editors() == saved
        crash = click(w, "report-152")[1]
        tool = click(w, "report-151")[1]
        for i in range(5):
            bad = list(crash)
            bad[i] += 1
            refused(diagnose_report, scene, workspace, bad)
        before = image(scene)
        # Replace the report while the actual journal child runs.
        table = scene.directory / "incidents.ktb"
        changed = root / "changed"
        changed.write_bytes(encode(Table(decode(table.read_bytes()).columns, tuple(rows[:-2]))))
        executable(root / "coredumpctl", 'if test "$1" = info; then /bin/mv "$HOME/changed" "$TABLE"; fi')
        with patch.dict(os.environ, {"HOME": str(root), "PATH": str(root), "TABLE": str(table)}):
            refused(diagnose_report, scene, workspace, crash)
        assert not changed.exists()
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
                with no_journal(root):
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
        with patch.dict(os.environ, {"HOME": str(root), "PATH": str(root)}):
            checks(root, REFERENCE.read_text())
        launch = subprocess.Popen

        def local_only(command, **kwargs):
            assert command[0] in (HERE / "build/store", HERE / "build/desktop", HERE / "build/diagnose"), command
            if command[0] == HERE / "build/diagnose":
                assert command[3] in ("target", "reports", "dismiss"), command
            if command[0] == HERE / "build/store":
                assert command[2] in ("desktop-view", "capture-crash", "dismiss-incident",
                                      "report-target", "reports", "compact"), command
            return launch(command, **kwargs)

        with patch.object(subprocess, "Popen", local_only):
            dismissal(root)
            dismissal_failures(root)
        print("desktop reports: Rust ordering, 100 rows at three sizes, private drafts, stale targets, dismissal and reload passed")
