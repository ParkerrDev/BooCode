"""Exercise two independent native stores without starting any transport."""
from concurrent.futures import ThreadPoolExecutor
import os
import resource
import struct
import subprocess

from cases import (A, B, ID, KEYS, LINK, STORE, SYNC, WORK,
                   call, decode, log, manifest, page, read, seed, state, unpack)

SCOPE = manifest(A)
TEXT = '  \r\n"共享"\\\t🦀\n-=\u0301 \n'.encode()


def local(db, *args, **kwargs):
    return call(db, *args, binary=STORE, **kwargs)


def init(name, project):
    folder = WORK / (name+"-root")
    folder.mkdir()
    db = WORK / name
    root = os.fsencode(folder)
    title = project.encode()
    data = struct.pack("<II", len(title), len(root))+title+root+b"\1"
    result = call(db, "init", data=data, binary=WORK / "projects")
    assert len(result) == 4+int.from_bytes(result[:4], "little")
    return db


def export(db, after=0, scope=SCOPE):
    return call(db, "export", after, data=scope)


def apply_page(db, changes, after=0, scope=SCOPE):
    return int(call(db, "import", after, data=scope+changes))


def exchange(a, b, sent, received):
    for _ in range(128):
        request = export(a, sent)
        upload = unpack(request, SCOPE, sent)
        result = call(b, "reconcile", received, sent, data=SCOPE+request)
        ack, = struct.unpack_from("<q", result)
        assert ack == (upload[-1][0] if upload else sent)
        download = unpack(result[8:], SCOPE, received)
        received = apply_page(a, result[8:], received)
        sent = ack
        if not upload and not download:
            return sent, received
    raise AssertionError("did not converge")


def projects():
    db = WORK / "keys"
    seed(db, projects=tuple(KEYS))
    assert call(db, "projects") == manifest(*KEYS.values())
    assert call(db, "shared", data=manifest(A, b"0"*64, B)) == manifest(A, B)
    seed(db, projects=(*KEYS, "Alpha"))
    assert call(db, "projects") == manifest(*(k for k in KEYS.values() if k != A))
    assert call(db, "shared", data=manifest(A)) == manifest()
    call(db, "export", 0, data=SCOPE, error="Project changed")
    call(db, "import", 0, data=SCOPE+page(SCOPE, 0, []), error="Project changed")
    for bad in (manifest(A, A), manifest(A, B)[:8]+max(A, B)+min(A, B),
                manifest(b"G"*64), SCOPE+b"x", SCOPE[:-1], b"DSP1"+struct.pack("<I", 2049)):
        call(db, "shared", data=bad, error="")
    seed(db, projects=tuple(map(str, range(2048))))
    full = call(db, "projects")
    assert len(full) == 2048*64+8 and call(db, "shared", data=full) == full
    seed(db, projects=tuple(map(str, range(2049))))
    call(db, "projects", error="Too many projects")
    print("sync: sorted Rust name hashes, exact Unicode, duplicates, stale scope and 2048 keys")


def peers():
    a = init("alice", "Alpha")
    b = init("bob", "Beta")
    root = os.fsencode(WORK / "bob-root")
    local_create = struct.pack("<II", 5, len(root))+b"Alpha"+root
    assert call(b, "create", data=local_create, binary=WORK / "projects") == b"2\n"
    assert call(a, "shared", data=call(b, "projects")) == SCOPE
    assert call(b, "shared", data=call(a, "projects")) == SCOPE
    local(b, "drafts", 1, "save", data=b"excluded project")
    local(b, "begin", 1, "Codex", data=b"private transcript")
    assert export(b) == page(SCOPE, 0, [])
    local(a, "drafts", 1, "save", data=TEXT)
    first = export(a)
    [(seq, _, uid, body, family)] = unpack(first, SCOPE, 0)
    assert (seq, body, family) == (1, TEXT, None)
    # The response precedes import, so a round cannot echo its own new rows.
    reply = call(b, "reconcile", 0, 0, data=SCOPE+first)
    assert reply == struct.pack("<q", 1)+page(SCOPE, 0, [])
    assert unpack(export(b), SCOPE, 0) == [(2, A, uid, TEXT, None)]
    cursors = exchange(a, b, 1, 0)
    for db, owner, text in ((a, 1, b"left"), (b, 2, b"right")):
        local(db, "drafts", owner, "edit", uid.decode(), data=text)
        local(db, "compact")
        assert TEXT not in export(db)
    cursors = exchange(a, b, *cursors)
    for db, owner in ((a, 1), (b, 2)):
        local(db, "compact")
        rows = unpack(export(db), SCOPE, 0)
        assert len(rows) == 3 and {(r[3], r[4]) for r in rows} == {
            (None, None), (b"left", uid), (b"right", uid)}
        shown = local(db, "drafts", owner, "list")
        assert b'"left" 1' in shown and b'"right" 1' in shown
        before = log(db)
        assert apply_page(db, first) == 1 and before == log(db)
        local(db, "drafts", owner, "edit", uid.decode(), data=b"stale", error="Draft changed")
    siblings = [r for r in rows if r[3]]
    for row in siblings:
        local(a, "drafts", 1, "discard", row[2].decode())
    cursors = exchange(a, b, *cursors)
    assert exchange(a, b, *cursors) == cursors
    for db in (a, b):
        local(db, "compact")
        assert all(r[3:] == (None, None) for r in unpack(export(db), SCOPE, 0))
        assert not decode((db / "draft_families.ktb").read_bytes()).rows
    print("sync: independent project ids, two-way offline edits, parallel siblings, deletion and replay")


def malformed():
    db = WORK / "bad"
    seed(db)
    row = (7, A, ID, TEXT, LINK)
    good = page(SCOPE, 0, [row])
    for bad in (good+b"x", good[:-1], b"X"+good[1:], page(SCOPE, 1, [row]),
                page(manifest(B), 0, [row]), page(SCOPE, 0, [(1, B, ID, TEXT, None)]),
                page(SCOPE, 0, [(1, A, ID, b"\xff", None)]), b"x"*700001):
        call(db, "reconcile", 0, 0, data=SCOPE+bad, error="")
    call(db, "import", 7, data=SCOPE+good, error="Stale draft cursor")
    assert apply_page(db, good) == 7
    conflict = page(SCOPE, 7, [(8, A, LINK, b"pending", None), (9, A, ID, b"no", LINK)])
    call(db, "reconcile", 0, 7, data=SCOPE+conflict, error="Conflicting draft contents")
    assert unpack(export(db), SCOPE, 0) == [(1, A, ID, TEXT, LINK)]
    before = log(db)
    assert apply_page(db, good) == 7 and log(db) == before
    # Even unreadable local-only tables cannot supply sync input.
    for name in ("draft_undo", "draft_files", "messages", "recovery_turns"):
        (db / (name+".ktb")).write_bytes(b"not a shared table")
    assert unpack(export(db), SCOPE, 0) == [(1, A, ID, TEXT, LINK)]
    print("sync: wrong scope, stale cursor, malformed frames, rollback, duplicate and isolated private tables")


def family_links():
    db = WORK / "links"
    seed(db, [(1, 1, ID.decode(), "first", LINK.decode())])
    other = b"1"*32
    newer = b"2"*32
    rows = [(2, A, ID, None, None), (3, A, other, b"legacy", None),
            (4, A, other, b"legacy", LINK), (5, A, other, None, None),
            (6, A, newer, b"final", LINK)]
    request = page(SCOPE, 0, rows)
    assert apply_page(db, request) == 6
    assert state(db) == (b"\n2 1 "+ID+b" - -\n5 1 "+other+b" - -\n6 1 "+newer+b" "+LINK+b" 5:final")
    assert unpack(export(db), SCOPE, 0) == [rows[0], *rows[-2:]]
    before = log(db)
    assert apply_page(db, request) == 6 and log(db) == before
    assert [op.row[0] for op in read(before).transactions[0]
            if op.table == "draft_families" and hasattr(op, "row")] == [1, 1]
    print("sync: legacy family enrichment, repeated ids, cascading deletes and rowid reuse")


def interrupted():
    db = WORK / "interrupted"
    seed(db)
    change = page(SCOPE, 0, [(1, A, ID, TEXT, LINK), (2, A, LINK, b"other", None)])
    assert apply_page(db, change) == 2
    full = log(db)
    for cut in range(len(full)):
        (db / "log.ktl").write_bytes(full[:cut])
        assert export(db) == page(SCOPE, 0, [])
    assert apply_page(db, change) == 2 and log(db) == full
    (db / "log.ktl").write_bytes(full[:-1]+bytes([full[-1] ^ 1]))
    call(db, "import", 0, data=SCOPE+change, error="suspect final record")
    call(db, "export", 0, data=SCOPE, error="suspect final record")
    seed(db)
    def stop():
        resource.setrlimit(resource.RLIMIT_FSIZE, (20, 20))
    p = subprocess.run([SYNC, db, "reconcile", "0", "0"], input=SCOPE+change,
                       capture_output=True, preexec_fn=stop, timeout=5)
    assert p.returncode and not p.stdout and log(db) == full[:20]
    assert apply_page(db, change) == 2 and log(db) == full
    seed(db)
    # Losing the reply after the write must not allocate fresh sequences
    # when the caller repeats the same page.
    with subprocess.Popen([SYNC, db, "reconcile", "0", "0"], stdin=subprocess.PIPE,
                          stdout=subprocess.PIPE, stderr=subprocess.PIPE) as p:
        p.stdout.close()
        p.stdin.write(SCOPE+change)
        p.stdin.close()
        assert p.wait(timeout=5) != 0 and log(db) == full
    response = call(db, "reconcile", 0, 0, data=SCOPE+change)
    assert response == struct.pack("<q", 2)+change and log(db) == full
    print(f"sync: {len(full)} torn prefixes, interrupted write, lost reply, retry and corrupt tail")


def competing():
    db = WORK / "competing"
    seed(db)
    def attempt(text):
        request = SCOPE+page(SCOPE, 0, [(1, A, ID, text, None)])
        return subprocess.run([SYNC, db, "import", "0"], input=request, capture_output=True, timeout=8)
    with ThreadPoolExecutor(2) as pool:
        attempts = list(pool.map(attempt, [b"one", b"two"]))
    assert sorted(p.returncode for p in attempts) == [0, 2]
    assert b"Conflicting draft contents" in b"".join(p.stderr for p in attempts)
    assert len(read(log(db)).transactions) == 1
    assert state(db).endswith((b":one", b":two"))
    print("sync: competing immutable versions serialized with exactly one committed winner")


projects()
peers()
malformed()
family_links()
interrupted()
competing()
