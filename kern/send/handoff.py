"""Exercise the real window, watcher and locked store on disposable data."""
from contextlib import contextmanager
from pathlib import Path
import signal
import subprocess
import sys
import tempfile

from compare import frame
from replay import ROOT, Window, args, interrupt, FIRST, NEXT, NEW
from replay import image as private_file, window as manual_window, decode, encode, Table

# Both test suites have their own replay and compare drivers.
del sys.modules["replay"], sys.modules["compare"]
sys.argv[1] = str(ROOT / "store")
HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent / "store"))
from receipts import setup, PROVIDER
from replay import run, read, Put, record, MAGIC, STORE
from turns import accepted
from compact import compact
from writes import image
from forms.table import parse

PAIRED = 'paired "π"\n'.encode()


def success(p):
    assert p.returncode == 0 and not p.stderr, (p.args, p.returncode, p.stderr)
    return p.stdout


def target(store, profile="Claude", turn="-", revision=0, rust=True):
    workspace, route, pred = accepted(run(store, "send-target", "61", profile))
    assert workspace.encode() == success(run(store, "workspace-id")).strip()
    if rust and (ROOT / "targets").exists():
        expected = subprocess.check_output([ROOT / "targets", store.parent / "project", profile,
                                            turn, str(revision)], timeout=10).decode().split()
        assert expected == [route, pred or "-"], (expected, route, pred)
    return workspace, route.encode(), pred.encode() if pred else None


def fixture(work, name, profile="Claude"):
    store, _ = setup(work, name, profile.lower())
    success(run(store, "workspace-id"))
    return store, target(store, profile)


def packet(w, op):
    s = w.state
    w.child.stdin.write(frame(op, w.now, s.pane, s.thread, s.token))
    w.child.stdin.flush()
    kind, size = w.child.stdout.readline().split()
    assert kind == b"packet"
    buf = w.child.stdout.read(int(size))
    assert not buf or int.from_bytes(buf[:4], "little") + 4 == len(buf) == int(size)
    return buf


@contextmanager
def window(store, address, mode="desktop", slot=1):
    workspace, route, pred = address
    cmd = [*args(store.parent / "private", mode, slot, workspace), "bound"]
    with subprocess.Popen(cmd, stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.PIPE) as child:
        try:
            signal.alarm(30)
            w = Window(child)
            w.route = w.intern(route)
            w.after = w.intern(pred) if pred else 0
            if not w.panes[0]:
                w.call("open", "opened", thread=61)
            yield w
            if child.poll() is None:
                child.stdin.close()
                assert child.wait(timeout=5) == 0 and not child.stdout.read(), child.stderr.read()
        finally:
            signal.alarm(0)
            if child.poll() is None:
                child.kill()
            child.wait(timeout=5)


def release(w, text=PAIRED):
    w.hold(text, w.after)
    w.release(w.after)
    launch = packet(w, "dispatch")
    query = packet(w, "probe")
    assert not packet(w, "dispatch")
    assert launch[68:70] == b"\x01\x01" and query[68:70] == b"\x01\x02"
    assert launch[70:] == query[70:] and launch[284:] == text
    assert launch[124:156] == w.ticket()
    w.receipt(w.ticket(), "receipt")
    w.receipt(w.ticket(), "receipt", accepted=False)
    return launch, query


def resolve(store, query):
    proof = success(run(store, "send-resolve", "61", data=query))
    assert len(proof) == 160 and proof[:64] == query[4:68]
    return proof


def watch(store, packet, peer=PROVIDER / "fixture.py"):
    cmd = [ROOT / "watch", ROOT, store, "61", "Claude", peer, "6000", "bound"]
    return subprocess.run(cmd, input=packet, capture_output=True, timeout=12)


def rows(store, name):
    return parse(success(run(store, "table", name, "1")).decode()).rows


def announcement(turn, mode=b"0"):
    return b"started 61 " + turn + b" " + mode + b"\n"


def accepted_history(work):
    store, address = fixture(work, "accepted")
    with window(store, address) as w:
        launch, query = release(w)
        w.queue(NEXT)
        w.call("edit", "edited", NEW)
        interrupt(w)
    started, answer = success(watch(store, launch)).split(b"\n", 1)
    _, thread, key, lean = started.decode().split()
    assert (thread, lean) == ("61", "0")
    reply, = parse(answer.decode()).rows
    assert reply[:2] == (61, key) and reply[3] == "idle"
    first, second = read(image(store)).transactions
    assert {"send_tickets", "messages", "live_turns", "reply_turns"} <= {op.table for op in first}
    assert not any(op.table == "send_tickets" for op in second)
    ticket, = rows(store, "send_tickets")
    turn, = rows(store, "reply_turns")
    assert ticket == (1, query[124:156].decode(), address[0], 0, 1, 61,
                      int.from_bytes(query[84:92], "little"), address[1].decode(),
                      "", query[4:68].decode(), turn[3], PAIRED.decode(), key), ticket
    fresh = target(store, turn=key)
    assert fresh[1] == address[1] and fresh[2]
    proof = resolve(store, query)
    assert proof[64:96] == key.encode()
    # A direct store build must leave unknown operations intact.
    original_log = image(store)
    if (ROOT / "plain-store").exists():
        refused(subprocess.run([ROOT / "plain-store", store, "compact"], capture_output=True,
                               timeout=10), b"unsupported table")
        assert image(store) == original_log
    compact(store)
    assert proof == resolve(store, query)
    # Simulate the last compaction interruption before log retirement.
    (store / "log.ktl").write_bytes(original_log)
    assert resolve(store, query) == proof and len(rows(store, "send_tickets")) == 1
    compact(store)
    assert proof == resolve(store, query)
    assert watch(store, launch).returncode and image(store) == MAGIC
    with window(store, address) as w:
        assert not packet(w, "dispatch") and packet(w, "probe") == query
        w.call("settle-watch", "stale", proof + announcement(key.encode()))
        w.call("settle", "stale", proof[:90])
        w.call("settle", "uncertain", proof[:-1] + b"!")
        w.call("settle", "reconciled", proof)
        w.call("settle", "stale", proof)
        assert w.bodies() == [NEW, b"", NEXT] and w.digest(w.rows[2][1]) == fresh[2]
    with window(store, address) as w:
        assert not w.state.phase and not w.state.running and w.bodies() == [NEW, b"", NEXT]
    print("handoff: committed watch, compact, lost acceptance and paused Rust sibling passed")


def populated_history(work):
    store, address = fixture(work, "ledger")
    peer = work / "ledger-peer"
    peer.write_text("""#!/usr/bin/python3 -I
from pathlib import Path
import sys
Path(__file__).with_suffix(".prompt").write_bytes(sys.stdin.buffer.read())
print('{"type":"result","subtype":"success","result":"final"}')
""")
    peer.chmod(0o700)
    saved = []
    # Identical text makes the stored prompt identity decisive.
    for _ in range(20):
        with window(store, address) as w:
            launch, query = release(w, PAIRED)
            interrupt(w)
        started, answer = success(watch(store, launch, peer)).split(b"\n", 1)
        expected = PAIRED
        if saved:
            history = (b"user: " + PAIRED + b"\nassistant: final\n") * min(len(saved), 16)
            expected = b"Conversation history for context:\n" + history + b"\nCurrent request:\n" + PAIRED
        assert peer.with_suffix(".prompt").read_bytes() == expected, len(saved)
        _, thread, key, lean = started.decode().split()
        reply, = parse(answer.decode()).rows
        assert (thread, lean) == ("61", "0") and reply[:2] == (61, key) and reply[3] == "idle"
        proof = resolve(store, query)
        assert proof[64:96] == key.encode()
        saved.append((launch, query, proof))
        with window(store, address) as w:
            w.call("settle", "reconciled", proof)
        assert success(run(store, "check-links")) == b"ok\n"
        address = target(store, turn=key, rust=False)
        if len(saved) in (16, 20):
            compact(store)
            assert success(run(store, "check-links")) == b"ok\n"
    for launch, query, proof in saved:
        assert resolve(store, query) == proof
        refused(launch_store(store, launch), b"already decided")
    tickets = rows(store, "send_tickets")
    assert len(tickets) == len(saved) and image(store) == MAGIC
    # A real turn from the right conversation still belongs to a different prompt.
    log = store / "log.ktl"
    for column, reason in ((12, b"mismatched send turn"), (1, b"duplicate logical key")):
        row = list(tickets[-1])
        row[column] = tickets[0][column]
        raw = MAGIC + record([Put("send_tickets", 1, tuple(row))])
        log.write_bytes(raw)
        refused(run(store, "check-links"), reason)
        refused(run(store, "edit", str(row[10]), data=b"changed"), reason)
        assert image(store) == raw
        log.write_bytes(MAGIC)
    assert success(run(store, "check-links")) == b"ok\n"
    assert rows(store, "send_tickets") == tickets
    print("handoff: 20 reconciled releases survived compaction, wrong turns and duplicates refused")


def refused(p, reason=b""):
    assert p.returncode and not p.stdout and reason in p.stderr, (p.args, p.stderr, p.stdout[:80])


def launch_store(store, launch, profile="Claude"):
    return run(store, "watch-release", "61", profile, data=launch[4:])


def sealed(work):
    store, address = fixture(work, "sealed")
    with window(store, address) as w:
        launch, query = release(w, FIRST)
        w.call("edit", "edited", NEW)
        interrupt(w)
    before = image(store)
    for bad in (query[:3], query[:-1], query+b"x", query[:-1]+b"!", launch):
        refused(run(store, "send-resolve", "61", data=bad))
    refused(launch_store(store, query))
    refused(launch_store(store, launch[:-1]+b"!"))
    refused(launch_store(store, launch, "Codex"))
    refused(run(store, "watch-release", "62", "Claude", data=launch[4:]))
    assert image(store) == before
    proof = resolve(store, query)
    assert proof[64:96] == bytes(32) and FIRST not in image(store)
    assert resolve(store, query) == proof
    compact(store)
    assert FIRST not in (store / "send_tickets.ktb").read_bytes()
    refused(launch_store(store, launch), b"already decided")
    assert not rows(store, "reply_turns") and image(store) == MAGIC
    with window(store, address) as w:
        w.call("settle", "recovered", resolve(store, query))
        assert w.bodies() == [NEW, b"", FIRST]
    print("handoff: sealed absence beats late launch and preserves overlapping typing")


def ordinary_turn(store, text=b"intervening"):
    _, key, prompt, *_ = accepted(run(store, "begin", "61", "Claude", data=text))
    accepted(run(store, "finish", "61", key, "assistant", "8", data=b"reply"))
    return key, prompt


def stale(work):
    store, address = fixture(work, "stale")
    with window(store, address) as w:
        launch, query = release(w, FIRST)
        key, prompt = ordinary_turn(store, FIRST)
        after = target(store, turn=key)
        before = image(store)
        refused(launch_store(store, launch), b"intervening turn")
        assert image(store) == before
        absent = resolve(store, query)
        w.call("settle-watch", "disagree", absent + announcement(b"0"*32))
        assert packet(w, "probe") == query
        w.call("settle", "recovered", absent)
    with window(store, after) as w:
        launch, query = release(w, NEXT)
        success(run(store, "edit", str(prompt), data=b"edited"))
        edited = target(store, turn=key, revision=1)
        assert after[1] != edited[1] and after[2] == edited[2]
        refused(launch_store(store, launch), b"destination changed")
        w.call("settle", "stale", absent)
        w.call("settle", "recovered", resolve(store, query))
    with window(store, edited) as w:
        launch, query = release(w, NEXT)
        result = success(launch_store(store, launch))
        turn = result[:32].decode()
        proof = resolve(store, query)
        assert proof[64:96] == turn.encode()
        other = (b"0" if turn[0] != "0" else b"1") + turn[1:].encode()
        w.call("settle-watch", "stale", proof)
        line = announcement(turn.encode(), b"1")
        for bad in (other, announcement(other), line.replace(b"61 ", b"62 ", 1),
                    line.replace(b"61 ", b"061 ", 1), b"?" + line[1:], line[:-1], line + b"x",
                    line[:-3] + b":1\n", line[:-2] + b"2\n", line[:-1] + b"!", line + line):
            w.call("settle-watch", "disagree", proof + bad)
        w.call("settle-watch", "uncertain", proof[:-1] + b"!" + line)
        assert packet(w, "probe") == query and not packet(w, "dispatch")
        w.call("settle-watch", "active", proof + line)
        accepted(run(store, "recover", "61", turn))
        completion = b"P3D1" + (61).to_bytes(8, "little") + turn.encode() + b"\x01"
        w.call("done", "receipt")
        w.call("error", "receipt")
        for bad in (completion[:-1], completion + b"x", b"?" + completion[1:],
                    completion[:4] + (62).to_bytes(8, "little") + completion[12:],
                    completion[:12] + other + b"\x01", completion[:-1] + b"\x04"):
            w.call("finish-watch", "invalid", bad)
        w.call("finish-watch", "idle", completion)
        w.call("finish-watch", "stale", completion)
    receipt = rows(store, "send_tickets")[-1]
    assert receipt[8] == edited[2].decode() and receipt[11:] == (NEXT.decode(), turn)
    success(run(store, "edit", str(receipt[10]), data=b"new text"))
    compact(store)
    assert resolve(store, query)[64:96] == turn.encode()
    assert rows(store, "send_tickets")[-1] == receipt
    refused(launch_store(store, launch), b"already decided")
    print("handoff: intervening identical prompt, edited context and immutable prompt evidence passed")


def damage(work):
    store, address = fixture(work, "damage")
    with window(store, address) as w:
        launch, query = release(w, FIRST)
        prior = (store / "send-count").read_bytes()
        key = success(launch_store(store, launch))[:32]
        interrupt(w)
    log = store / "log.ktl"
    original = image(store)
    for raw in (b"", MAGIC, original[:-1], original[:-1]+bytes([original[-1]^1]), original+b"torn"):
        log.write_bytes(raw)
        refused(run(store, "send-resolve", "61", data=query))
        refused(launch_store(store, launch))
        assert image(store) == raw
    log.write_bytes(original)
    # Crash after committing, before updating the count. The log wins.
    (store / "send-count").write_bytes(prior)
    assert resolve(store, query)[64:96] == key
    assert (store / "send-count").read_bytes() != prior
    accepted(run(store, "recover", "61", key.decode()))
    compact(store)
    for name in ("send_tickets.ktb", "sync-id", "send-count", "log.ktl", "reply_turns.ktb", "messages.ktb"):
        path = store / name
        saved = path.read_bytes()
        path.unlink()
        refused(run(store, "send-resolve", "61", data=query))
        path.write_bytes(saved[:-1]+bytes([saved[-1]^1]))
        refused(run(store, "send-resolve", "61", data=query))
        path.write_bytes(saved)
    with window(store, address) as w:
        assert w.state.phase == 4 and not packet(w, "dispatch")
        w.call("settle", "reconciled", resolve(store, query))
    print("handoff: lost, truncated, corrupt and rolled-back evidence remains uncertain")


def lost_watcher(work):
    for mode in ("desktop", "terminal"):
        store, address = fixture(work, "lost-" + mode)
        with window(store, address, mode) as w:
            launch, query = release(w)
            token = w.state.token
            w.queue(NEXT)
            w.call("edit", "edited", NEW)
            success(watch(store, launch))
            proof = resolve(store, query)
            after = target(store, turn=proof[64:96].decode())[2]
            w.call("settle-lost", "stale", proof, key=token+1)
            w.call("settle-lost", "uncertain", proof[:-1] + b"!")
            assert packet(w, "probe") == query and not packet(w, "dispatch")
            # Drop the reader before settlement. The first checkpoint must
            # include the paused queue even when the reply never arrives.
            w.child.stdout.close()
            w.child.stdin.write(frame("settle-lost+", w.now, 1, 61, token, route=0, data=proof))
            w.child.stdin.close()
            assert w.child.wait(timeout=10) != 0
        with window(store, address, mode) as w:
            assert w.bodies() == [NEW, b"", NEXT]
            assert not w.state.phase and not w.state.running and not w.state.retry
            assert w.digest(w.rows[2][1]) == after
            w.call("settle-lost", "stale", proof, key=token)
            assert not packet(w, "dispatch") and len(rows(store, "send_tickets")) == 1
    print("handoff: lost watcher and broken settlement reply kept the draft and paused siblings")


def competing(work):
    store, address = fixture(work, "competing")
    with window(store, address) as w:
        launch, query = release(w)
        cmd = [ROOT / "watch", ROOT, store, "61", "Claude", PROVIDER / "fixture.py", "6000", "bound"]
        # Give both watchers the same valid live packet. Only the winner
        # may receive launch authority, even after its thread lock goes away.
        with subprocess.Popen(cmd, stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                              stderr=subprocess.PIPE) as first:
            first.stdin.write(launch)
            first.stdin.close()
            second = watch(store, launch)
            first.wait(timeout=12)
            results = [(first.returncode, first.stdout.read()), (second.returncode, second.stdout)]
        assert sorted(code for code, _ in results) == [0, 2], results
        assert sum(out.startswith(b"started ") for _, out in results) == 1
        assert len(rows(store, "reply_turns")) == len(rows(store, "send_tickets")) == 1
        refused(watch(store, launch))
        w.call("settle", "active", resolve(store, query))
        w.call("done", "idle")
    for i in range(4):
        store, address = fixture(work, f"race{i}")
        with window(store, address) as w:
            launch, query = release(w)
            start = ([STORE, store, "watch-release", "61", "Claude"], launch[4:])
            seal = ([STORE, store, "send-resolve", "61"], query)
            (a, body_a), (b, body_b) = (start, seal) if i%2 else (seal, start)
            with subprocess.Popen(a, stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                                  stderr=subprocess.PIPE) as child:
                child.stdin.write(body_a)
                child.stdin.close()
                other = subprocess.run(b, input=body_b, capture_output=True, timeout=10)
                child.wait(timeout=10)
                first = subprocess.CompletedProcess(a, child.returncode, child.stdout.read(), child.stderr.read())
            saved, closed = (first, other) if i%2 else (other, first)
            proof = success(closed)
            assert proof == resolve(store, query)
            if saved.returncode:
                refused(saved, b"already decided")
                assert proof[64:96] == bytes(32) and not rows(store, "reply_turns")
                w.call("settle", "recovered", proof)
            else:
                assert success(saved)[:32] == proof[64:96]
                assert len(rows(store, "reply_turns")) == 1
                w.call("settle", "active", proof)
            assert len(rows(store, "send_tickets")) == 1
    print("handoff: duplicate watchers and four acceptance versus absence races passed")


def destinations(work):
    for name in ("Claude", "Codex", "Grok", "OpenCode"):
        store, address = fixture(work, f"target-{name}", name)
        with window(store, address) as w:
            launch, query = release(w, FIRST)
            turn = success(launch_store(store, launch, name))[:32].decode()
            assert target(store, name, turn)[2]
            w.call("settle", "active", resolve(store, query))
            assert rows(store, "send_tickets")[-1][11] == FIRST.decode()
    store, address = fixture(work, "mode")
    with window(store, address) as w:
        launch, query = release(w)
        change = Put("harness_modes", 1, (1, "claude", 1))
        (store / "log.ktl").write_bytes(image(store)+record([change]))
        assert target(store, rust=False)[1] != address[1]
        refused(launch_store(store, launch), b"destination changed")
        w.call("settle", "recovered", resolve(store, query))
    store, address = fixture(work, "long")
    with window(store, address, "terminal", 16) as w:
        text = FIRST + b"p" * (131072-len(FIRST))
        launch, query = release(w, text)
        success(launch_store(store, launch))
        proof = resolve(store, query)
        w.call("settle", "active", proof)
        compact(store)
        ticket, = rows(store, "send_tickets")
        assert ticket[3:5] == (1, 16) and ticket[11].encode() == text and resolve(store, query) == proof
    print("handoff: four profiles, mode change and a 131072-byte terminal prompt passed")


def collisions(work):
    store, address = fixture(work, "collision")
    other, _ = fixture(work, "other")
    with window(store, address) as w:
        launch, query = release(w, FIRST)
        interrupt(w)
    refused(launch_store(other, launch), b"wrong scope")
    refused(run(other, "send-resolve", "61", data=query), b"wrong scope")
    assert not rows(other, "send_tickets")
    key = success(launch_store(store, launch))[:32]
    proof = resolve(store, query)
    before = image(store)
    path = work / "private"
    file = private_file(path, workspace=address[0])
    refused(subprocess.run(args(path, workspace=address[0]), input=b"", capture_output=True,
                           timeout=5), b"wrong release protocol")
    original = decode(file.read_bytes())
    header, draft, job = original.rows
    # The real controller recomputes a valid checksum for each changed
    # checkpoint. A ticket alone cannot identify any of these requests.
    for column, value in ((8, job[8]-1), (9, "b"*64), (10, "1"*64), (14, FIRST.decode()+" ")):
        changed = job[:column] + (value,) + job[column+1:]
        file.write_bytes(encode(Table(original.columns, (header, draft, changed))))
        with window(store, address) as w:
            mismatch = packet(w, "probe")
            refused(run(store, "send-resolve", "61", data=mismatch), b"ticket conflict")
            w.call("settle", "stale", proof)
    file.write_bytes(encode(original))
    assert image(store) == before and resolve(store, query) == proof
    accepted(run(store, "recover", "61", key.decode()))
    with window(store, address) as w:
        w.call("settle", "reconciled", proof)
    # A manual receipt belongs to a different authority. Bound mode
    # cannot turn a missing manual ticket into an absence.
    with manual_window(path, "desktop", 1, address[0]) as w:
        w.hold(NEXT)
        w.release()
    refused(subprocess.run([*args(path, workspace=address[0]), "bound"], input=b"",
                           capture_output=True, timeout=5), b"wrong release protocol")
    print("handoff: cross-workspace, manual protocol and rehashed ticket collisions passed")


def interruption(work):
    store, address = fixture(work, "stop-before-dispatch")
    with window(store, address) as w:
        w.hold(FIRST)
        w.release()
        w.call("stop", "stopping")
        assert not packet(w, "dispatch")
        w.call("settle", "recovered", resolve(store, packet(w, "probe")))
        assert w.bodies() == [FIRST, b""] and not rows(store, "reply_turns")
    store, address = fixture(work, "interrupted")
    with window(store, address) as w:
        launch, query = release(w, FIRST)
        # Deny all 64 staging names just after the locked start commits.
        # A saved turn exists, but the watcher receives no launch authority.
        stages = [store / f".compact.{i}" for i in range(64)]
        for stage in stages:
            stage.touch()
        refused(launch_store(store, launch), b"stale compaction files")
        turn, = rows(store, "reply_turns")
        refused(run(store, "send-resolve", "61", data=query), b"stale compaction files")
        for stage in stages:
            stage.unlink()
        assert resolve(store, query)[64:96] == turn[1].encode()
        accepted(run(store, "recover", "61", turn[1]))
        refused(launch_store(store, launch), b"already decided")
        interrupt(w)
    with window(store, address) as w:
        w.call("settle", "reconciled", resolve(store, query))
    store, address = fixture(work, "broken-pipe")
    with window(store, address) as w:
        launch, query = release(w, FIRST)
        # Break the acknowledgement pipe before giving the child a request.
        with subprocess.Popen([STORE, store, "send-resolve", "61"], stdin=subprocess.PIPE,
                              stdout=subprocess.PIPE, stderr=subprocess.PIPE) as child:
            child.stdout.close()
            child.stdin.write(query)
            child.stdin.close()
            assert child.wait(timeout=10) != 0
        refused(launch_store(store, launch), b"already decided")
        compact(store)
        w.call("settle", "recovered", resolve(store, query))
        assert w.bodies() == [FIRST, b""]
    print("handoff: denied publication after commit and broken absence acknowledgement passed")


if __name__ == "__main__":
    with tempfile.TemporaryDirectory(dir=ROOT) as root:
        accepted_history(Path(root))
        populated_history(Path(root))
        sealed(Path(root))
        stale(Path(root))
        damage(Path(root))
        lost_watcher(Path(root))
        competing(Path(root))
        destinations(Path(root))
        collisions(Path(root))
        interruption(Path(root))
