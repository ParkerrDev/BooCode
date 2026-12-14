"""Replay the terminal Rewind transaction without GTK or a real account."""
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
from struct import pack, unpack_from
import fcntl
import subprocess
import sys
from tempfile import TemporaryDirectory

from compare import HERE, MAGIC, synthetic
from forms.storage import decode, encode
from forms.table import Table, parse

BIN = Path(sys.argv[1]) / ".build"
REFERENCE = HERE.parent / "desktop/reference"
FINAL = parse((REFERENCE / "rewind_final.kn").read_text()).rows
SUCCESS, SINGLE = parse((REFERENCE / "rewind.kn").read_text()).rows
COLUMNS = tuple("format workspace client window serial pane thread kind position route "
                "predecessor ticket follow waiting text".split())


def store(db, *args):
    return subprocess.check_output([BIN/"store", db, *map(str, args)], timeout=10)


def replace(db, name, rows):
    path = db / (name + ".ktb")
    path.write_bytes(encode(Table(decode(path.read_bytes()).columns, tuple(rows))))


def sample(root, status, role, reply, prompt):
    db = synthetic(root, status)
    (db/"log.ktl").write_bytes(MAGIC)
    private = root / (status + "-private")
    private.mkdir(mode=0o700)
    replace(db, "threads", [(101, 1, None, "Parser", "Codex", "idle", None),
                            (102, 1, None, "Second", "Codex", status, None)])
    replace(db, "panes", [(0, 101), (1, 102)])
    replace(db, "messages", [(50001, 101, "user", "keep this", None),
                             (50002, 101, "assistant", "earlier answer", None),
                             (50003, 101, "user", SUCCESS[8], None),
                             (50004, 101, "assistant", "done", None),
                             (50005, 102, "user", prompt, None),
                             (50006, 102, role, reply, None)])
    replace(db, "reply_turns", [(1, "prior", 101, 50001, 50002, 0, 0),
                                (2, "latest", 101, 50003, 50004, 0, 0),
                                (3, "single", 102, 50005, 50006, 0, 0)])
    replace(db, "context_versions", [(101, 2)])
    replace(db, "message_versions", [(50002, 2)])
    return db, private, store(db, "workspace-id").decode().strip()


def command(scope, slot, proof=None, ack=b"\x01", *, refused=False):
    db, private, key = scope
    prompt = 50001 + slot*2
    args = [BIN/"rewind", db, "review" if proof is None else "confirm",
            str(slot), str(prompt), "0", str(prompt+1), "0", "101", "102", private, key]
    packet = b"" if proof is None else pack("<I", len(proof)) + proof + ack
    p = subprocess.run(args, input=packet, capture_output=True, timeout=8)
    if refused:
        assert p.returncode and p.stderr, p
        return p.stderr
    assert not p.returncode and not p.stderr, p.stderr
    if proof is not None:
        assert 0 < len(p.stdout)-4 == unpack_from("<I", p.stdout)[0] < 1048576
        return
    header, payload = p.stdout.split(b"\n", 1)
    branch, state, n = map(int, header.split())
    proof = payload[n:]
    assert proof.startswith(b"table rewind {\n") and 0 < n <= 131072
    return branch, state, payload[:n].decode(), proof


def private_checks(scope, proof):
    db, private, key = scope
    original = (db/"log.ktl").read_bytes()
    for client, slot in (("desktop", 1), ("terminal", 16)):
        stem = f"send.{key}.{client}.{slot}"
        with (private/(stem+".lock")).open("rb") as lock:
            fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
            assert b"Close delivery" in command(scope, 1, proof, refused=True)
        path = private/(stem+".ktb")
        path.touch(mode=0o600)
        base = (2, key, client, slot, 1)
        header = base + (0, 0, 0, 0, "", "", "", 0, 0, "")
        draft = base + (1, 101, 1, 0, "", "", "", 0, 0, "private")
        for kind in (2, 3):
            row = base + (1, 101, kind, 1, "", "", "", 0, 0, "pending")
            path.write_bytes(encode(Table(COLUMNS, (header, draft, row))))
            assert b"pending sends" in command(scope, 1, proof, refused=True)
        path.write_bytes(b"corrupt")
        command(scope, 1, proof, refused=True)
        path.write_bytes(encode(Table(COLUMNS, (header, draft))))
        assert command(scope, 1)[-1] == proof
    assert (db/"log.ktl").read_bytes() == original


def transaction(root, status, role, reply, prompt, slot, state):
    scope = sample(root, status, role, reply, prompt)
    db, private, key = scope
    original = store(db, "messages", 100+slot)
    branch, actual, text, proof = command(scope, slot)
    assert branch == 103 and actual == state and text == (SUCCESS[8] if slot == 1 else prompt)
    if slot == 1:
        private_checks(scope, proof)
    before = (db/"log.ktl").read_bytes()
    command((db, private, "0"*32), slot, proof, refused=True)
    command(scope, slot, proof[:-1], refused=True)
    command(scope, slot, proof, ack=b"", refused=True)
    command(scope, slot, proof, ack=b"\x02", refused=True)
    assert (db/"log.ktl").read_bytes() == before
    sessions = {p: p.read_bytes() for p in private.glob("*.ktb")}
    with ThreadPoolExecutor(max_workers=2) as workers:
        def submit():
            try:
                command(scope, slot, proof)
            except AssertionError as error:
                if not any(word in str(error) for word in ("Close delivery", "Workspace changed")):
                    raise
                return False
            return True
        assert sum(f.result() for f in [workers.submit(submit) for _ in range(2)]) == 1
    order = [101, 102]
    order[slot-1] = branch
    assert store(db, "layout").decode().split() == ["id", *map(str, order)]
    assert store(db, "messages", 100+slot) == original
    copied = parse(store(db, "messages", branch).decode()).rows
    assert len(copied) == (SUCCESS[-1] if slot == 1 else SINGLE[-1])
    assert [r[1:3] for r in copied] == [r[1:3] for r in parse(original.decode()).rows[:-2]]
    assert all(path.read_bytes() == data for path, data in sessions.items())
    assert b"Workspace changed" in command(scope, slot, proof, refused=True)


with TemporaryDirectory(dir=BIN.parent) as directory:
    base = Path(directory)
    transaction(base, "idle", "assistant", "second answer", SINGLE[8], 1, 1)
    for number, row in enumerate(FINAL, 2):
        transaction(base, *row[:4], 2, number)
print("terminal Rewind: completed, stopped, failed, private locks, paused sends, cancelled commits and races")
