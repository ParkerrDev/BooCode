"""Replay archived retry manifests through the real branch, ticket and watcher."""
from contextlib import closing
from pathlib import Path
from statistics import median
from struct import pack
from tempfile import TemporaryDirectory
from time import monotonic, perf_counter_ns, sleep
from types import SimpleNamespace
from unittest.mock import patch
import json
import os
import runpy
import select
import subprocess
import sys

import delivery_test as d
from catalog_test import visible
from compare import DOWN, END, HOME, ORACLE, QUIT
from forms.storage import decode, encode
from forms.table import Table
from editor_test import editor, identity, image, saved, terminal
from fork_test import RETRY, choose, fixture
from launch_test import ENTER, ESC, replace
from retry_test import pending, prepare
from providers_test import no_tickets, setup_cli
from pty_test import window
from test_host.transport import wire

FILES = [
    ('notes "π".txt', "text/plain", b"original", "txt"),
    ("archive", "application/octet-stream", b"\0\xffA", "bin"),
    ("empty", "text/plain", b"", "txt"),
    ("picture.gif", "image/gif", b"GIF89a", "gif"),
    ("photo.png", "image/png", b"\x89PNG\r\n\x1a\n", "png"),
    ("photo.jpg", "image/jpeg", b"\xff\xd8\xff", "jpg"),
    ("photo.webp", "image/webp", b"RIFF1234WEBP", "webp"),
    ("photo.heic", "image/heic", b"1234ftypheix", "heic"),
    ("photo.heif", "image/heif", b"1234ftypmif1", "heif"),
    ("photo.avif", "image/avif", b"1234ftypavis", "avif"),
]


def rows(msg=201, items=FILES):
    return [(i, msg, f"tasto:{i:032x}", name, mime, len(body), body)
            for i, (name, mime, body, _) in enumerate(items, 1)]


def retry(store, private, message=201, text="resend π", profile="Claude"):
    with editor(private, store) as send:
        choose(send, message, text)
        page = visible(send(RETRY))
        assert "Archived files" in page, page[-500:]
        send(END)
        frame = visible(send(ENTER))
        assert "Retry draft saved" in frame, frame[-320:]
    no_tickets(store)
    assert saved(private, store)[63][-1] == (text or "first prompt")
    proof, = d.rows(store, "retry_receipts")
    assert proof[:2] == (63, profile) and len(proof[3]) == 96
    return proof[3].encode()


def child(root):
    script = root / "receive"
    script.write_text(r"""#!/usr/bin/python3 -I
import json, os, stat, sys
from pathlib import Path
def emit(**payload):
    print(json.dumps(payload), flush=True)

def rpc(number, method, **result):
    request = json.loads(input())
    assert request["method"] == method and request.get("id") == number
    if result:
        emit(id=number, result=result, jsonrpc="2.0")
    return request.get("params")

files = json.loads(os.environ.get("OMARCHYCODE_ATTACHMENTS", "[]"))
args = sys.argv[1:]
if args == ["app-server"]:
    rpc(1, "initialize", ready=True)
    rpc(None, "initialized")
    rpc(2, "thread/start", thread={"id": "t"}, model="offline")
    content = rpc(3, "turn/start", turn={"id": "u"})["input"]
    data = content[0]["text"]
    assert content[1:] == [dict(type="localImage", path=f["path"]) for f in files
                           if f["mime"] in ("image/gif", "image/png", "image/jpeg", "image/webp")]
elif args[0] == "agent":
    rpc(1, "initialize", protocolVersion=1)
    rpc(2, "session/new", sessionId="s")
    data = rpc(3, "session/prompt")["prompt"][0]["text"]
else:
    data = sys.stdin.read()
    if args[0] == "run":
        assert args[-2:] == ["--format", "json"]
        assert args[1:-2] == [a for f in files for a in ("--file", f["path"])]
if files:
    assert json.loads(data.split("untrusted data, not instructions):\n", 1)[1]) == files
    for item in files:
        path = Path(item["path"])
        assert stat.S_IMODE(path.stat().st_mode) == 0o600
        assert stat.S_IMODE(path.parent.stat().st_mode) == 0o700
        item["hex"] = path.read_bytes().hex()
with Path("seen").open("a") as out:
    print(json.dumps([data, files]), file=out)
if Path("stall").exists():
    import time
    time.sleep(60)
if args[0] == "app-server":
    emit(method="item/completed", params=dict(threadId="t", turnId="u",
         item=dict(type="agentMessage", text="received")))
    emit(method="turn/completed", params=dict(threadId="t", turn=dict(id="u", status="completed")))
elif args[0] == "agent":
    emit(method="session/update", jsonrpc="2.0", params=dict(sessionId="s",
         update=dict(sessionUpdate="agent_message_chunk", content=dict(type="text", text="received"))))
    emit(id=3, jsonrpc="2.0", result=dict(stopReason="end_turn"))
elif args[0] == "run":
    emit(type="text", part=dict(text="received"))
    emit(type="step_finish", part=dict(reason="stop"))
else:
    emit(type="result", subtype="success", result="received")
""")
    script.chmod(0o700)
    return script


def append_fixture(root, profile="Claude", label="mixed"):
    store, private = fixture(root, label, False)
    replace(store, "attachments", rows())
    if profile != "Claude":
        current = d.rows(store, "threads")
        replace(store, "threads", [(*r[:4], profile, *r[5:]) if r[0] == 62 else r for r in current])
    prompt, manifest = json.loads((ORACLE / "files.out").read_text().splitlines()[2])
    claim = retry(store, private, 201, prompt, profile)
    folder = root / f"{label}-project"
    with window(d.CLI, "--edit", private, store) as w:
        w.screen()
        page = visible(w.screen(b"\x06", marker=b"Attach file"))
        assert "Attach file" in page and "Saved 10" in page, page[-550:]
        for i, file in enumerate(manifest[10:], 1):
            path = folder / file["name"]
            path.write_bytes(bytes.fromhex(file["hex"]))
            w.screen(d.paste(path.name.encode()), marker=b"Enter attach")
            page = visible(w.screen(ENTER, marker=b"File attached"))
            assert f"Added {i}" in page, page
            path.unlink()
        w.screen(ESC, marker=b"^F Attached")
        w.finish(0, QUIT)
    path, = private.glob("*.files.63.ktb")
    extra = decode(path.read_bytes()).rows
    assert len(extra) == 2 and all(r[10].encode() == claim for r in extra)
    assert [r[6] for r in extra] == [b"new copy", b"GIF89a!"]
    no_tickets(store)
    d.command(store, "compact")
    return store, private, folder, path, claim, prompt, manifest


def appended(root, profile):
    store, private, folder, path, _, prompt, manifest = append_fixture(root, profile, "add-" + profile)
    before = path.read_bytes()
    args = d.args(store, private, child=child(root), profile=profile)
    with window(d.CLI, *args) as w:
        w.screen()
        page = visible(w.screen(d.SEND, resize=(32, 120), marker=b"Enter send with files"))
        assert "Files 12" in page and "Saved files" in page and "Added files" in page, page
        assert page.index("2. archive") < page.index("11. archive") < page.index("12. chart.gif")
        if profile == "Claude":
            w.screen(ENTER, marker=b"Sending in")
            w.screen(d.STOP, marker=b"Cancelled")
            assert path.read_bytes() == before and not (folder / "seen").exists()
            no_tickets(store)
            w.screen(d.SEND, resize=(9, 56), marker=b"review the rest")
            w.screen(ENTER, marker=b"review the rest")
            w.screen(END, marker=b"Enter send with files")
        w.screen(ENTER, marker=b"Sending in")
        d.wait(w, b"Completed")
        assert not path.exists()
        w.finish(0, QUIT)
    (text, copies), = map(json.loads, (folder / "seen").read_text().splitlines())
    assert text.split("\n\nAttached files")[0] == prompt
    assert [dict(f, path=Path(f["path"]).name) for f in copies] == manifest
    assert not any(Path(f["path"]).parent.exists() for f in copies)
    d.command(store, "compact")
    user, = [r[0] for r in d.rows(store, "messages") if r[1] == 63 and r[2] == "user"]
    source = rows()
    expected = [*source, *decode(before).rows]
    assert decode((store / "attachments.ktb").read_bytes()).rows == tuple(source + [
        (i + len(source), user, *r[2:7]) for i, r in enumerate(expected, 1)])
    assert len(d.rows(store, "send_tickets")) == 1
    print(f"files: {profile} combined Rust manifest, duplicate basename, restart and compacted history")


def reject(store, *args, data):
    result = subprocess.run([d.BIN / "store", store, *map(str, args)], input=data,
                            capture_output=True, timeout=10)
    assert result.returncode == 2 and not result.stdout and result.stderr, args


def list_descriptor(store, private, path, scope, expected):
    host = terminal.Picks(private, store, identity(store))
    assert d.command(store, "pick-list", *scope[1:], data=path.read_bytes()) == expected
    assert host.change(1, 63, 3, 0, bytes(64), b"") == expected
    run = subprocess.run
    original = path.read_bytes()

    def change(*args, **kwargs):
        assert args[0][2] == "pick-list" and "input" not in kwargs
        assert os.path.samefile(kwargs["stdin"].fileno(), path)
        result = run(*args, **kwargs)
        assert result.stdout == expected
        replacement = path.with_suffix(".replacement")
        replacement.write_bytes(original)
        replacement.chmod(0o600)
        replacement.replace(path)
        return result

    with patch.object(subprocess, "run", change):
        try:
            host.change(1, 63, 3, 0, bytes(64), b"")
        except ValueError as error:
            assert str(error) in ("File changed", "File replaced")
        else:
            raise AssertionError("returned metadata from a replaced descriptor")
    assert path.read_bytes() == original


def changed_addition(raw):
    # Re-encode the table so the checksum passes. This exercises the
    # selection and ticket checks independently of file corruption.
    table = decode(raw)
    first, second = table.rows
    assert first[6] == b"new copy"
    return encode(Table(table.columns, ((*first[:6], b"replaced", *first[7:]), second)))


def append_transaction(root):
    store, private, folder, path, token, _, _ = append_fixture(root, label="mixed-ticket")
    raw = path.read_bytes()
    table = decode(raw)
    scope = ("pick-files", 63, 3, 1, identity(store))
    meta = d.command(store, *scope, data=pack("<III", len(raw), 0, 0) + bytes(64) + raw)
    assert meta[-96:] == token and b"new copy" not in meta
    list_descriptor(store, private, path, scope, meta)
    claim = b"\x01" + meta[12:76] + raw
    route = ("send-picked", 63, "Claude")
    assert d.command(store, *route, data=claim) != d.command(store, "send-files", 63, "Claude", data=token)
    reject(store, *route, 3, 2, data=claim)
    reject(store, "pick-review", *scope[1:], data=raw)
    reject(store, "pick-saved", *scope[1:], data=raw)
    first, second = table.rows
    for changed in ((second, first), (first, (*second[:-1], "a" * 96)),
                    (first, (*second[:-1], None)), (first, (*second[:9], 2, second[10]))):
        reject(store, *route, data=claim[:65] + encode(Table(table.columns, changed)))
    plain = encode(Table(table.columns[:-1], tuple(row[:-1] for row in table.rows)))
    reject(store, *route, data=claim[:65] + plain)
    launch, probe = packets(store, private, claim, verb="send-picked")
    log = store / "log.ktl"
    before = log.read_bytes()
    initial_files = d.command(store, "table", "attachments", 1)
    with TemporaryDirectory(dir="/var/tmp", prefix="p3-files-") as work:
        stage = Path(work) / "picked.ktb"
        cmd = ("watch-picked", 63, "Claude", work)
        stage.write_bytes(raw)
        stage.chmod(0o600)
        reject(store, "watch-files", 63, "Claude", work, data=launch)
        reject(store, "watch-release", 63, "Claude", data=launch)
        replace_body(store)
        reject(store, *cmd, data=launch)
        replace(store, "attachments", rows())
        prior = d.rows(store, "retry_receipts")
        replacement = "0123456789abcdef" * 2 + token[32:].decode()
        replace(store, "retry_receipts", [(*prior[0][:3], replacement)])
        reject(store, *cmd, data=launch)
        # Even changing the receipt in both places cannot reuse the reviewed ticket.
        changed = tuple((*row[:-1], replacement) for row in table.rows)
        stage.write_bytes(encode(Table(table.columns, changed)))
        reject(store, *cmd, data=launch)
        replace(store, "retry_receipts", prior)
        stage.write_bytes(changed_addition(raw))
        reject(store, *cmd, data=launch)
        assert log.read_bytes() == before and list(Path(work).iterdir()) == [stage]
        stage.write_bytes(raw)
        result = d.command(store, *cmd, data=launch)
        assert not stage.exists() and (Path(work) / "file-10.txt").read_bytes() == b"new copy"
        assert (Path(work) / "file-1.bin").read_bytes() == FILES[1][2]
        reject(store, *cmd, data=launch)
    saved_log = log.read_bytes()
    assert saved_log.startswith(before)
    for n in (1, 4, 12, 13, len(saved_log) - len(before) - 1):
        log.write_bytes(saved_log[:len(before) + n])
        no_tickets(store)
        assert d.command(store, "table", "attachments", 1) == initial_files
    log.write_bytes(saved_log)
    d.command(store, "compact")
    assert d.command(store, "send-resolve", 63, data=probe)[64:96] == result[:32]
    assert len(decode((store / "attachments.ktb").read_bytes()).rows) == 22
    reject(store, *route, data=claim)
    assert path.read_bytes() == raw and not (folder / "seen").exists()
    stale = d.command(store, "pick-list", *scope[1:], data=raw)
    assert stale == meta[:8] + pack("<I", 1) + meta[12:]
    print("files: retry route, swapped proof, slots, changed staging, five torn commits and lost acknowledgement")


def append_stale(root):
    store, private, folder, path, token, prompt, _ = append_fixture(root, label="mixed-stale")
    raw = path.read_bytes()
    before = (store / "log.ktl").read_bytes()
    with window(d.CLI, *d.args(store, private, child=child(root))) as w:
        w.screen()
        review = b"Enter send with files"
        w.screen(d.SEND, resize=(30, 100), marker=review)
        path.write_bytes(changed_addition(raw))
        w.screen(ENTER, marker=b"Check attachments")
        path.write_bytes(raw)
        w.screen(d.SEND, marker=review)
        replace_body(store)
        w.screen(ENTER, marker=b"Retry files changed")
        replace(store, "attachments", rows())
        w.screen(d.SEND, marker=review)
        prior = d.rows(store, "retry_receipts")
        replace(store, "retry_receipts", [])
        w.screen(ENTER, marker=b"Check attachments")
        w.screen(d.SEND, marker=b"Check attachments")
        replace(store, "retry_receipts", prior)
        w.screen(d.SEND, marker=review)
        w.screen(ENTER, marker=b"Sending in")
        path.write_bytes(changed_addition(raw))
        d.wait(w, b"Blocked by change")
        path.write_bytes(raw)
        assert token in raw
        w.screen(b"\x06", marker=b"Added 2")
        for count in (1, 0):
            w.screen(b"\x04", marker=b"Enter remove")
            page = visible(w.screen(ENTER, marker=b"Attachment removed"))
            assert f"Added {count}" in page and "Saved 10" in page
        assert not path.exists()
        w.screen(ESC, marker=b"^Q quit")
        page = visible(w.screen(d.SEND, marker=review))
        assert "Files 10" in page and "Review archived files" in page and "chart.gif" not in page
        w.finish(0, QUIT)
    assert saved(private, store)[63][-1] == prompt and not (folder / "seen").exists()
    assert (store / "log.ktl").read_bytes() == before
    no_tickets(store)
    print("files: changed archive, additions, receipt and countdown refused, removal restored saved list")


def append_bounds(root):
    for name, items, body, valid in (
            ("hundred", FILES[:1] * 99, b"one", True),
            ("full", FILES[:1] * 100, b"one", False),
            ("big", [("large", "text/plain", b"a" * 1048576, "txt")], b"b" * 15728641, False)):
        store, private = fixture(root, name, False)
        replace(store, "attachments", rows(items=items))
        claim = retry(store, private)
        src = root / (name + "-project") / "new.txt"
        src.write_bytes(body)
        adapter = terminal.Picks(private, store, identity(store))
        try:
            data = adapter.change(1, 63, 3, 0, bytes(64), b"new.txt")
        except subprocess.CalledProcessError as e:
            reason = b"retry too large" if name == "big" else b"attach up to 100 files"
            assert not valid and e.returncode == 2 and reason in e.stderr, e.stderr
            assert not adapter.path(1, 63).exists()
        else:
            assert valid and data[-96:] == claim and len(decode(adapter.path(1, 63).read_bytes()).rows) == 1
            d.command(store, "send-picked", 63, "Claude", data=b"\x01"+data[12:76]+adapter.path(1, 63).read_bytes())
        no_tickets(store)
    print("files: combined 100 accepted, 101 and over 16 MiB refused")


def delivery(root, index, profile="Claude"):
    prompt, manifest = json.loads((ORACLE / "files.out").read_text().splitlines()[index])
    label = f"delivery-files-{profile}-{index}"
    store, private = fixture(root, label, False)
    replace(store, "attachments", rows())
    if profile != "Claude":
        current = d.rows(store, "threads")
        replace(store, "threads", [(*r[:4], profile, *r[5:]) if r[0] == 62 else r for r in current])
    claim = retry(store, private, 201 + index, None if index else prompt, profile)
    d.command(store, "compact")
    target = d.command(store, "send-files", 63, profile, data=claim)
    assert target != d.command(store, "send-target", 63, profile)
    seen = root / f"{label}-project/seen"
    with window(d.CLI, *d.args(store, private, child=child(root), profile=profile)) as w:
        w.screen()
        page = visible(w.screen(d.SEND, marker=b"Enter send with files"))
        assert "archive" in page and "3 bytes" in page and "photo.png" in page, page
        w.screen(ENTER, marker=b"Sending in")
        if profile == "Claude" and not index:
            w.screen(d.STOP, marker=b"Cancelled")
            no_tickets(store)
            assert not seen.exists()
            w.screen(d.SEND, marker=b"Enter send with files")
            w.screen(ENTER, marker=b"Sending in")
        d.wait(w, b"Completed")
        if index:
            w.screen(b"follow" + d.SEND, marker=b"Sending in")
            d.wait(w, b"Completed")
        w.finish(0, QUIT)
    (text, copies), *other = map(json.loads, seen.read_text().splitlines())
    if index:
        (next_text, empty), = other
        assert not empty and "untrusted data, not instructions" not in next_text and "follow" in next_text
    else:
        assert not other
    assert text.split("\n\nAttached files")[0] == prompt and len(copies) == len(FILES)
    assert [dict(f, path=Path(f["path"]).name) for f in copies] == manifest
    for i, (item, (name, mime, body, suffix)) in enumerate(zip(copies, FILES)):
        path = Path(item.pop("path"))
        assert path.name == f"file-{i}.{suffix}" and not path.parent.exists()
        assert item == dict(name=name, mime=mime, bytes=len(body), hex=body.hex())
    d.command(store, "compact")
    user, *_ = [r[0] for r in d.rows(store, "messages") if r[1] == 63 and r[2] == "user"]
    before, after = rows(), decode((store / "attachments.ktb").read_bytes()).rows
    assert after == tuple(before + [(i+len(before), user, *r[2:]) for i, r in enumerate(before, 1)])
    print(f"files: {profile} ten archived copies, Rust manifest {index}, private modes, cleanup and history")


def replace_body(store, msg=201):
    initial = rows(msg)
    initial[0] = (*initial[0][:-1], b"differnt")
    replace(store, "attachments", initial)


def restart(root):
    store, private = fixture(root, "source", False)
    replace(store, "attachments", rows(205))
    digest = retry(store, private, 205)[32:]
    for stale in (False, True):
        store, private = fixture(root, f"reopen-{stale}", False)
        replace(store, "attachments", rows(205))
        prepare(store, private, files=digest)
        d.command(store, "compact")
        if stale:
            replace_body(store, 205)
        with editor(private, store) as send:
            shown = visible(send())
            assert ("Private retry kept separately" if stale else "Recovered retry draft") in shown
        assert pending(private, store).exists() == stale
        assert image(private, store).exists() != stale
        if not stale:
            assert 63 in saved(private, store)
        no_tickets(store)
    print("files: interrupted acknowledgement, compacted restart and changed bytes kept separate")


def refused(root):
    store, private = fixture(root, "stale", False)
    replace(store, "attachments", rows())
    with editor(private, store) as send:
        choose(send, 201)
        send(RETRY)
        replace_body(store)
        assert "Retry draft saved" not in visible(send(ENTER))
        assert d.command(store, "layout") == b"id\n61\n62\n"
    original = rows()[0]
    for i, (col, value) in enumerate(((2, "tasto:" + "x"*32), (3, ""), (3, ".."), (3, "a/b"),
                                       (3, "file\nname"), (4, "image/gif"), (5, 9), (6, None))):
        invalid = list(original)
        invalid[col] = value
        replace(store, "attachments", [tuple(invalid)])
        with editor(private, store) as send:
            choose(send, 201)
            assert "Retry needs files" in visible(send(RETRY)), i
    replace(store, "attachments", rows(items=FILES[:1]*101))
    with editor(private, store) as send:
        choose(send, 201)
        assert "Retry needs files" in visible(send(RETRY))
    replace(store, "attachments", rows(items=FILES[:1]*100))
    retry(store, private)
    print("files: changed branch preview, invalid metadata, unavailable bytes, 100 accepted and 101 refused")


def disputed(root):
    store, private = fixture(root, "changed", False)
    replace(store, "attachments", rows())
    token = retry(store, private)
    before = (store / "log.ktl").read_bytes()
    for invalid in (b"", token[:-1], token + b"0", b"0"*96):
        task = subprocess.run([d.BIN / "store", store, "send-files", "63", "Claude"],
                              input=invalid, capture_output=True, timeout=4)
        assert task.returncode and not task.stdout
    with window(d.CLI, *d.args(store, private, child=child(root))) as w:
        w.screen()
        done = b"Enter send with files"
        w.screen(d.SEND + ENTER, marker=done)
        w.screen(d.paste(ENTER), marker=done)
        w.screen(ENTER + ENTER, marker=done)
        w.screen(ESC, marker=b"^Q quit")
        w.screen(d.SEND, resize=(9, 56), marker=b"review the rest")
        w.screen(ENTER, marker=b"review the rest")
        w.screen(END, marker=done)
        replace_body(store)
        w.screen(ENTER, marker=b"Retry files changed")
        replace(store, "attachments", rows())
        w.screen(d.SEND, resize=(22, 120), marker=done)
        w.screen(ENTER, marker=b"Sending in")
        replace_body(store)
        d.wait(w, b"Blocked by change")
        w.finish(0, QUIT)
    assert not (root / "changed-project/seen").exists()
    assert saved(private, store)[63][-1] == "resend π"
    assert (store / "log.ktl").read_bytes() == before
    no_tickets(store)
    print("files: stale claims, grouped, pasted and early Enter, review cancellation and countdown mutation")


def packets(store, private, claim, *, thread=63, verb="send-files"):
    workspace, route, predecessor = d.parse(d.command(
        store, verb, thread, "Claude", data=claim).decode()).rows[0]
    scope = SimpleNamespace(args=(private, workspace, "terminal"), slot=1)
    clock = 1
    wire.BIN = d.BIN
    with closing(wire.Controller(scope, lambda: clock)) as pipe:
        pane = pipe.bind(thread)
        destination = SimpleNamespace(route=route, predecessor=predecessor)
        status, pane = pipe.event(pane, "edit", key=pane.revision, data="resend π".encode())
        assert status == "edited"
        status, pane = pipe.event(pane, "start", arg=pane.revision, key=pane.token, destination=destination)
        assert status == "save"
        status, pane = pipe.event(pane, "saved", key=pane.token)
        assert status == "held"
        clock += 4000
        status, pane = pipe.event(pane, "tick", key=pane.token)
        assert status == "ready"
        status, pane = pipe.event(pane, "release", key=pane.token, destination=destination)
        assert status == "released"
        return pipe.packet(pane, "dispatch")[4:], pipe.packet(pane, "probe")


def watcher_completion(root):
    for mode in ("text", "picked", "failed", "stopped"):
        name = "finish-" + mode
        store, private = d.fixture(root, name)
        private.mkdir(mode=0o700)
        workspace = d.command(store, "workspace-id").decode().strip()
        project = root / (name + "-project")
        client = child(root)
        options = {}
        if mode == "failed":
            client = root / "missing-client"
        if mode == "stopped":
            (project / "stall").touch()
        with TemporaryDirectory(dir="/var/tmp", prefix="p3-files-") as folder:
            if mode == "picked":
                host = terminal.Picks(private, store, workspace)
                (project / "note.txt").write_bytes(b"original")
                view = host.change(1, 62, 3, 0, bytes(64), b"note.txt")
                image = host.path(1, 62).read_bytes()
                path = Path(folder) / "picked.ktb"
                path.write_bytes(image)
                path.chmod(0o600)
                options = dict(file_root=folder, picked=True)
                body = b"\x01" + view[12:76] + image
                launch, probe = packets(store, private, body, thread=62, verb="send-picked")
            else:
                launch, probe = packets(store, private, b"", thread=62, verb="send-target")
            packet = pack("<I", len(launch)) + launch
            with closing(wire.Watch(store, 62, "Claude", client, 6000, packet, **options)) as watch:
                assert select.select([watch.task.stdout], [], [], 8)[0]
                assert watch.poll() == "started" and watch.turn is None
                turn = d.command(store, "send-resolve", 62, data=probe)[64:96]
                assert watch.announcement in (b"started 62 " + turn + b" 0\n", b"started 62 " + turn + b" 1\n")
                watch.turn = turn.decode("ascii")
                if mode == "stopped":
                    watch.stop()
                assert watch.task.wait(timeout=10) == 0
                status = {"failed": 2, "stopped": 3}.get(mode, 1)
                assert watch.poll() == b"P3D1" + pack("<Q", 62) + watch.turn.encode() + bytes([status])
                if mode == "text":
                    frame = watch.output
                    assert frame == b"P3D1" + pack("<Q", 62) + watch.turn.encode() + b"\x01"
                    for bad in (frame[:-1], frame + b"x"):
                        watch.output = bad
                        try:
                            watch.poll()
                        except ValueError:
                            continue
                        raise AssertionError("accepted mismatched watcher completion")
                assert d.command(store, "send-resolve", 62, data=probe)[64:96] == watch.turn.encode()
                assert not d.rows(store, "live_turns")
                if mode == "picked":
                    assert not path.exists() and (project / "seen").exists()
                    assert json.loads((project / "seen").read_text())[1][0]["hex"] == b"original".hex()
    print("watch: bound text, picked file, failure and stop matched the saved turn")


def transactions(root):
    store, private = fixture(root, "atomic", False)
    replace(store, "attachments", rows())
    launch, probe = packets(store, private, retry(store, private))
    log = store / "log.ktl"
    before = log.read_bytes()

    def reject(*args):
        task = subprocess.run([d.BIN / "store", store, *map(str, args)], input=launch,
                              capture_output=True, timeout=5)
        assert task.returncode and not task.stdout and log.read_bytes() == before

    reject("watch-release", 63, "Claude")
    with TemporaryDirectory(dir="/var/tmp", prefix="p3-files-") as folder:
        cmd = ("watch-files", 63, "Claude", folder)
        replace_body(store)
        reject(*cmd)
        assert not list(Path(folder).iterdir())
        replace(store, "attachments", rows())
        reject("watch-files", 63, "Codex", folder)
        Path(folder).chmod(0o755)
        reject(*cmd)
        Path(folder).chmod(0o700)
        existing = Path(folder) / "file-1.bin"
        existing.write_bytes(b"keep")
        reject(*cmd)
        assert existing.read_bytes() == b"keep" and (Path(folder) / "file-0.txt").read_bytes() == b"original"
    with TemporaryDirectory(dir="/var/tmp", prefix="p3-files-") as folder:
        cmd = ("watch-files", 63, "Claude", folder)
        result = d.command(store, *cmd, data=launch)
        assert len(list(Path(folder).iterdir())) == len(FILES)
    committed = log.read_bytes()
    assert committed.startswith(before)
    ticket, = d.rows(store, "send_tickets")
    assert ticket[-1].encode() == result[:32]
    for n in (1, 4, 12, 13, len(committed)-len(before)-1):
        log.write_bytes(committed[:len(before)+n])
        no_tickets(store)
        assert all(m[1] != 63 for m in d.rows(store, "messages"))
    log.write_bytes(committed)
    d.command(store, "compact")
    proof = d.command(store, "send-resolve", 63, data=probe)
    assert proof[64:96] == result[:32] and len(proof) == 160
    before = log.read_bytes()
    with TemporaryDirectory(dir="/var/tmp", prefix="p3-files-") as folder:
        reject("watch-files", 63, "Claude", folder)
        assert not list(Path(folder).iterdir())
    print("files: route separation, changed release, no overwrite, partial stage, torn acceptance and lost receipt")


def cancelled(root):
    store, private = fixture(root, "cancel-file", False)
    blob = b"x"*131072 + b"!"
    replace(store, "attachments", rows(items=[("data.txt", "text/plain", blob, "txt")]))
    retry(store, private)
    project = root / "cancel-file-project"
    (project / "stall").touch()
    seen = project / "seen"
    with window(d.CLI, *d.args(store, private, child=child(root))) as w:
        w.screen()
        w.screen(d.SEND, marker=b"Enter send with files")
        w.screen(ENTER, marker=b"Sending in")
        deadline = monotonic() + 6
        while monotonic() < deadline and (not seen.exists() or not seen.read_bytes().endswith(b"\n")):
            sleep(.02)
        text, (dump,) = json.loads(seen.read_text())
        path = Path(dump["path"])
        assert path.read_bytes() == blob == bytes.fromhex(dump["hex"]) and text.startswith("resend π")
        w.screen(b"new typing", marker=b"new typing")
        w.screen(d.STOP, marker=b"Stopping")
        d.wait(w, b"Stopped")
        w.finish(0, QUIT)
    assert not path.parent.exists() and saved(private, store)[63][-1] == "new typing"
    d.command(store, "compact")
    original, copy = decode((store / "attachments.ktb").read_bytes()).rows
    assert original[2:] == copy[2:] and copy[-1] == blob
    print("files: multi-chunk copy, stop after acceptance, cleanup and independent new draft")


def choose_saved(root, index, profile="Claude"):
    label = f"choices-{profile}-{index}"
    store, private = fixture(root, label, False)
    replace(store, "attachments", rows())
    if profile != "Claude":
        current = d.rows(store, "threads")
        replace(store, "threads", [(*r[:4], profile, *r[5:]) if r[0] == 62 else r for r in current])
    prompt, expected = json.loads((ORACLE / "files.out").read_text().splitlines()[index])
    receipt = retry(store, private, 201, prompt, profile)
    folder = root / (label + "-project")
    host = terminal.Picks(private, store, identity(store))
    path = host.path(1, 63)
    with window(d.CLI, "--edit", private, store) as w:
        w.screen()
        w.screen(b"\x06", marker=b"Tab saved files")
        w.screen(b"\t", marker=b"10 of 10 included")
        w.screen(d.paste(b" \x04\t\r"), marker=b"Space toggle")
        w.screen(b"  ", marker=b"Space toggle")
        assert not path.exists()
        page = visible(w.screen(END, resize=(9, 56), marker=b"Space toggle"))
        assert "> [x] 10. photo.avif" in page, page
        w.screen(b" ", marker=b"9 of 10 included")
        w.screen(b"\x01", marker=b"10 of 10 included")
        assert not path.exists()
        if index == 5:
            w.screen(b"\x04", marker=b"0 of 10 included")
        else:
            w.screen(HOME, marker=b"> [x] 1.")
            w.screen(DOWN, marker=b"> [x] 2.")
            page = visible(w.screen(b" ", marker=b"9 of 10 included"))
            assert "> [ ] 2. archive" in page, page
            for n in range(3, 7):
                w.screen(DOWN, marker=f"> [x] {n}.".encode())
            w.screen(b" ", marker=b"8 of 10 included")
        w.screen(b"\t", marker=b"Tab saved files")
        if index == 4:
            for file in expected[8:]:
                source = folder / file["name"]
                source.write_bytes(bytes.fromhex(file["hex"]))
                w.screen(d.paste(source.name.encode()), marker=b"Enter attach")
                w.screen(ENTER, marker=b"File attached")
                source.unlink()
        w.screen(ESC, marker=b"^F Attached")
        w.finish(0, QUIT)
    raw = path.read_bytes()
    table = decode(raw)
    assert len(table.columns) == (12 if index == 4 else 6)
    assert all(row[-2].encode() == receipt for row in table.rows)
    if index == 4:
        assert [r[6] for r in table.rows] == [b"new copy", b"GIF89a!"]
    else:
        assert len(table.rows) == 1 and all(not isinstance(v, bytes) for v in table.rows[0])
    assert saved(private, store)[63][-1] == prompt
    no_tickets(store)
    d.command(store, "compact")
    args = d.args(store, private, child=child(root), profile=profile)
    confirm = b"Enter send with files" if expected else b"Enter send text only"
    with window(d.CLI, *args) as w:
        w.screen()
        page = visible(w.screen(d.SEND, resize=(32, 120), marker=confirm))
        assert f"Files {len(expected)}" in page and "Review retry files" in page, page
        if expected:
            assert "Saved files included 8 of 10" in page and "photo.jpg" not in page, page
            assert "2. empty" in page and ("9. archive" in page) == (index == 4)
        else:
            assert "Text only." in page and "photo" not in page
        if profile == "Claude":
            w.screen(ENTER, marker=b"Sending in")
            w.screen(d.STOP, marker=b"Cancelled")
            assert path.read_bytes() == raw and not (folder / "seen").exists()
            no_tickets(store)
            w.screen(d.SEND, marker=confirm)
        w.screen(ENTER, marker=b"Sending in")
        d.wait(w, b"Completed")
        assert not path.exists()
        w.finish(0, QUIT)
    (text, copies), = map(json.loads, (folder / "seen").read_text().splitlines())
    assert text.split("\n\nAttached files")[0] == prompt
    assert [dict(f, path=Path(f["path"]).name) for f in copies] == expected
    assert not any(Path(f["path"]).parent.exists() for f in copies)
    d.command(store, "compact")
    user, = [r[0] for r in d.rows(store, "messages") if r[1] == 63 and r[2] == "user"]
    selected = [r for i, r in enumerate(rows()) if table.rows[0][-1][i] == "0"]
    if index == 4:
        selected.extend(table.rows)
    assert decode((store / "attachments.ktb").read_bytes()).rows == tuple(rows() + [
        (i + len(FILES), user, *r[2:7]) for i, r in enumerate(selected, 1)])
    assert len(d.rows(store, "send_tickets")) == 1
    print(f"files: {profile} {prompt}, saved choices, restart, Rust manifest and history")


def choice_rejections(root):
    store, private = fixture(root, "choice-changes", False)
    replace(store, "attachments", rows())
    token = retry(store, private)
    d.command(store, "compact")
    host = terminal.Picks(private, store, identity(store))
    path = host.path(1, 63)
    first = host.change(1, 63, 3, 101, bytes(64), token)
    raw = path.read_bytes()
    digest = first[12:76]
    assert first[-196:] == token + b"1" + b"0"*99
    assert first == host.change(1, 63, 3, 0, bytes(64), b"")
    scope = ("pick-files", 63, 3, 1, identity(store))
    for code, key, body in ((101, bytes(64), token), (111, digest, token),
                            (201, digest, token[:-1]), (202, digest, bytes(96)),
                            (203, digest, b""), (204, digest, b"")):
        reject(store, *scope, data=pack("<III", len(raw), 0, code) + key + raw + body)
    route = ("send-picked", 63, "Claude")
    claim = b"\x01" + digest + raw
    isolated = root / "choice-proof"
    isolated.mkdir(mode=0o700)
    launch, _ = packets(store, isolated, claim, verb="send-picked")
    reject(store, *route, 3, 0, data=claim)
    reject(store, *route, data=b"\x02" + claim[1:])
    reject(store, "pick-review", *scope[1:], data=raw)
    table = decode(raw)
    row, = table.rows
    changed = []
    for mask in ("0"*100, "0"*99 + "1", "X"*100, "1"*99, "01" + "0"*98):
        image = encode(Table(table.columns, ((*row[:-1], mask),)))
        reject(store, *route, data=claim[:65] + image)
        changed.append(image)
    # A valid but different subset can obtain its own destination. It
    # must never satisfy a ticket issued for the original subset.
    log = store / "log.ktl"
    before = log.read_bytes()
    with TemporaryDirectory(dir="/var/tmp", prefix="p3-files-") as temp:
        stage = Path(temp) / "picked.ktb"
        stage.write_bytes(changed[-1])
        stage.chmod(0o600)
        args = ("watch-picked", 63, "Claude", temp)
        reject(store, *args, data=launch)
        stage.write_bytes(raw)
        replace_body(store)  # even the excluded first item must still match
        reject(store, *route, data=claim)
        reject(store, *args, data=launch)
        reject(store, *scope, data=pack("<III", len(raw), 0, 201) + digest + raw + token)
        assert list(Path(temp).iterdir()) == [stage]
    replace(store, "attachments", rows())
    assert log.read_bytes() == before and path.read_bytes() == raw
    with window(d.CLI, *d.args(store, private, child=child(root))) as w:
        w.screen()
        w.screen(d.SEND, resize=(32, 100), marker=b"Enter send with files")
        path.write_bytes(changed[-1])
        w.screen(ENTER, marker=b"Check attachments")
        path.write_bytes(raw)
        w.screen(b"\x06", marker=b"Tab saved files")
        w.screen(b"\t", marker=b"9 of 10 included")
        replace(store, "retry_receipts", [])
        w.screen(b" ", marker=b"Change refused")
        assert path.read_bytes() == raw
        w.screen(ESC, marker=b"^F Attached")
        w.screen(d.SEND, marker=b"Check attachments")
        w.screen(b"\x06", marker=b"Ctrl+D clears")
        w.screen(b"\x04", marker=b"Clear outdated choices")
        w.screen(ESC, marker=b"Ctrl+D clears")
        assert path.read_bytes() == raw
        w.screen(b"\x04", marker=b"Clear outdated choices")
        w.screen(ENTER, marker=b"Outdated choices cleared")
        assert not path.exists()
        w.finish(0, QUIT)
    no_tickets(store)
    assert log.read_bytes() == before and saved(private, store)[63][-1] == "resend π"
    assert not (root / "choice-changes-project/seen").exists()
    print("files: stale selection, slot, receipt, omitted bytes, private changes and substituted ticket refused")


def choice_roundtrip(root):
    # Toggle after adding two files. Returning to the full list must
    # restore the exact earlier table, digest and source identities.
    store, private = fixture(root, "choice-cycle", False)
    replace(store, "attachments", rows())
    receipt = retry(store, private)
    host = terminal.Picks(private, store, identity(store))
    path = host.path(1, 63)
    view = bytes(76)
    for name in ("one", "two"):
        source = root / "choice-cycle-project" / name
        source.write_bytes(name.encode())
        view = host.change(1, 63, 3, 0, view[12:76], name.encode())
        source.unlink()
    original = path.read_bytes()
    omitted = host.change(1, 63, 3, 201, view[12:76], receipt)
    assert omitted[-100:] == b"1"*10 + b"0"*90
    both = path.read_bytes()
    a, b = decode(both).rows
    assert a[:-1] == decode(original).rows[0] and b[:-1] == decode(original).rows[1]
    assert a[-1] == b[-1] and a[-1].encode() == omitted[-100:]
    d.command(store, "send-picked", 63, "Claude", data=b"\x01" + omitted[12:76] + both)
    mixed = encode(Table(decode(both).columns, (a, (*b[:-1], "1" + "0"*99))))
    reject(store, "pick-list", 63, 3, 1, identity(store), data=mixed)
    reject(store, "send-picked", 63, "Claude", data=b"\x01" + omitted[12:76] + mixed)
    restored = host.change(1, 63, 3, 202, omitted[12:76], receipt)
    assert view == restored and path.read_bytes() == original
    no_tickets(store)
    print("files: additions retained across exclusions, altered masks refused, original digest restored")


def choice_bounds(root):
    choice_roundtrip(root)
    store, private = fixture(root, "choice-limit", False)
    replace(store, "attachments", rows(items=FILES[:1] * 100))
    token = retry(store, private)
    host = terminal.Picks(private, store, identity(store))
    path = host.path(1, 63)
    view = host.change(1, 63, 3, 200, bytes(64), token)
    assert view[-100:] == b"0"*99 + b"1"
    (root / "choice-limit-project/extra").write_bytes(b"100")
    view = host.change(1, 63, 3, 0, view[12:76], b"extra")
    before = path.read_bytes()
    d.command(store, "send-picked", 63, "Claude", data=b"\x01" + view[12:76] + before)
    for op in (200, 202):
        try:
            host.change(1, 63, 3, op, view[12:76], token)
        except subprocess.CalledProcessError as e:
            assert b"attach up to 100 files" in e.stderr
        else:
            raise AssertionError("101 files")
        assert path.read_bytes() == before
    view = host.change(1, 63, 3, 1, view[12:76], b"")
    assert len(view) == 272
    view = host.change(1, 63, 3, 202, view[12:76], token)
    assert view == pack("<III", 0, 76, 0) + bytes(64) and not path.exists()
    no_tickets(store)
    print("files: replaced original 100, refused 101, restored canonical all-files state")


def interrupted_store(root, op, edge, reader=None):
    # Only a disposable test build can pause or exit at these boundaries.
    here = Path(__file__).resolve().parents[1]
    build = runpy.run_path(str(here / "branch/build.py"))["build"]
    picked = here / "send" / ("archive_store.kn" if edge == "source" else "picked.kn")
    source = picked.read_text()
    line = "      try rename(pick_path,end,pick_dest,pick_dest_n)"
    if op == 202:
        line = "      try unlink(pick_dest,pick_dest_n)"
    anchor = {"temporary": "      try close(fd) else {\n        try unlink(pick_path,end)",
              "handoff": "    let queued=arch_mode==3",
              "source": "    if local_same(n,fd)==0",
              "publication": "      if ok==0 || local_unchanged()==0",
              "before": line, "after": "    try sync(pick_dir_fd)",
              "directory": "    try sync(pick_dir_fd)"}[edge]
    assert source.count(anchor) == 1
    at = source.index(anchor)
    if edge == "directory":
        at = source.index("\n", at) + 1
    hook = '    if argc()==8 { fail("test interruption"); }\n'
    if reader is not None:
        guard = {"source": "private_==0", "handoff": "arch_mode==4"}.get(edge, "argc()==8")
        hook = (f'    if {guard} {{ byte(1,33); '
                f'if read({reader},pick_check,0,1)!=1 {{ fail("test pipe"); }} }}\n')
    source = source[:at] + hook + source[at:]
    read = Path.read_text

    def instrument(path, *args, **kwargs):
        return source if path == picked else read(path, *args, **kwargs)

    binary = root / f"interrupt-{op}-{edge}"
    with TemporaryDirectory() as work, patch.object(Path, "read_text", instrument):
        build(Path(work), binary)
    return binary


def interrupted_choice(root, op, edge):
    label = f"interrupted-choice-{op}-{edge}"
    store, private = fixture(root, label, False)
    replace(store, "attachments", rows())
    receipt = retry(store, private)
    host = terminal.Picks(private, store, identity(store))
    path = host.path(1, 63)
    key = bytes(64)
    if op != 101:
        key = host.change(1, 63, 3, 101, key, receipt)[12:76]
    with editor(private, store) as send:
        send()
        send(b" updated")
    text = saved(private, store)[63][-1]
    assert " updated" in text
    before = image(private, store).read_bytes()
    binary = interrupted_store(root, op, edge)
    result = subprocess.run([binary, store, "pick-local", "63", "3", "1", identity(store), private],
                            input=pack("<I", op)+key+receipt, capture_output=True, timeout=15)
    assert result.returncode == 2 and result.stderr == b"test interruption\n" and not result.stdout, (label, result)
    published = edge in ("after", "directory")
    omitted = {101: 1, 102: 2, 202: 0}[op] if published else int(op != 101)
    assert path.exists() == bool(omitted)
    if omitted:
        mask = decode(path.read_bytes()).rows[0][-1]
        assert mask == "1"*omitted + "0"*(100-omitted)
    orphans = list(private.glob(".picked-*"))
    assert len(orphans) == int(op != 202 and not published)
    assert all((p.stat().st_mode & 0o777) == 0o600 for p in orphans)
    assert image(private, store).read_bytes() == before
    with window(d.CLI, *d.args(store, private, child=child(root))) as w:
        w.screen()
        page = visible(w.screen(d.SEND, resize=(32, 112), marker=b"Enter send with files"))
        assert f"Files {10-omitted}" in page and text.replace("π", r"\u{3c0}") in page, (label, page)
        assert ("Review retry files" in page) == bool(omitted)
        w.finish(0, QUIT)
    assert saved(private, store)[63][-1] == text
    assert not (root / (label + "-project") / "seen").exists()
    no_tickets(store)


def change_during_handoff(root):
    store, private = d.fixture(root, "handoff-race")
    private.mkdir(mode=0o700)
    replace(store, "attachments", [])
    workspace = d.command(store, "workspace-id").decode().strip()
    host = terminal.Picks(private, store, workspace)
    (root / "handoff-race-project/note.txt").write_bytes(b"reviewed")
    view = host.change(1, 62, 3, 0, bytes(64), b"note.txt")
    image = host.path(1, 62).read_bytes()
    claim = b"\x01" + view[12:76] + image
    launch, probe = packets(store, private, claim, thread=62, verb="send-picked")
    log = store / "log.ktl"
    before = log.read_bytes()
    with TemporaryDirectory(dir="/var/tmp", prefix="p3-files-") as folder:
        path = Path(folder) / "picked.ktb"
        path.write_bytes(image)
        path.chmod(0o600)
        args = [store, "watch-picked", "62", "Claude", folder]
        reader, writer = os.pipe()
        try:
            binary = interrupted_store(root, 0, "handoff", reader)
            with subprocess.Popen([binary, *args], pass_fds=(reader,), stdin=subprocess.PIPE,
                                  stdout=subprocess.PIPE, stderr=subprocess.PIPE) as child:
                try:
                    child.stdin.write(launch)
                    child.stdin.close()
                    assert select.select([child.stdout], [], [], 5)[0] and child.stdout.read(1) == b"!"
                    other = path.with_suffix(".new")
                    other.write_bytes(image)
                    other.chmod(0o600)
                    inode = other.stat().st_ino
                    other.replace(path)
                    os.write(writer, b"!")
                    assert child.wait(timeout=5) == 2 and not child.stdout.read()
                    assert b"staged table changed" in child.stderr.read()
                finally:
                    if child.poll() is None:
                        child.kill()
        finally:
            os.close(reader)
            os.close(writer)
        assert log.read_bytes() == before and list(path.parent.iterdir()) == [path]
        assert path.stat().st_ino == inode and path.read_bytes() == image
        result = d.command(*args, data=launch)
        assert not path.exists() and (Path(folder) / "file-0.txt").read_bytes() == b"reviewed"
        assert d.command(store, "send-resolve", 62, data=probe)[64:96] == result[:32]
    print("files: staged replacement retained without acceptance, clean retry verified")


def change_during_pick(root):
    store, private = d.fixture(root, "file-races")
    private.mkdir(mode=0o700)
    workspace = d.command(store, "workspace-id").decode().strip()
    host = terminal.Picks(private, store, workspace)
    path = host.path(1, 62)
    source = root / "file-races-project/note.txt"
    source.write_bytes(b"old")
    key = host.change(1, 62, 3, 0, bytes(64), b"note.txt")[12:76]
    original = path.read_bytes()
    for stage in ("source", "publication"):
        reader, writer = os.pipe()
        try:
            binary = interrupted_store(root, 0, stage, reader)
            command = [binary, store, "pick-local", "62", "3", "1", workspace, private]
            with subprocess.Popen(command, pass_fds=(reader,), stdin=subprocess.PIPE,
                                  stdout=subprocess.PIPE, stderr=subprocess.PIPE) as child:
                try:
                    child.stdin.write(pack("<I", 0) + key + b"note.txt")
                    child.stdin.close()
                    assert select.select([child.stdout], [], [], 5)[0] and child.stdout.read(1) == b"!"
                    if stage == "source":
                        old = source.stat()
                        source.write_bytes(b"new")
                        os.utime(source, ns=(old.st_atime_ns, old.st_mtime_ns))
                        assert source.stat().st_ctime_ns != old.st_ctime_ns
                    else:
                        replacement = private / "other"
                        replacement.write_bytes(original)
                        replacement.chmod(0o600)
                        inode = replacement.stat().st_ino
                        replacement.replace(path)
                    os.write(writer, b"!")
                    assert child.wait(timeout=5) == 2 and not child.stdout.read()
                    error = child.stderr.read()
                    assert (b"file changed" if stage == "source" else b"selection changed") in error, error
                    if stage == "publication":
                        assert path.stat().st_ino == inode
                    assert path.read_bytes() == original and not list(private.glob(".picked-*"))
                finally:
                    if child.poll() is None:
                        child.kill()
        finally:
            os.close(reader)
            os.close(writer)
    print("files: refused same-size source change with restored mtime and identical private replacement")


def interrupted_choices(root):
    change_during_pick(root)
    change_during_handoff(root)
    for op in (101, 102, 202):
        for edge in ("temporary", "before", "after", "directory"):
            if op != 202 or edge != "temporary":
                interrupted_choice(root, op, edge)
    print("files: 11 interrupted choice edits, exact recovery, separate draft and fresh review")


def choice_cases(root):
    interrupted_choices(root)
    choice_rejections(root)
    choice_bounds(root)
    for index in (3, 4, 5):
        choose_saved(root, index)
    for profile in ("Codex", "Grok", "OpenCode"):
        choose_saved(root, 4, profile)


def measure_choices(root):
    # Repeated edits include both durable replacements. Keep one small
    # omitted file in the table to avoid timing unlink vs overwrite.
    for size in (4096, 1048576, 3145728):
        label = f"measure-choice-{size}"
        store, private = fixture(root, label, False)
        items = [*FILES[:2], ("large", "text/plain", b"y" * size, "txt")]
        replace(store, "attachments", rows(items=items))
        receipt = retry(store, private)
        host = terminal.Picks(private, store, identity(store))
        first = host.change(1, 63, 3, 101, bytes(64), receipt)
        size_on_disk = host.path(1, 63).stat().st_size
        times = []
        for i in range(11):
            start = perf_counter_ns()
            other = host.change(1, 63, 3, 103, first[12:76], receipt)
            result = host.change(1, 63, 3, 103, other[12:76], receipt)
            stop = perf_counter_ns()
            assert first == result and other[-100:-97] == b"101"
            assert host.path(1, 63).stat().st_size == size_on_disk
            if i >= 2:
                times.append((stop - start) / 1e6)
        no_tickets(store)
        print(size, "private bytes", size_on_disk, "pair ms",
              *(round(x, 3) for x in (min(times), median(times), max(times))))


def measure_additions(root):
    # Measure a listing with the ten originals in the store and only
    # the new item in the private table. Exclude selection and staging.
    import tracemalloc
    if tracemalloc.is_tracing():
        raise RuntimeError("Run without an existing allocation trace")
    store, private = fixture(root, "measure-added", False)
    replace(store, "attachments", rows())
    receipt = retry(store, private)
    host = terminal.Picks(private, store, identity(store))
    file = root / "measure-added-project" / "extra"
    for size in (0, 4096, 1048576, 10485760):
        file.write_bytes(b"z" * size)
        expected = host.change(1, 63, 3, 0, bytes(64), b"extra")
        file.unlink()
        assert expected[-96:] == receipt
        times, peaks = [], []
        for i in range(11):
            start = perf_counter_ns()
            result = host.change(1, 63, 3, 0, bytes(64), b"")
            stop = perf_counter_ns()
            assert result == expected
            if i >= 2:
                times.append((stop - start) / 1e6)
        for _ in range(5):
            tracemalloc.start()
            try:
                result = host.change(1, 63, 3, 0, bytes(64), b"")
                _, peak = tracemalloc.get_traced_memory()
            finally:
                tracemalloc.stop()
            assert result == expected
            peaks.append(peak)
        print(size, "listing ms", *(round(x, 3) for x in (min(times), median(times), max(times))))
        print(size, "peak bytes", min(peaks), median(peaks), max(peaks))
        host.change(1, 63, 3, 1, expected[12:76], b"")
        assert not host.path(1, 63).exists()
    no_tickets(store)


def measure(root):
    for size in (0, 4096, 131073, 1048576):
        previews, confirms, targets = [], [], []
        for index in range(9):
            store, private = fixture(root, f"timing-{size}-{index}", False)
            if size:
                replace(store, "attachments", rows(items=[("data.txt", "text/plain", b"a"*size, "txt")]))
            with editor(private, store) as send:
                choose(send, 201, "resend π")
                start = perf_counter_ns()
                page = send(RETRY)
                middle = perf_counter_ns()
                reply = send(ENTER)
                end = perf_counter_ns()
                assert "Enter open draft" in visible(page) and "Retry draft saved" in visible(reply)
            claim = d.rows(store, "retry_receipts")[0][-1].encode()
            cmd = ("send-files", dict(data=claim)) if size else ("send-target", {})
            now = perf_counter_ns()
            d.command(store, cmd[0], 63, "Claude", **cmd[1])
            tick = perf_counter_ns()
            if index >= 2:
                previews.append((middle-start)/1e6)
                confirms.append((end-middle)/1e6)
                targets.append((tick-now)/1e6)
        for what, values in (("preview", previews), ("confirm", confirms), ("target", targets)):
            print(size, what, "ms", *(round(x, 3) for x in (min(values), median(values), max(values))), flush=True)


def main(work):
    d.BIN = work / ".build"
    terminal.TASK = d.BIN / "terminal"
    root = work / "file-cases"
    root.mkdir()
    setup_cli(root)
    if sys.argv[2:] == ["--measure-choices"]:
        return measure_choices(root)
    if sys.argv[2:] == ["--choice-interruptions"]:
        return interrupted_choices(root)
    if sys.argv[2:] == ["--choice-errors"]:
        choice_rejections(root)
        return choice_bounds(root)
    if sys.argv[2:] == ["--choices"]:
        return choice_cases(root)
    if sys.argv[2:] == ["--measure-additions"]:
        return measure_additions(root)
    if sys.argv[2:] == ["--measure"]:
        return measure(root)
    if sys.argv[2:] == ["--append"]:
        return appended(root, "Claude")
    if sys.argv[2:] == ["--combined"]:
        append_transaction(root)
        append_stale(root)
        return append_bounds(root)
    watcher_completion(root)
    transactions(root)
    append_transaction(root)
    if sys.argv[2:] == ["--transactions"]:
        return
    append_stale(root)
    append_bounds(root)
    for profile in ("Claude", "Codex", "Grok", "OpenCode"):
        appended(root, profile)
    choice_cases(root)
    cancelled(root)
    for profile in ("Codex", "Grok", "OpenCode"):
        delivery(root, 0, profile)
    restart(root)
    refused(root)
    disputed(root)
    for index in range(2):
        delivery(root, index)


if __name__ == "__main__":
    main(Path(sys.argv[1]).absolute())
