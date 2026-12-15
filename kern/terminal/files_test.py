"""Replay archived retry manifests through the real branch, ticket and watcher."""
from contextlib import closing
from pathlib import Path
from statistics import median
from tempfile import TemporaryDirectory
from time import monotonic, perf_counter_ns, sleep
from types import SimpleNamespace
import json
import subprocess
import sys

import delivery_test as d
from catalog_test import visible
from compare import END, ORACLE, QUIT
from forms.storage import decode
from editor_test import editor, image, saved, terminal
from fork_test import RETRY, choose, fixture
from launch_test import ENTER, ESC, replace
from retry_test import pending, prepare
from providers_test import no_tickets, setup_cli
from pty_test import window
from transport import wire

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
        handles = pipe.handles(pane, SimpleNamespace(route=route, predecessor=predecessor))
        status, pane = pipe.event(pane, "edit", key=pane.revision, data="resend π".encode())
        assert status == "edited"
        status, pane = pipe.event(pane, "start", arg=pane.revision, key=pane.token, **handles)
        assert status == "save"
        status, pane = pipe.event(pane, "saved", key=pane.token)
        assert status == "held"
        clock += 4000
        status, pane = pipe.event(pane, "tick", key=pane.token)
        assert status == "ready"
        status, pane = pipe.event(pane, "release", key=pane.token, **handles)
        assert status == "released"
        return pipe.packet(pane, "dispatch")[4:], pipe.packet(pane, "probe")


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
    if sys.argv[2:] == ["--measure"]:
        return measure(root)
    transactions(root)
    if sys.argv[2:] == ["--transactions"]:
        return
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
