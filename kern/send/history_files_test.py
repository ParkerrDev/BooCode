"""Offline archive metadata, immutable reuse and no-replace export checks."""
from concurrent.futures import ThreadPoolExecutor
from dataclasses import replace
from pathlib import Path
from struct import unpack_from
from tempfile import TemporaryDirectory
import os
import subprocess
import sys

from desktop_pick_test import BIN, command, metadata, workspace
from forms.log import Put, record
from forms.storage import decode, encode


def extend(db, name, rows):
    path = db/f"{name}.ktb"
    prior = decode(path.read_bytes())
    path.write_bytes(encode(replace(prior, rows=prior.rows+tuple(rows))))


def files(raw):
    count, n = unpack_from("<II", raw)
    assert n == len(raw) <= 65536 and count <= 100
    at = 8
    result = []
    for _ in range(count):
        id_, size, available, a, b = unpack_from("<qqIII", raw, at)
        at += 28
        result.append((id_, size, available, raw[at:at+a], raw[at+a:at+a+b]))
        at += a+b
    assert at == n
    return result


def check(root):
    db = workspace(root, "db", save=lambda scene, *a: command(scene.directory, *a)).directory
    identity = command(db, "workspace-id").decode().strip()
    private = root/"private"
    private.mkdir(mode=0o700)
    scope = (61, 3, 1, identity, private)
    msg = 9001
    extend(db, "messages", [(msg, 61, "user", "review", None), (msg+1, 62, "user", "other", None)])
    extend(db, "attachments", [(3001, msg, "old", "π.txt", "old/type", 3, b"abc"),
                               (3002, msg, "zero", "empty", "bytes", 0, b""),
                               (3003, msg, "missing", "gone", "bytes", 99999999, None),
                               (3004, msg+1, "other", "secret", "text/plain", 1, b"x")])
    with (db/"log.ktl").open("ab") as stream:
        stream.write(record([Put("attachments", 1, (3005, msg, "log", "note", "bytes", 2, b"\x00\xff"))]))
    counts = ("desktop-archive-counts", *scope, 1)
    listing = ("desktop-archive-list", *scope, msg, 1)
    assert unpack_from("<IIqI", command(db, *counts)) == (1, 20, msg, 4)
    assert files(command(db, *listing)) == [
        (3001, 3, 1, "π.txt".encode(), b"old/type"), (3002, 0, 1, b"empty", b"bytes"),
        (3003, 99999999, 0, b"gone", b"bytes"), (3005, 2, 1, b"note", b"bytes")]
    command(db, *listing[:-1], 2, refuse=True)
    command(db, *listing[:-2], msg+1, 1, refuse=True)
    command(db, *counts[:4], "0"*32, private, 1, refuse=True)
    assert not list(private.iterdir())
    print("PASS mixed base and log attachment metadata, NULL and empty, pane and thread isolation")

    reuse = ("desktop-archive-reuse", *scope, msg)
    zero = bytes(64)
    for id_ in [3003, 3004, 3999]:
        command(db, *reuse, id_, 1, data=zero, refuse=True)
    first = command(db, *reuse, 3001, 1, data=zero)
    assert metadata(first) == [("π.txt".encode(), b"text/plain", 3)]
    image = private/f"{identity}.desktop.1.files.61.ktb"
    draft = image.read_bytes()
    command(db, *reuse, 3001, 1, data=zero, refuse=True)
    command(db, *reuse, 3001, 1, data=zero+b"x", refuse=True)
    assert image.read_bytes() == draft
    current = first
    for id_ in (3001, 3002, 3005):
        current = command(db, *reuse, id_, 1, data=current[12:76])
    rows = decode(image.read_bytes()).rows
    assert [r[6] for r in rows] == [b"abc", b"abc", b"", b"\x00\xff"]
    assert len({r[2] for r in rows if r[2].startswith("tasto:")}) == 4
    assert rows[-1][4] == "application/octet-stream"
    print("PASS attach again assigns independent tokens, detects MIME and rejects stale drafts")

    save = ("desktop-archive-export", *scope, msg)
    folder = root/"copies"
    folder.mkdir()
    target = folder/"saved π"
    if "--no-export" in sys.argv:
        command(db, *save, 3001, 1, data=os.fsencode(target), refuse=True)
        assert not list(folder.iterdir())
        print("PASS compiler without atomic publish refused export")
        return
    for id_ in (3003, 3004):
        command(db, *save, id_, 1, data=os.fsencode(target), refuse=True)
    command(db, *save, 3001, 2, data=os.fsencode(target), refuse=True)
    for bad in (b"relative", b"", os.fsencode(target)+b"\x00", os.fsencode(folder)+b"/../out"):
        command(db, *save, 3001, 1, data=bad, refuse=True)
    command(db, *save, 3005, 1, data=os.fsencode(target))
    assert target.read_bytes() == b"\x00\xff" and target.stat().st_mode & 0o777 == 0o600
    link = folder/"link"
    link.symlink_to(target)
    via = root/"via"
    via.symlink_to(folder)
    for destination in (target, link, via/"indirect", folder):
        command(db, *save, 3001, 1, data=os.fsencode(destination), refuse=True)
    assert link.is_symlink() and target.read_bytes() == b"\x00\xff" and not (folder/"indirect").exists()
    empty = folder/"empty"
    command(db, *save, 3002, 1, data=os.fsencode(empty))
    assert empty.read_bytes() == b""

    def race(id_):
        p = subprocess.run([BIN/"store", db, *map(str, save), str(id_), "1"],
                           input=os.fsencode(folder/"race"), capture_output=True, timeout=15)
        assert p.returncode in (0, 2) and not p.stdout
        return p.returncode

    with ThreadPoolExecutor(max_workers=4) as pool:
        results = list(pool.map(race, [3001, 3005]*2))
    assert results.count(0) == 1
    assert (folder/"race").read_bytes() == [b"abc", b"\x00\xff"][results.index(0)%2]
    assert not list(folder.glob(".p3-copy-*"))
    assert command(db, "desktop-pick-local", *scope, 1, data=bytes(68)) == current
    print("PASS 4 publishers, occupied and symlinked targets, missing bytes, draft unchanged")

    large = b"ABCDEFGH"*(1 << 21)+b"tail!"
    extend(db, "messages", ((i, 61, "user", "bulk", None) for i in range(10000, 12050)))
    extend(db, "attachments", [(4000, msg, "large", "large.bin", "bytes", len(large), large)]
           + [(5000+i, 12049-i, f"row{i}", "small", "bytes", 1, b"y") for i in range(2050)])
    bulk = command(db, *counts)
    assert unpack_from("<II", bulk) == (2048, len(bulk))
    assert [unpack_from("<qI", bulk, 8+12*i) for i in range(2048)] == [(10002+i, 1) for i in range(2048)]
    command(db, *reuse, 4000, 1, data=current[12:76], refuse=True)
    command(db, *save, 4000, 1, data=os.fsencode(folder/"large"))
    assert (folder/"large").read_bytes() == large
    assert not list(folder.glob(".p3-copy-*"))
    print("PASS latest 2048 messages ordered by ID, streamed 16 MiB + 5 bytes, reuse limit")


if __name__ == "__main__":
    with TemporaryDirectory() as temp:
        check(Path(temp))
