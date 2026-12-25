"""Direct project previews, claim recovery and branch checks in disposable stores."""
import resource
import shutil
import struct
import subprocess

from test import PROJECTS, WORK, decode, fixture, packet, read, run, snapshot, tables


def field(text):
    return struct.pack("<I", len(text)) + text


def view(identity, window, revision, rows, keys=()):
    slots = sum(row[-1] << (3 * i) for i, row in enumerate(rows))
    prefix = identity + struct.pack("<I", (slots << 8) + len(keys))
    parked = b"".join(struct.pack("<4Q", *key) for key in keys)
    header = struct.pack("<QIIIIIIQ", rows[0][-1], 1056964608, 1056964608, 266000, 0,
                         len(rows), window == 1, revision)
    body = b"".join(struct.pack("<QQQII48s", p, t, parent, len(name), slot, name)
                    for p, t, parent, name, slot in rows)
    return prefix + parked + header + body


def reject(db, args, data):
    before = snapshot(db)
    result = subprocess.run([PROJECTS, db, *args], input=data, capture_output=True, timeout=6)
    assert result.returncode and result.stderr and snapshot(db) == before, result
    return result.stdout


def scene(data):
    assert len(data) >= 4 and struct.unpack_from("<I", data)[0] == len(data) - 4
    return data[4:]


def interrupt(db, args, body, preview, ack, wire, resolve, frame):
    # Stop during append, after the complete pending receipt reached disk.
    log = db / "log.ktl"
    before = log.read_bytes()
    limit = len(before) + len(frame) - 1
    assert limit > 216 + len(frame)
    with subprocess.Popen([PROJECTS, db, *args], stdin=subprocess.PIPE,
                          stdout=subprocess.PIPE, stderr=subprocess.PIPE) as proc:
        try:
            assert proc.stdout.read(1) == b"R"
            proc.stdin.write(body)
            proc.stdin.flush()
            assert proc.stdout.read(len(preview) - 1) == preview[1:]
            resource.prlimit(proc.pid, resource.RLIMIT_FSIZE, (limit, limit))
            proc.communicate(ack, timeout=6)
            assert proc.returncode != 0
        finally:
            if proc.poll() is None:
                proc.kill()
                proc.wait(timeout=5)
    assert log.read_bytes() == before + frame[:-1]
    assert run(db, *resolve, body=wire) == b"0\n"
    log.write_bytes(before + frame)
    # Intervening compaction destroys the evidence for an unresolved claim.
    pending = next(db.glob(".project-*"))
    original = pending.read_bytes()
    assert run(db, *resolve, body=wire) == b"2\n"
    assert len(pending.read_bytes()) == 188
    run(db, "compact", binary=WORK / "store")
    assert run(db, *resolve, body=wire) == b"2\n"
    pending.write_bytes(original)
    reject(db, resolve, wire)


def promotion(db, identity, window):
    source = view(identity, window, 2, [(2, 0, 0, b"Codex", 1)])
    args = ("promote-locked", str(window), "4")
    resolve = ("resolve-blank", str(window), "4")
    body = source + b"a1" * 16
    assert run(db, *resolve, body=body) == b"0\n"
    reject(db, args, body[:-1])
    reject(db, args, body + b"0")
    assert run(db, *args, body=body) == b"R2\n"
    before = snapshot(db)
    assert run(db, *resolve, body=body) == b"2\n"
    assert run(db, *args, body=body) == b"R2\n" and snapshot(db) == before
    reject(db, ("promote-locked", str(window), "5"), body)
    run(db, "compact", binary=WORK / "store")
    assert run(db, *resolve, body=body) == b"2\n"
    result = tables(db)
    assert result["panes"].rows == ((0, 2 if window == 1 else 1),)
    assert len(result["threads"].rows) == 2
    assert result["threads"].rows[-1] == (2, 2, None, "New thread", "Codex", "idle", None)


def registration(window):
    folder = WORK / f"folder-{window}"
    folder.mkdir()
    db = WORK / f"blank-{window}"
    run(db, "init", body=packet("F" * 124, [folder]) + b"\1")
    identity = run(db, "blank-base", WORK / f"blank-private-{window}")[:32]
    ordinary = shutil.copytree(db, WORK / f"ordinary-{window}")
    interrupted = shutil.copytree(db, WORK / f"interrupted-{window}")
    source = view(identity, window, 1, [(1, 1, 0, b"", 1)])
    request = packet("Project 雪", [folder]) + field(b"Codex") + source
    token = b"0123456789abcdef" * 2
    ack = b"\1" + struct.pack("<Q", 2) + token
    wire = source + struct.pack("<Q", 2) + field(b"Codex") + token
    args = ("editor-blank-locked", str(window))
    resolve = ("resolve-project", str(window), "2")
    before = snapshot(db)
    cancelled = run(db, *args, body=request + b"\0")
    assert cancelled[:9] == b"R" + struct.pack("<Q", 2)
    assert b'1 2 ~ "Codex" "" ~ ~' in scene(cancelled[9:])
    assert run(db, *resolve, body=wire) == b"0\n" and snapshot(db) == before
    for invalid in (b"", b"\2", ack[:-1], ack[:-1] + b"X"):
        assert reject(db, args, request + invalid) == cancelled
    assert run(db, *args, body=request + ack) == cancelled
    assert run(ordinary, "editor-blank", str(window), body=request + b"\1") == cancelled[9:]
    log = (db / "log.ktl").read_bytes()
    assert log == (ordinary / "log.ktl").read_bytes()
    frame = log[len(before["log.ktl"]):]
    assert len(read(b"KTL1" + frame).transactions) == 1
    assert run(db, *resolve, body=wire) == b"2\n"
    reject(db, args, request + ack)
    reject(db, resolve, wire.replace(b"Codex", b"Grok!"))
    receipt = next(db.glob(".project-*"))
    original = receipt.read_bytes()
    assert len(original) == 188
    for damaged in (original[:-1], original + b"x", original[:-1] + bytes([original[-1] ^ 1])):
        receipt.write_bytes(damaged)
        reject(db, resolve, wire)
    receipt.write_bytes(original)
    run(db, "compact", binary=WORK / "store")
    assert run(db, *resolve, body=wire) == b"2\n"
    result = tables(db)
    assert result["projects"].rows[-1] == (2, "Project 雪", "folder_identities", None)
    assert len(result["threads"].rows) == 1
    assert result["panes"].rows == (() if window == 1 else ((0, 1),))
    interrupt(interrupted, args, request, cancelled, ack, wire, resolve, frame)
    promotion(db, identity, window)
    print(f"blank: window {window}, unchanged frame, torn append, receipt damage, compact and promotion")


def fork(window):
    db = fixture(f"blank-fork-{window}")
    identity = run(db, "workspace-id").strip()
    rows = [(1, 2, 0, b"", 1), (1, 11, 0, b"", 2), (1, 0, 2, b"Codex", 4)]
    args = ("blank-pane", str(window), "5", "1", "561", "2", "1", "2", "11", "0")
    data = field(b"") + view(identity, window, 2, rows)
    reject(db, (*args[:5], "3", *args[6:]), data + b"\1")
    reject(db, (*args[:3], "3", *args[4:]), data + b"\1")
    collision = field(b"") + view(identity, window, 2, rows, [(1, 61, 0, 3)])
    reject(db, args, collision + b"\1")
    before = snapshot(db)
    preview = run(db, *args, body=data + b"\0")
    assert before == snapshot(db)
    assert run(db, *args, body=data + b"\1") == preview
    assert b'3 1 61 "Grok"' in scene(preview) and b'4 1 ~ "Codex" "" ~ 2' in preview
    run(db, "compact", binary=WORK / "branch")
    assert decode((db / "conversation_branches.ktb").read_bytes()).rows[-1] == (61, 2, 2, 561, 2, "branch")
    panes = ((0, 2), (1, 11)) + (((2, 61),) if window == 1 else ())
    assert tables(db)["panes"].rows == panes
    messages = decode((db / "messages.ktb").read_bytes()).rows
    copied = [row[2:4] for row in messages if row[1] == 61]
    assert len(copied) > 1 and copied == [row[2:4] for row in messages if row[1] == 2 and row[0] <= 561]
    print(f"blank: window {window}, guarded fork and delegated blank retained across compaction")


if __name__ == "__main__":
    for window_id in (1, 2):
        registration(window_id)
        fork(window_id)
