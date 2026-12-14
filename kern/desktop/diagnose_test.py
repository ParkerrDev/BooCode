"""Exercise the actual CLI and native desktop with an isolated journal."""
from contextlib import closing
from hashlib import sha256
import os
from pathlib import Path
import shutil
import subprocess
import sys
from tempfile import TemporaryDirectory
from unittest.mock import patch

from diagnose import open_draft, prompt, query
from host import Display, HERE, Workspace
from recovery import Recovery

sys.path.insert(0, os.environ["KERN_TREE"])
from forms.log import read
from forms.storage import decode, encode
from forms.table import Table

CASES = HERE / "reference/diagnose.sha256"
SOURCE = HERE.parent / "store/reference/store"
INFO = ("     PID: 843 (example)\n  Signal: 6 (ABRT) si_code: SI_TKILL\n"
        "  Executable: /opt/example app/bin\n  Message: Stack trace of thread 1:\n"
        "           #0  example\t  \n\n")
LIST = b"old row\n  Mon  2026-12-14\t01:23:45  PST 843 1000\n"
PID = "843"


def samples():
    yield "inbox", (), INFO, LIST
    yield "notification", ("app --test", "/opt/example/file name", "11"), INFO, LIST
    yield "removed", (), "", b""
    yield "failed", ("app", "-", "SIGBUS"), INFO, LIST
    yield "no-signal", (), "  PID: 843 (a (b)) \r\nSignal: 6\r\n", b"one two\n\n"
    yield "control", (" 甲\ta\x7fb\u0080 🧠\x1b ", " café\r", ""), INFO, LIST
    yield "unicode-limit", ("猫" * 257, "👋" * 257, "x" * 256 + "y"), INFO, LIST
    yield "fields", ("-", "-", "-"), INFO, "  一\u2002二\u2003三\u3000四 五\n".encode()
    yield "lines", (), "evidence \r\n" * 63 + INFO + "line\n" * 120, LIST
    yield "byte-limit", (), "é" * 8191 + "a\nx\n", LIST
    yield "over-limit", (), "雪" * 5462 + "\nrest\n", LIST
    yield "whitespace", (), "\t\n   \n \u2002\n", b""
    yield "partial", ("watcher",), "Signal: 6 (ABRT)\n Executable: 路径\n", LIST
    yield "duplicate", (), " PID: 843 (first)\n PID: 843 (second)\n", b"a b"
    yield "lossy", (), b" PID: 843 (\xff)\n\xae\xff", b"\xfe" + LIST


def executable(path, code):
    path.write_text("#!/bin/sh\n" + code)
    path.chmod(0o700)


def journal(root):
    executable(root / "coredumpctl", """
test "$#" = 4 && test "$2" = 843 && test "$3" = --no-pager && test "$4" = --no-legend || exit 2
case "$1" in info|list) ;; *) exit 2 ;; esac
/bin/cat "$HOME/$1"
test ! -f "$HOME/failed"
""")
    executable(root / "omarchycode-desktop", 'printf "%s" "$OMARCHYCODE_DRAFT"\n')


def compare(root, scene, cli, freeze):
    journal(root)
    if cli:
        shutil.copy2(cli, root / "omarchycode")
    hashes = []
    expected = None
    with patch.dict(os.environ, {"PATH": str(root), "HOME": str(root), "OMARCHY_PATH": "/tmp/test omarchy"}):
        for name, facts, log, listing in samples():
            (root / "info").write_bytes(log.encode() if isinstance(log, str) else log)
            (root / "list").write_bytes(listing)
            if name == "failed":
                (root / "failed").touch()
            else:
                (root / "failed").unlink(missing_ok=True)
            if cli:
                env = {k: os.environ[k] for k in ("HOME", "PATH", "OMARCHY_PATH")}
                reference = subprocess.run([root / "omarchycode", "diagnose", PID, *facts], env=env,
                                           cwd=root, capture_output=True, check=True, timeout=6).stdout
            if not freeze:
                actual = prompt(scene, (PID, *facts)).encode()
                if cli:
                    assert actual == reference, name
                if name == "inbox":
                    expected = actual.decode()
            hashes.append(f"{sha256(reference if freeze else actual).hexdigest()}  {name}\n")
        if freeze:
            assert cli
            CASES.write_text("".join(hashes))
            return
        assert "".join(hashes) == CASES.read_text()
        assert "signal:   SIGABRT" in expected and "Stack trace" in expected
        assert expected.endswith("#0  example")
        (root / "info").write_text(INFO)
        (root / "list").write_bytes(LIST)
        report = scene.directory / "incidents.ktb"
        columns = decode(report.read_bytes()).columns
        def incident(i, signal, pid):
            return (i, str(i), "Application", "example", f"Process terminated by signal {signal}",
                    pid, None, 1, 100, 100, "open", None, None)
        rows = (incident(1, "SIGABRT", 843), incident(2, "11", 843), incident(3, "6", None))
        report.write_bytes(encode(Table(columns, rows)))
        assert prompt(scene, report="1") == expected
        assert prompt(scene, report="2") == expected.replace("SIGABRT", "11")
        for bad in ["0", "3", "4", "-1", "na"]:
            refused(prompt, scene, report=bad)
        for bad in ["", "0", "-1", "4294967296", "1 2", "--version"]:
            refused(prompt, scene, (bad,))
        (root / "info").write_bytes(b"a" * 1048577)
        assert "Logs from" not in prompt(scene, (PID,))
        (root / "coredumpctl").unlink()
        assert "unknown" in prompt(scene, (PID,))
    return expected


def refused(fn, *args, **kwargs):
    try:
        fn(*args, **kwargs)
    except ValueError:
        return
    raise AssertionError("expected refusal")


def rejected(scene):
    packet = bytes(24)
    for n in range(len(packet)):
        refused(query, scene, "diagnose", "843", "0", data=packet[:n])
    for bad in [b"\xff", b"\0"]:
        refused(query, scene, "diagnose", "843", "0", data=b"\1\0\0\0" + bad + bytes(20))
    refused(query, scene, "diagnose", "843", "8", data=packet)
    refused(query, scene, "diagnose", "843", "0", data=packet + b"a")


def panes(root, scene, expected):
    log = scene.directory / "log.ktl"
    with closing(Recovery(scene, root / "private")) as rec:
        with closing(Display(scene)) as first:
            first.window.send(14, 0, 0, 0, "prior draft 🐈")
            first.window.send(0, 1)
            rec.save(first.window.editors())
        with closing(open_draft(scene, rec, expected)) as draft:
            w = draft.window
            assert w.active == 3 and w.record()[1] == expected.encode()
            assert (w.anchor, w.focus) == (len(expected.encode()),) * 2
            w.send(11, 2, 0, 0, "z")
            assert w.record()[1] == expected.encode()
            w.send(29, 1)
            assert w.record()[1].decode() == "prior draft 🐈" and w.anchor > w.focus
            rec.save(w.editors())
        transactions = read(log.read_bytes())
        assert expected.encode() not in log.read_bytes() and b"Stack trace" not in log.read_bytes()
        assert len(transactions.transactions) == 1 and not transactions.torn
        assert {op.table for op in transactions.transactions[0]} == {"threads", "panes"}
        with closing(Display(scene, recovery=rec)) as again:
            again.window.send(29, 3)
            assert again.window.record()[1] == expected.encode()
        with closing(open_draft(scene, rec, expected)) as fourth:
            assert fourth.window.active == 4
            rec.save(fourth.window.editors())
        before = log.read_bytes()
        refused(open_draft, scene, rec, expected)
        assert log.read_bytes() == before
        with closing(open_draft(scene, None, expected)) as replacement:
            assert replacement.window.active == 1
            assert replacement.window.record()[1] == expected.encode()
        assert b"Stack trace" not in log.read_bytes()
    other = Workspace(shutil.copytree(SOURCE, root / "full"), editable=True)
    with closing(Recovery(other, root / "large")) as rec, closing(Display(other)) as display:
        w = display.window
        w.send(31, 1, 0, 0, "x" * 131072)
        w.send(31, 2, 0, 0, "y" * 131072)
        rec.save(w.editors())
        before = query(other, "layout")
        refused(open_draft, other, rec, expected)
        assert query(other, "layout") == before and not (other.directory / "log.ktl").exists()


if __name__ == "__main__":
    freeze = "--freeze" in sys.argv
    cli = Path(sys.argv[1]).resolve(strict=True) if len(sys.argv) > 1 else None
    with TemporaryDirectory(dir=os.environ.get("TMPDIR", "/var/tmp")) as tmp:
        root = Path(tmp)
        scene = Workspace(shutil.copytree(SOURCE, root / "scene"), editable=True)
        expected = compare(root, scene, cli, freeze)
        if not freeze:
            rejected(scene)
            panes(root, scene, expected)
            print("desktop diagnosis: 15 Rust prompts, inbox lookup, journal limits, private draft and refusals passed")
