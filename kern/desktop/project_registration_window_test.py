"""Interrupt the native project form at publication boundaries on a mock display."""
import os
from pathlib import Path
import shutil
import struct
import subprocess
import sys
import tempfile

sys.path.insert(0, os.environ["KERN_TREE"])

import build
from clipboard_window_test import bind, offer, transfer
from forms.log import apply, read
from forms.storage import decode
from private_window_test import message, session
from send_window_test import fixture, window

TEXT = "old private draft π".encode()
NAME = "Registered 夏"
TABLES = ("projects", "folder_identities", "threads", "panes", "messages", "prompts")


def state(db):
    base = {name: decode((db / (name + ".ktb")).read_bytes()) for name in TABLES}
    log = read((db / "log.ktl").read_bytes())
    assert not log.torn
    updates = [[op for op in tx if op.table in TABLES] for tx in log.transactions]
    return {k: v.rows for k, v in apply(base, updates, dict.fromkeys(TABLES, 1)).items()}


def snapshot(path):
    assert path.stat().st_mode & 0o777 == 0o600
    rows = decode(path.read_bytes()).rows
    head = rows[0]
    assert head[0] == 3
    n = len(head[11]) - (120 if head[10] == 7 else 0) - (32 if head[10] else 0)
    if 4 <= head[10] <= 6:
        n -= 64
    layout, marker, parked = head[11][:n].partition("~")
    if marker:
        records = bytes.fromhex(parked)
        assert 50 <= len(records) <= 68*50
        last_row = 0
        for owner, width, name in struct.iter_unpack("<BB48s", records):
            row = owner & 127
            assert last_row < row < len(rows) and rows[row][6] == 0
            assert width <= 48 and name[width:] == bytes(48-width)
            name[:width].decode()
            last_row = row
    data = bytes.fromhex(layout)
    count, primary, last = struct.unpack_from("<IIQ", data)
    panes = [(p, t, b, slot) for p, t, b, width, slot, provider in struct.iter_unpack("<QQQII48s", data[16:])]
    assert count == len(panes) and primary == int(head[3] == 1)
    return head, panes, last


def inspect(db, slot, mode, created, original, folder):
    actual = state(db)
    for k in ("threads", "messages", "prompts"):
        assert actual[k] == original[k], k
    assert len(actual["projects"]) == len(original["projects"])+int(created)
    if created:
        assert actual["projects"][-1] == (4, NAME, "folder_identities", None)
        assert actual["projects"][:-1] == original["projects"]
        assert actual["folder_identities"][:-1] == original["folder_identities"]
        row = actual["folder_identities"][-1]
        assert row[1:] == (4, str(folder), f"{folder.stat().st_dev}:{folder.stat().st_ino}")
    else:
        assert actual["projects"] == original["projects"]
        assert actual["folder_identities"] == original["folder_identities"]
    shared = original["panes"]
    if slot == 1 and created and mode == "real":
        shared = tuple(r for r in shared if r[0] != 1)
    assert actual["panes"] == shared, (actual["panes"], shared)
    assert not list(folder.iterdir())
    assert TEXT not in (db/"log.ktl").read_bytes()
    return actual


def send_submit(w):
    w.peer.sendall(message(11, 4, 2, 0, 0, 0, 0) + message(11, 3, 4, 5, 28, 1)
                   + message(11, 3, 6, 7, 28, 0))
    out, err = w.child.communicate(timeout=18)
    assert w.child.returncode and b"interrupted" in err and not out, (w.child.returncode, out, err)


def inject(source, stage):
    needle = {
        "claim": "ack_=41;",
        "reservation": "psave_rev=expected_;",
        "promotion": "if ended_==0 || ok_==0 || (bp_target==0 && opening_==0) { return 0; }",
        "copy": "if bp_target>0 && bp_transfer(6)==0 { return 0; }",
        "attached": "if bp_finish(p_)==0 { return 0; }",
        "retired": "if bp_transfer(7)==0 { return 0; }",
        'store':'if ack_==41 {',
        'bind':'if ready_==0 || saved_==0 || pj_finish(1)==0 { psave_warn(); ready_=0; }',
    }[stage]
    assert source.count(needle) == 1
    guard = 'ready_==1' if stage != 'store' else 'ready_==1 && saved_==1'
    if stage in ("reservation", "promotion", "copy", "attached", "retired"):
        guard = "bp_slot>0"
    return source.replace(needle, needle+'\n      if '+guard+' { fail("interrupted '+stage+'"); }')


def interrupted(program, stage, dst):
    if stage == "normal":
        return program
    for item in program.parent.iterdir():
        if not item.is_file() or (item.name not in ("session", "projects", "store", "send", "local-echo")
                                  and not item.name.startswith(program.name+".")):
            continue
        shutil.copy2(item, dst/item.name)
    source = build.source()
    test = dst/"cut.kn"
    test.write_text(inject(source, stage))
    with program.open("rb") as stream:
        header = stream.read(20)
    assert header[:4] == b"\x7fELF"
    cpu = {62: "x86_64", 183: "aarch64"}[int.from_bytes(header[18:20], "little")]
    tree = Path(os.environ["KERN_TREE"])
    subprocess.run([tree/"kern-cross", "build", test, "--target", cpu, "--io", "--spawn", "--opt",
                    "--include", tree, "-o", dst/program.name], check=True, timeout=45)
    return dst/program.name


def release(program, cut, root, mode, stage):
    db, args = fixture(program, root)
    slot = 2 if mode == "secondary" else 1
    if slot == 2:
        with window(program, root, None, args=args) as w:
            w.key(47)
            w.close()
        primary, = args[3].glob("*.desktop.1.ktb")
        keep = primary.read_bytes()
    args.extend(["--slot", str(slot)])
    folder = root / "project folder 雪"
    folder.mkdir()
    source = (3, 0 if mode == "blank" else 62, 0, 2)
    with window(cut, root, None, args=args, slot=slot) as w:
        bind(w)
        offer(w)
        w.key(30)
        w.key(3, 4)
        if mode == "blank":
            w.key(49, 4)
        transfer(w, TEXT)
        w.frame()
        w.key(105, 1)
        original = state(db)
        w.key(24, 4)
        transfer(w, NAME.encode())
        w.frame()
        w.key(28)
        transfer(w, bytes(folder))
        w.frame()
        if stage == "normal":
            w.key(28)
            w.close()
        else:
            send_submit(w)
    created = stage != "claim"
    actual = inspect(db, slot, mode, created, original, folder)
    identity = (db/"sync-id").read_bytes().hex()
    path = args[3] / f"{identity}.desktop.{slot}.ktb"

    def target_ready(allowed):
        request = [program.with_name("store"), db, "desktop-path-root", "61", "3", str(slot),
                   identity, args[3], "101"]
        result = subprocess.run(request, input=b"", capture_output=True, env={}, timeout=10)
        if allowed:
            assert result.returncode == 0 and result.stdout[8:] == bytes(root/"project"), result
        else:
            assert result.returncode == 2 and not result.stdout and b"unresolved promotion" in result.stderr, result

    before, active, last = snapshot(path)
    target_ready(stage in ("bind", "normal"))
    if stage != "normal":
        assert before[10] == (8 if stage == "bind" else 7), before
        assert active == [(3, 61, 0, 1), (4, 0, 0, 2) if stage == "bind" else source], active
    with window(program, root, None, args=args, slot=slot) as w:
        w.close()
    after, view, last = snapshot(path)
    target_ready(True)
    if stage != "normal":
        assert after[10] == (8 if created else 9)
        assert before[4] + int(stage != "bind") == after[4]
    assert after[5] == 2 and last == 3+int(created), (after, last)
    assert view == [(3, 61, 0, 1), (4, 0, 0, 2) if created else source], view
    rows = session(program, args[3], b"list\n", identity, slot)
    assert b"3 61 0 1 1 1 1\na" in rows and rows.count(TEXT) == 1
    assert f"3 {source[1]} 0 2 {len(TEXT)} {len(TEXT)-2} {len(TEXT)}\n".encode()+TEXT in rows, rows
    assert inspect(db, slot, mode, created, original, folder) == actual
    with window(program, root, None, args=args, slot=slot) as w:
        w.key(48)
        w.close()
    rows = session(program, args[3], b"list\n", identity, slot)
    if created:
        assert TEXT in rows and b"4 0 0 2 1 1 1\nb" in rows, rows
    else:
        assert TEXT[:-2]+b"b" in rows and TEXT not in rows, rows
    assert inspect(db, slot, mode, created, original, folder) == actual
    if slot == 2:
        assert primary.read_bytes() == keep
    print("PASS", program.parent.name, stage, mode, "states", before[10], after[10], "view", view, flush=True)


def first_message(program, cut, root, stage):
    from attachment_window_test import choose, opening, staged
    from blank_window_test import register

    db, args = fixture(program, root)
    with window(program, root, None, args=args) as w:
        register(w, root)
        w.key(48)
        w.close()
    files = stage in ("copy", "attached", "retired")
    if files:
        sample = root / "one.txt"
        sample.write_bytes(b"pending file")
        with opening(program, root, args, [sample]) as w:
            choose(w)
        sample.unlink()
    before = state(db)
    with window(cut, root, None, args=args) as w:
        send_submit(w)
    with window(program, root, None, args=args) as w:
        w.close()
    current = state(db)
    promoted = stage != "reservation"
    assert len(current["threads"]) == len(before["threads"]) + int(promoted)
    assert current["messages"] == before["messages"] and current["prompts"] == before["prompts"]
    identity = (db / "sync-id").read_bytes().hex()
    rows = session(program, args[3], b"list\n", identity)
    assert f"4 {63 if promoted else 0} 0 1 1 1 1\nb".encode() in rows, rows
    if files:
        target, = staged(args, 63)
        assert b"pending file" in target.read_bytes() and not list(args[3].glob("*.blank.*"))
    print("PASS interrupted first send", stage, flush=True)


if __name__ == "__main__":
    program = Path(sys.argv[1]).resolve()
    stages = ("normal", "claim", "store", "bind")
    for stage in sys.argv[2:] or (*stages, "reservation", "promotion", "copy", "attached", "retired"):
        with tempfile.TemporaryDirectory(dir="/tmp") as build_root:
            cut = interrupted(program, stage, Path(build_root))
            if stage not in stages:
                with tempfile.TemporaryDirectory(dir="/tmp") as folder:
                    first_message(program, cut, Path(folder), stage)
                continue
            for mode in ("blank", "real", "secondary"):
                with tempfile.TemporaryDirectory(dir="/tmp") as folder:
                    release(program, cut, Path(folder), mode, stage)
