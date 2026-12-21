"""Exercise desktop queue ownership, staged delivery and proof of retirement."""
from pathlib import Path
from tempfile import TemporaryDirectory
import os
import subprocess

from desktop_pick_test import BIN, command, packets, workspace


def deliver(db, private, identity, route, stage):
    launch, probe = packets(private, identity, route)
    cmd = [BIN/"watch", BIN, db, "61", "Claude", BIN/"local-echo", "8000",
           "host-picked", "desktop", stage]
    with subprocess.Popen(cmd, stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.PIPE) as peer:
        peer.stdin.write(launch)
        peer.stdin.flush()
        reply = peer.stdout.readline()
        assert peer.wait(timeout=15) == 0 and reply.startswith(b"started 61 "), reply
        completion = peer.stdout.read()
        assert completion.startswith(b"P3D1") and completion[-1] == 1, completion
    assert len(command(db, "send-resolve", 61, data=probe)) == 160
    assert sorted(p.read_bytes() for p in Path(stage).iterdir()) == [b"alpha", b"beta"]


def check(root):
    db = workspace(root, "db", save=lambda scene, *a: command(scene.directory, *a)).directory
    private = root/"private"
    private.mkdir(mode=0o700)
    identity = command(db, "workspace-id").decode().strip()
    scope = (61, 3, 1, identity, private)
    prefix = f"{identity}.desktop.1"
    draft = private/f"{prefix}.files.61.ktb"
    a, b = root/"a.txt", root/"b.txt"
    a.write_bytes(b"alpha")
    b.write_bytes(b"beta")
    local = ("desktop-pick-local", *scope, 1)
    first = command(db, *local, data=bytes(68)+os.fsencode(a)+b"\0"+os.fsencode(b))
    digest = first[12:76]
    image = draft.read_bytes()
    queued = private/f"{prefix}.queued.61.{digest.decode()}.ktb"
    terminal = private/queued.name.replace(".desktop.", ".terminal.")
    claim = b"\x01"+digest
    review = digest+b"\x02"
    view = ("desktop-pick-queue-view", *scope, 1)
    enqueue = ("desktop-pick-enqueue", 61, "Claude", 3)
    target = (private, identity, 1)
    release = ("desktop-pick-queued", 61, "Claude", 3, 2, private, identity)

    def act(action, data=digest, *, pane=1, refuse=False):
        return command(db, "desktop-pick-queue", *scope, action, pane, data=data, refuse=refuse)

    for count in [0, 1, 3]:
        command(db, *enqueue, count, *target, data=claim, refuse=True)
    command(db, *enqueue, 2, private, identity, 2, data=claim, refuse=True)
    command(db, *enqueue, 2, *target, data=b"\x01"+b"a"*64, refuse=True)
    command(db, *release, "-", 1, data=claim, refuse=True)
    assert not queued.exists()
    route = command(db, *enqueue, 2, *target, data=claim)
    assert len(route) == 69 and queued.read_bytes() == draft.read_bytes() == image
    assert queued.stat().st_mode & 0o777 == 0o600
    assert command(db, *enqueue, 2, *target, data=claim) == route
    assert act("withdraw", review) == b"occupied"
    act("recover", b"")
    assert draft.read_bytes() == image and not queued.exists()
    command(db, *enqueue, 2, *target, data=claim)
    act("draft")
    assert draft.read_bytes() == image and not queued.exists()
    command(db, *enqueue, 2, *target, data=claim)
    foreign = image.replace(b"alpha", b"gamma")
    assert foreign != image
    queued.write_bytes(foreign)
    command(db, *enqueue, 2, *target, data=claim, refuse=True)
    act("recover", refuse=True)
    act("queue", refuse=True)
    assert draft.read_bytes() == image and queued.read_bytes() == foreign
    queued.write_bytes(image)
    act("recover", b"0"*512+digest)
    act("recover", digest)
    assert not draft.exists() and queued.read_bytes() == image
    print("PASS interrupted enqueue, idempotent recovery, changed copies preserved")

    terminal.write_bytes(image)
    terminal.chmod(0o600)
    assert command(db, *view, data=review) == first
    command(db, *view, data=digest+b"\1", refuse=True)
    act("recover", b"0"*640, refuse=True)
    act("withdraw", digest+b"\1", refuse=True)
    assert act("withdraw", review) == b"ready"
    act("recover")
    assert not draft.exists() and queued.read_bytes() == image
    assert act("withdraw", review) == b"ready"
    act("recover", b"")
    assert draft.read_bytes() == image and not queued.exists()
    assert command(db, *enqueue, 2, *target, data=claim) == route
    act("queue")
    assert not draft.exists() and act("scan", b"") == digest and act("scan") == b""
    act("retire", refuse=True)
    command(db, "save-layout", 62, 61)
    for action in ("recover", "scan", "retire"):
        act(action, refuse=True)
    assert act("scan", b"", pane=2) == digest
    command(db, *release, "-", 1, data=claim, refuse=True)
    assert command(db, *release, "-", 2, data=claim) != route
    command(db, "save-layout", 61, 62)
    print("PASS interrupted withdrawal, review count, moved pane, owner exclusion")

    a.write_bytes(b"later")
    newer = command(db, *local, data=bytes(68)+os.fsencode(a))
    direct = ("desktop-pick-dispatch", 61, "Claude", 3, 2, private, identity)
    command(db, *direct, "-", 1, data=claim, refuse=True)
    assert command(db, *release, "-", 1, data=claim) == route
    with TemporaryDirectory(prefix="p3-files-", dir="/var/tmp") as stage:
        assert command(db, *release, stage, 1, data=claim) == route
        assert (Path(stage)/"picked.ktb").read_bytes() == image
        deliver(db, private, identity, route, stage)
    command(db, *release, "-", 1, data=claim, refuse=True)
    command(db, "pick-queue", *scope, "retire", data=digest, refuse=True)
    queued.write_bytes(foreign)
    act("retire", refuse=True)
    assert queued.read_bytes() == foreign
    queued.write_bytes(image)
    act("retire")
    assert not queued.exists() and terminal.read_bytes() == image
    assert command(db, *local, data=bytes(68)) == newer
    next_claim = b"\x01"+newer[12:76]
    follow = command(db, *enqueue, 1, *target, data=next_claim)
    assert len(follow) == 134
    act("queue", newer[12:76])
    assert command(db, *release[:4], 1, private, identity, "-", 1, data=next_claim) == follow
    print("PASS immutable queued delivery, exact client proof, newer draft and predecessor")


if __name__ == "__main__":
    with TemporaryDirectory() as temp:
        check(Path(temp))
