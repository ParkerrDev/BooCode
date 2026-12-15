"""Replay the terminal Rewind transaction without GTK or a real account."""
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
from struct import pack, unpack_from
import fcntl
import shutil
import subprocess
import sys
from tempfile import TemporaryDirectory

import delivery_test as delivery
from compare import B, DOWN, HERE, MAGIC, PAGE_DOWN, PAGE_UP, QUIT, TAB, synthetic
from editor_test import BEGIN, END, RELOAD, SHIFT_LEFT, saved
from forms.storage import decode, encode
from forms.table import Table, parse
from pty_test import read_until, window

sys.path.insert(0, str(HERE.parent))
from desktop import rewind_material_test as material
sys.path.append(str(HERE.parent / "store"))
from workspace_fixture import empty_conversations

BIN = Path(sys.argv[1]) / ".build"
REWIND = B + b"r"
CONFIRM = RELOAD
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
    empty_conversations(db)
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


def ui(root):
    app = root / "terminal"
    app.mkdir()
    (root / "desktop").symlink_to(HERE.parent / "desktop")
    shutil.copytree(BIN, app / ".build")
    for name in ("terminal.py", "transport.py"):
        shutil.copyfile(HERE / name, app / name)
    return app


def interactive(root, app):
    prompt = "first\x1b[2J\u202e 猫\\\n" + "middle\n"*7 + "last"
    db, private, _ = sample(root, "idle", "assistant", "second answer", prompt)
    original = store(db, "messages", 102)
    with window(app, db) as w:
        w.screen()
        commands = w.screen(b"\x0b", marker=b"Commands")
        assert all("Rewind" not in title for _, title in commands.values())
        w.screen(b"\x1b", marker=b"^Q quit")
        w.screen(REWIND+CONFIRM, marker=b"Reloaded")
        w.finish(0, QUIT)
    assert not list(private.iterdir())
    with window(app, "--edit", private, db) as w:
        w.screen()
        w.screen(TAB+b"sibling"+TAB+b"draft")
        panel = w.screen(b"\x0b", marker=b"Rewind last turn")
        assert "Rewind" in panel[12, 6][1]
        shown = w.screen(DOWN*3+b"\r"+CONFIRM, marker=b"^R Rewind")
        assert shown[0, 3][1] == r"| first\u{1b}[2J\u{202e} \u{732b}\\"
        assert "Completed" in shown[0, 0][1]
        w.screen(BEGIN+CONFIRM+QUIT+END, marker=b"^R Rewind")
        w.screen(CONFIRM*2, marker=b"^R Rewind")
        w.screen(b"\x03"+b"text"+CONFIRM)
        w.screen(REWIND, marker=b"^R Rewind")
        w.screen(b"\x1b")
        assert (db/"log.ktl").read_bytes() == MAGIC
        w.screen(SHIFT_LEFT+REWIND, marker=b"^R Rewind")
        w.screen(resize=(6, 45), marker=b"Resize to")
        w.screen(CONFIRM, marker=b"Resize to")
        w.screen(resize=(8, 56), marker=b"Read to the end")
        w.screen(CONFIRM, marker=b"Read to the end")
        w.screen(PAGE_DOWN*5, marker=b"Rows 4 to 6")
        w.screen(PAGE_UP, marker=b"Rows 1 to 3")
        w.screen(PAGE_DOWN, marker=b"Rows 4 to 6")
        w.screen(PAGE_DOWN+CONFIRM, marker=b"^R Rewind")
        assert (db/"log.ktl").read_bytes() == MAGIC
        branch = w.screen(CONFIRM, marker=b"New branch open")
        assert all("draft" not in text for _, text in branch.values() if text.startswith("> "))
        assert store(db, "layout").split() == [b"id", b"101", b"103"]
        assert store(db, "messages", 102) == original
        assert not parse(store(db, "messages", 103).decode()).rows
        w.screen(b"new")
        w.finish(0, QUIT)
    drafts = saved(private, db)
    assert drafts[101][-1] == "sibling" and drafts[102][-3:] == (5, 4, "draft")
    assert drafts[103][-1] == "new"
    with window(app, "--edit", private, db, "102") as w:
        assert b"\x1b[7mt\x1b[27m" in read_until(w.master, b"^Q quit")
        w.screen(b"!", marker=b"draf!")
        w.finish(0, QUIT)
    assert saved(private, db)[102][-1] == "draf!"
    assert b"draft" not in (db/"log.ktl").read_bytes()


def with_material(root, app):
    db, private, _ = sample(root, "idle", "assistant", "second answer", SINGLE[8])
    material.install(db)
    with window(app, "--edit", private, db) as w:
        w.screen()
        panel = w.screen(TAB+b"private"+REWIND, marker=b"^R Rewind")
        assert panel[0, 3][1] == "Branch keeps    3 files, 1 quote"
        assert panel[0, 4][1] == "Original only   2 files, 1 quote"
        assert panel[0, 5][1] == "| > earlier answer"
        assert all("archive:" not in text and "input.bin" not in text for _, text in panel.values())
        files = material.files(101)
        replace(db, "attachments", [(*files[0][:-1], b"\0\x01\xfe\0"), *files[1:]])
        w.screen(CONFIRM, marker=b"Rewind cancelled")
        assert (db/"log.ktl").read_bytes() == MAGIC
        replace(db, "attachments", files)
        w.screen(REWIND, marker=b"^R Rewind")
        w.screen(resize=(8, 56), marker=b"Rows 1 to 1")
        w.screen(PAGE_DOWN, marker=b"Rows 2 to 2")
        w.screen(PAGE_UP, marker=b"Rows 1 to 1")
        w.screen(CONFIRM, marker=b"Read to the end")
        w.screen(resize=(22, 120), marker=b"^R Rewind")
        w.screen(BEGIN+CONFIRM+END, marker=b"^R Rewind")
        assert (db/"log.ktl").read_bytes() == MAGIC
        w.screen(CONFIRM, marker=b"New branch open")
        w.finish(0, QUIT)
    assert store(db, "layout").split() == [b"id", b"103", b"102"]
    material.verify(lambda name: store(db, "table", name, 1))
    assert saved(private, db)[101][-1] == "private"
    assert b"private" not in (db/"log.ktl").read_bytes()


def stale(root, app):
    for row in FINAL:
        db, private, key = sample(root, *row[:4])
        with window(app, "--edit", private, db) as w:
            w.screen()
            w.screen(b"keep"+REWIND, marker=row[0].capitalize().encode())
            messages = list(decode((db/"messages.ktb").read_bytes()).rows)
            messages[-1] = (*messages[-1][:3], "late edit", None)
            replace(db, "messages", messages)
            w.screen(CONFIRM, marker=b"Rewind cancelled")
            assert (db/"log.ktl").read_bytes() == MAGIC
            w.screen(RELOAD, marker=b"Reloaded")
            w.screen(REWIND, marker=b"^R Rewind")
            with (private/f"send.{key}.desktop.16.lock").open("rb") as lock:
                fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
                w.screen(CONFIRM, marker=b"Rewind cancelled")
                w.screen(REWIND, marker=b"Rewind unavailable")
            w.screen(REWIND, marker=b"^R Rewind")
            w.screen(TAB)
            assert (db/"log.ktl").read_bytes() == MAGIC
            w.screen(TAB+REWIND, marker=b"^R Rewind")
            w.screen(CONFIRM, marker=b"New branch open")
            w.finish(0, QUIT)
        assert saved(private, db)[102][-1] == "keep"
        assert b"late edit" in store(db, "messages", 102)
        assert store(db, "layout").split() == [b"id", b"101", b"103"]


def delivered(root, app):
    delivery.BIN = BIN
    delivery.CLIENT = HERE.parent / "provider/fixture.py"
    db, private = delivery.fixture(root, "accepted")
    # The imported history includes unrelated running conversations.
    threads = decode((db/"threads.ktb").read_bytes()).rows
    replace(db, "threads", [(*r[:5], "idle", r[6]) if r[5] == "running" else r for r in threads])
    with window(app, *delivery.args(db, private)) as w:
        w.screen()
        w.screen(delivery.paste(delivery.PROMPT)+delivery.SEND, marker=b"Sending in")
        w.screen(REWIND, marker=b"Finish sends")
        delivery.wait(w, b"Completed")
        original = store(db, "messages", 62)
        assert b"final" in original
        w.screen(b"next"+REWIND, marker=b"^R Rewind")
        w.screen(b"\x03")
        w.screen(REWIND, marker=b"^R Rewind")
        w.screen(CONFIRM, marker=b"New branch open")
        assert store(db, "layout").split() == [b"id", b"61", b"63"]
        assert store(db, "messages", 62) == original
        w.screen(b"separate"+delivery.SEND, marker=b"Sending in")
        w.screen(delivery.STOP, marker=b"Cancelled")
        w.finish(0, QUIT)
    drafts = saved(private, db)
    assert drafts[62][-1] == "next" and drafts[63][-1] == "separate"
    assert len(delivery.rows(db, "send_tickets")) == 1


def full_layout(root, app):
    db, private, _ = sample(root, "idle", "assistant", "done", SINGLE[8])
    threads = decode((db/"threads.ktb").read_bytes()).rows
    extra = [(n, 1, None, f"Thread {n}", "Codex", "idle", None) for n in (103, 104)]
    replace(db, "threads", [*threads, *extra])
    replace(db, "panes", list(enumerate((101, 102, 103, 104))))
    with window(app, "--edit", private, db, "102", "101", "103", "104") as w:
        w.screen()
        w.screen(TAB+REWIND, marker=b"Rewind unavailable")
        w.finish(0, QUIT)
    assert (db/"log.ktl").read_bytes() == MAGIC
    with window(app, "--edit", private, db) as w:
        w.screen()
        w.screen(b"fourth"+TAB+b"first"+REWIND, marker=b"^R Rewind")
        shown = w.screen(CONFIRM, marker=b"New branch open")
        assert "105" in shown[0, 0][1] and shown[60, 20][1] == "> fourth"
        w.finish(0, QUIT)
    assert store(db, "layout").split() == [b"id", b"105", b"102", b"103", b"104"]
    assert saved(private, db)[101][-1] == "first"
    assert saved(private, db)[104][-1] == "fourth"


def interrupted(root, app):
    db, private, _ = sample(root, "idle", "assistant", "done", "x"*131072)
    program = app / ".build/rewind"
    native = program.with_name("native")
    program.rename(native)
    # A wrong sibling must never be acknowledged. Then let the real child
    # publish, but lose its success status before the viewer learns of it.
    program.write_text(f"#!{sys.executable} -I\n" + """
import os, subprocess, sys
from pathlib import Path
native = Path(__file__).with_name("native")
if sys.argv[2] == "review":
    os.execv(native, [native, *sys.argv[1:]])
if not native.with_name("lose").exists():
    source = sys.stdin.buffer
    n = int.from_bytes(source.read(4), "little")
    assert n > 131072 and len(source.read(n)) == n
    print("stage 2 102 100 103", flush=True)
    sys.exit(0)
subprocess.run([native, *sys.argv[1:]], check=True)
sys.exit(2)
""")
    program.chmod(0o700)
    args = delivery.args(db, private, child=HERE.parent / "provider/fixture.py", profile="Codex")
    with window(app, *args) as w:
        w.screen()
        w.screen(resize=(256, 512))
        for marker in (b"Rewind cancelled", b"Rewind unconfirmed"):
            w.screen(REWIND, marker=b"Read to the end")
            w.screen(PAGE_DOWN, marker=b"^R Rewind")
            w.screen(CONFIRM, marker=marker)
            if marker == b"Rewind cancelled":
                assert (db/"log.ktl").read_bytes() == MAGIC
                native.with_name("lose").touch()
        committed = (db/"log.ktl").read_bytes()
        assert store(db, "layout").split() == [b"id", b"101", b"103"]
        w.screen(REWIND, marker=b"Rewind unconfirmed")
        w.screen(b"never send"+delivery.SEND, marker=b"Rewind unconfirmed")
        w.finish(0, QUIT)
    assert (db/"log.ktl").read_bytes() == committed
    assert saved(private, db)[102][-1] == "never send"
    with window(app, "--edit", private, db) as w:
        assert "103" in w.screen()[60, 0][1]
        w.finish(0, QUIT)


with TemporaryDirectory(dir=BIN.parent) as directory:
    base = Path(directory)
    transaction(base, "idle", "assistant", "second answer", SINGLE[8], 1, 1)
    for number, row in enumerate(FINAL, 2):
        transaction(base, *row[:4], 2, number)
print("terminal Rewind: completed, stopped, failed, private locks, paused sends, cancelled commits and races")
with TemporaryDirectory(dir=BIN.parent) as directory:
    base = Path(directory)
    app = ui(base)
    interactive(base, app)
    stale(base, app)
    delivered(base, app)
print("terminal Rewind: keys, escaped review, pagination, isolated confirmation and original selection")
print("terminal Rewind: edited replies, competing locks, completed delivery and branch countdown undo")
with TemporaryDirectory(dir=BIN.parent) as directory:
    base = Path(directory)
    interrupted(base, ui(base))
print("terminal Rewind: full 128 KiB prompt, wrong pane proposal, lost acknowledgement and safe restart")
with TemporaryDirectory(dir=BIN.parent) as directory:
    base = Path(directory)
    full_layout(base, ui(base))
print("terminal Rewind: mismatched local order rejected and all four saved panes retained")
with TemporaryDirectory(dir=BIN.parent) as directory:
    base = Path(directory)
    with_material(base, ui(base))
print("terminal Rewind: Rust files and quotes, stale binary content and narrow review paging")
