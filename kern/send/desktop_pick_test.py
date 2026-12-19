"""Send picked files through the real desktop ticket and a local Metal echo."""
from contextlib import closing
from pathlib import Path
from struct import pack, unpack_from
from tempfile import TemporaryDirectory
from types import SimpleNamespace
import os
import re
import subprocess
import sys

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "desktop"))
import delivery_wire as wire
from delivery_test import workspace

BIN = Path(sys.argv[1]).resolve()
wire.BIN = BIN


def command(db, *args, data=b"", refuse=False):
    p = subprocess.run([BIN/"store", db, *map(str, args)], input=data,
                       capture_output=True, timeout=15)
    if refuse:
        assert p.returncode == 2 and p.stderr and not p.stdout, (args, p)
    else:
        assert p.returncode == 0 and not p.stderr, (args, p)
    return p.stdout


def packets(private, identity, route, mode="desktop"):
    scope = SimpleNamespace(args=(private, identity, mode), slot=1)
    now = 1
    target = SimpleNamespace(route=route[1:65].decode(), predecessor=None)
    with closing(wire.Controller(scope, lambda: now)) as pipe:
        pane = pipe.bind(61)
        status, pane = pipe.event(pane, "edit", key=pane.revision, data=b"review")
        assert status == "edited"
        status, pane = pipe.event(pane, "start", arg=pane.revision, key=pane.token, destination=target)
        assert status == "save"
        status, pane = pipe.event(pane, "saved", key=pane.token)
        assert status == "held"
        now += 4000
        status, pane = pipe.event(pane, "tick", key=pane.token)
        assert status == "ready"
        status, pane = pipe.event(pane, "release", key=pane.token, destination=target)
        assert status == "released"
        return pipe.packet(pane, "dispatch"), pipe.packet(pane, "probe")


def metadata(raw):
    count, size, stale = unpack_from("<III", raw)
    assert len(raw) == size and not stale
    rows = []
    p = 76
    for _ in range(count):
        n, m, b = unpack_from("<III", raw, p)
        p += 12
        rows.append((raw[p:p+n], raw[p+n:p+n+m], b))
        p += n + m
    assert p == size
    return rows


def check(root):
    db = workspace(root, "db", save=lambda scene, *a: command(scene.directory, *a)).directory
    private = root/"drafts"
    private.mkdir(mode=0o700)
    identity = command(db, "workspace-id").decode().strip()
    scope = (61, 3, 1, identity, private)
    pick = ("desktop-pick-local", *scope, 1)
    zero = bytes(68)
    empty = command(db, *pick, data=zero)
    assert metadata(empty) == [] and empty[12:] == bytes(64)
    note = root/"π.txt"
    note.write_bytes(b"unchanged")
    raw = root/"zero.bin"
    raw.write_bytes(b"\x00\xff")
    link = root/"link"
    link.symlink_to(note)
    for path in [b"", b"relative.txt", os.fsencode(note)+b"\0", os.fsencode(link),
                 os.fsencode(root), b"\0".join([os.fsencode(note)]*101)]:
        command(db, *pick, data=zero+os.fsencode(raw)+b"\0"+path, refuse=True)
    assert not list(private.iterdir())
    paths = os.fsencode(note)+b"\0"+os.fsencode(raw)
    command(db, *pick[:-1], 2, data=zero+paths, refuse=True)
    first = command(db, *pick, data=zero+paths)
    assert metadata(first) == [(os.fsencode(note.name), b"text/plain", 9),
                               (b"zero.bin", b"application/octet-stream", 2)]
    image = private/f"{identity}.desktop.1.files.61.ktb"
    assert image.stat().st_mode & 0o777 == 0o600
    before = image.read_bytes()
    digest = first[12:76]
    command(db, *pick, data=zero+paths, refuse=True)
    command(db, *pick, data=bytes(4)+digest+paths+b"\0/no/such/path", refuse=True)
    assert image.read_bytes() == before
    assert command(db, *pick, data=zero) == first
    assert command(db, "pick-local", *scope, data=zero) == empty
    terminal = command(db, "pick-local", *scope, data=zero+os.fsencode(raw))
    assert metadata(terminal) == metadata(first)[1:]
    assert command(db, *pick, data=zero) == first
    print("PASS atomic UTF-8 batch, malformed paths, stale edit, terminal and desktop isolation")

    second = ("desktop-pick-local", 62, *scope[1:], 2)
    batch = command(db, *second, data=zero+paths)
    assert metadata(batch) == metadata(first)
    removed = command(db, *second, data=pack("<I", 1)+batch[12:76])
    assert metadata(removed) == metadata(first)[1:]
    command(db, *second, data=pack("<I", 1)+batch[12:76], refuse=True)
    assert command(db, *second, data=pack("<I", 1)+removed[12:76]) == empty
    assert command(db, *pick, data=zero) == first
    full = command(db, *second, data=zero+b"\0".join([os.fsencode(raw)]*100))
    assert metadata(full) == metadata(first)[1:]*100
    command(db, *second, data=bytes(4)+full[12:76]+paths, refuse=True)
    assert command(db, *second, data=zero) == full
    print("PASS one-based removal, stale removal refused, two panes isolated, 100-file limit")

    claim = b"\x01"+digest
    dispatch = ("desktop-pick-dispatch", 61, "Claude", 3)
    target = (private, identity, "-", 1)
    route = command(db, *dispatch, 2, *target, data=claim)
    assert re.fullmatch(rb'"[a-f0-9]{64}" ~\n', route)
    assert command(db, *dispatch, 0, *target, data=claim) == route
    command(db, *dispatch, 1, *target, data=claim, refuse=True)
    command(db, *dispatch, 2, *target[:-1], 2, data=claim, refuse=True)
    command(db, *dispatch, 2, *target, data=b"\x01"+b"a"*64, refuse=True)
    command(db, *dispatch, 2, private, "0"*32, "-", 1, data=claim, refuse=True)
    launch, probe = packets(private, identity, route)
    other = root/"other"
    other.mkdir(mode=0o700)
    terminal_packet, _ = packets(other, identity, route, "terminal")
    note.write_bytes(b"changed after picking")
    with TemporaryDirectory(prefix="p3-files-", dir="/var/tmp") as stage:
        staged = command(db, *dispatch, 2, private, identity, stage, 1, data=claim)
        fingerprint = staged[:64]
        assert staged[64:] == route and (Path(stage)/"picked.ktb").read_bytes() == before
        command(db, *dispatch, 2, private, identity, stage, 1, data=claim, refuse=True)
        command(db, "watch-picked", 61, "Claude", stage, data=terminal_packet[4:], refuse=True)
        command(db, "save-layout", 62, 61)
        command(db, "watch-picked", 61, "Claude", stage, data=launch[4:], refuse=True)
        command(db, "save-layout", 61, 62)
        assert (Path(stage)/"picked.ktb").read_bytes() == before
        print("PASS release count, digest, changed pane, occupied stage and wrong client refused")
        cmd = [BIN/"watch", BIN, db, "61", "Claude", BIN/"local-echo", "8000", "host-picked", "desktop", stage]
        with subprocess.Popen(cmd, stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.PIPE) as peer:
            peer.stdin.write(launch)
            peer.stdin.flush()
            reply = peer.stdout.readline()
            status = peer.wait(timeout=15)
            completion = peer.stdout.read()
            assert status == 0 and reply.startswith(b"started 61 "), (reply, status, peer.stderr.read()[:140])
            assert completion.startswith(b"P3D1") and completion[-1] == 1, completion
        assert not (Path(stage)/"picked.ktb").exists()
        assert sorted(p.read_bytes() for p in Path(stage).iterdir()) == [b"\x00\xff", b"unchanged"]
    assert len(command(db, "send-resolve", 61, data=probe)) == 160
    messages = command(db, "messages", 61)
    assert b"Local echo:" in messages and b"zero.bin" in messages, messages[:240]
    command(db, "desktop-pick-consume", *scope, 2, data=fingerprint, refuse=True)
    command(db, "desktop-pick-consume", *scope, 1, data=b"d"*64, refuse=True)
    assert image.read_bytes() == before
    command(db, "desktop-pick-consume", *scope, 1, data=fingerprint)
    assert not image.exists() and command(db, *pick, data=zero) == empty
    next_pick = command(db, *pick, data=zero+os.fsencode(raw))
    command(db, "desktop-pick-consume", *scope, 1, data=fingerprint, refuse=True)
    assert command(db, *pick, data=zero) == next_pick
    assert command(db, "pick-local", *scope, data=zero) == terminal
    print("PASS approved bytes reached desktop watcher and provider, exact private copy consumed")


if __name__ == "__main__":
    with TemporaryDirectory() as temp:
        check(Path(temp))
