"""Offline comparisons for native provider metadata. No provider is invoked."""
from contextlib import ExitStack
import fcntl
import os
from pathlib import Path
import struct
import subprocess
import sys
import tempfile

from build import HERE, source

sys.path.insert(0, str(HERE.parent / "store"))
from compact import compact, fixture
from receipts import begin, setup
from recovery import instrument, pause, process
from replay import MAGIC, Put, Table, apply, decode, encode, read, record, run
from turns import accepted, rejected
from writes import REF, image
from workspace_fixture import empty_conversations
from forms.table import parse

TOOL = sys.argv[3]
WORK = Path(os.environ["STORE_TMP"])
RUST = (HERE / "reference/profiles.out").read_bytes().splitlines()
ERRORS = [line[1:] for line in RUST if line.startswith(b"!")]
STAGES = {}
for line in RUST:
    if line.startswith(b"@"):
        step = line[1:].decode()
        STAGES[step] = []
    elif not line.startswith(b"!"):
        STAGES[step].append(line)
ADDED = b"=" + STAGES["added"][-1][2:] + b"\n"
UPDATED = b"=" + STAGES["updated"][-1][2:] + b"\n"
NAME = "Café"
TABLES = ("provider_profiles", "provider_args", "disabled")


def piece(value):
    if value is None:
        return b"-"
    raw = value.encode()
    return str(len(raw)).encode() + b":" + raw


def profile(name, command="codex", args=(), home=None, usage=None, label=None):
    argv = b"[" + b" ".join(map(piece, args)) + b"]"
    return b"=" + b" ".join((piece(name), piece(command), argv, piece(home),
                            piece(usage), piece(label))) + b"\n"


def request(store, *args, data=b"", error=None):
    before = image(store)
    result = subprocess.run([TOOL, store, *args], input=data, capture_output=True, timeout=15)
    if error is not None:
        assert result.returncode == 2 and not result.stdout and result.stderr, result
        if error:
            assert result.stderr == error + b"\n", result
        assert image(store) == before
    else:
        assert result.returncode == 0 and not result.stderr, result
        if args[0] in ("add", "import", "update", "hide", "show", "link-codex", "unlink-codex"):
            assert not result.stdout
            after = image(store)
            if after != before:
                prefix = before[:read(before).valid] or MAGIC
                assert after.startswith(prefix)
                log = read(MAGIC + after[len(prefix):])
                assert not log.torn and len(log.transactions) == 1
                assert {op.table for op in log.transactions[0]} <= set(TABLES)
        else:
            assert image(store) == before
    return result.stdout


def rows(store, *args):
    table = parse(request(store, *args).decode())
    assert table.columns == ("id", "version", "name", "command", "enabled", "supported", "lean")
    return table.rows


def snapshot(store, stage, versions):
    expected = STAGES[stage]
    assert request(store, "export") == b"=" + b"".join(line[2:] + b"\n" for line in expected)
    actual = rows(store, "list")
    assert tuple(row[1] for row in actual) == versions
    assert rows(store, "picker") == tuple(row for row in actual if row[4])
    for i, (row, line) in enumerate(zip(actual, expected, strict=True), 1):
        key, _, name, command, enabled, supported, lean = row
        assert (key, supported, lean) == (i, int(command in ("claude", "codex")), 0)
        assert line.startswith(b" ".join((str(enabled).encode(), piece(name), piece(command), b"[")))


def checkpoint(store):
    # Independent KTL1 replay, then compare every byte after ordinary store compaction.
    expected = {p.stem: p.read_bytes() for p in store.glob("*.ktb")}
    commits = read(image(store)).transactions
    touched = {op.table for tx in commits for op in tx}
    base = {name: decode(expected[name]) for name in touched}
    expected.update({name: encode(table) for name, table in
                     apply(base, commits, dict.fromkeys(touched, 1)).items()})
    compact(store)
    compact(store)
    assert image(store) == MAGIC
    assert {p.stem: p.read_bytes() for p in store.glob("*.ktb")} == expected


def rust():
    store = fixture(WORK, "rust", MAGIC)
    defaults = (0,) * 5
    snapshot(store, "defaults", defaults)
    assert not (store / "provider_args.ktb").exists()
    request(store, "add", data=ADDED)
    snapshot(store, "added", defaults + (1,))
    bad = [profile(name) for name in ("cOdEx", "CAFÉ", "bad/name", " ", "é" * 25)]
    bad += [profile("New", " "), profile("New", "opencode", home="/synthetic/a"),
            profile("New", usage="relative"), profile("New", label=" ")]
    for data, error in zip(bad, ERRORS[:9], strict=True):
        request(store, "add", data=data, error=error)
    request(store, "hide", "missing", "0", error=ERRORS[9])
    request(store, "hide", NAME, "1")
    before = image(store)
    request(store, "hide", NAME, "2")
    assert image(store) == before
    snapshot(store, "hidden", defaults + (2,))
    request(store, "resolve", NAME, "2", "codex", error=b"Provider is hidden")
    checkpoint(store)
    request(store, "update", NAME, "2", data=UPDATED)
    snapshot(store, "updated", defaults + (3,))
    request(store, "update", NAME, "2", data=ADDED, error=ERRORS[10])
    request(store, "update", NAME, "3", data=profile("Renamed"), error=ERRORS[11])
    request(store, "show", NAME, "3")
    snapshot(store, "shown", defaults + (4,))
    for _, _, name, *_ in rows(store, "picker")[:5]:
        request(store, "hide", name, "0")
    request(store, "hide", NAME, "4", error=ERRORS[12])
    snapshot(store, "last", (1,) * 5 + (4,))
    checkpoint(store)
    snapshot(store, "last", (1,) * 5 + (4,))
    assert request(store, "get", NAME, "4") == UPDATED
    for cmd in ("hide", "show", "get"):
        request(store, cmd, NAME, "3", error=ERRORS[10])
    request(store, "resolve", NAME, "1", "codex", error=ERRORS[10])
    request(store, "resolve", NAME, "4", "codex", error=b"Provider harness changed")
    assert run(store, "harness", "claude", "lean").returncode == 0
    assert rows(store, "resolve", NAME, "4", "claude") == ((6, 4, NAME, "claude", 1, 1, 1),)
    rejected(store, "thread", "1", "Claude", reason="No enabled profile named Claude")
    thread, = accepted(run(store, "thread", "1", NAME))
    rejected(store, "begin", str(thread), NAME, data=b"offline", reason="store: configured profile needs a compatible launcher")
    checkpoint(store)
    print("profiles: six Rust snapshots, 13 exact failures, versioned selection and visibility passed")


def imports():
    core = (HERE.parent / "core/reference/providers_file.out").read_bytes()
    for i in range(3):
        n = struct.unpack_from("<I", core)[0] + 4
        packet, core = core[:n], core[n:]
        store = fixture(WORK, f"import-{i}", MAGIC)
        request(store, "import", data=packet)
        request(store, "import", data=packet, error=b"Provider profiles already exist")
        checkpoint(store)
        assert request(store, "export") == packet[4:]
        assert all(row[1] == 1 for row in rows(store, "list"))
    store = fixture(WORK, "legacy", MAGIC)
    (store / "disabled.ktb").write_bytes(encode(Table(("rowid", "name"), ((9, NAME),))))
    request(store, "import", data=ADDED)
    assert rows(store, "picker") == ()
    request(store, "show", NAME, "1")
    assert rows(store, "picker")[0][2] == NAME
    request(store, "add", data=profile("ΟΣ", "custom", ["\n ]", "", '"', "\\"]))
    request(store, "add", data=profile("ος"), error=ERRORS[0])
    request(store, "resolve", "ΟΣ", "1", "custom", error=b"Unsupported harness")
    assert request(store, "get", "ΟΣ", "1") == profile("ΟΣ", "custom", ["\n ]", "", '"', "\\"])
    checkpoint(store)


def bounds():
    store = fixture(WORK, "bounds", MAGIC)
    many = b"=" + b"".join(profile(str(i), args=[""] * 64)[1:] for i in range(64))
    for data in (b"", b"=", ADDED[:-1], ADDED+b"x", b"=1:\xff", b"=1:\xff 5:codex [] - - -\n",
                 b"=99999999:x", b"=3:Bad 1:x [", profile("a", "b\0"), profile("b", args=["\0"]),
                 profile("bad", args=[""] * 65), profile("bad", args=["x"*4097]),
                 profile("bad", "x"*4097), profile("bad", home="relative"), profile("a", label="x"*129),
                 many + profile("extra")[1:], b"=" + b"x"*1048582):
        request(store, "import", data=data, error=b"")
    assert not (store / "provider_args.ktb").exists()
    request(store, "import", data=many)
    assert len(rows(store, "list")) == 64
    request(store, "add", data=ADDED, error=b"Use 1 to 64 providers")
    checkpoint(store)
    assert request(store, "export") == many
    store = fixture(WORK, "size", MAGIC)
    home = "/" + "a"*(1048576-108)
    request(store, "import", data=profile("x", home=home+"a"), error=b"Profiles exceed 1 MiB")
    request(store, "import", data=profile("x", home=home))
    checkpoint(store)
    assert request(store, "export") == profile("x", home=home)
    print("profiles: core import, Unicode duplicates, optional fields, 64 profiles, 4096 args and 1 MiB passed")


def selection():
    store, _ = setup(WORK, "selection")
    request(store, "add", data=ADDED)
    for row in rows(store, "picker"):
        _, version, name, command, *_ = row
        assert rows(store, "resolve", name, str(version), command) == (row,)
    args, _ = begin(store)
    accepted(run(store, "recover", "61", args[2]))
    for version, changed in enumerate((profile("Claude"), profile("Claude", "claude", ["-p", "x"]),
                                       profile("Claude", "claude", ["-p"], home="/synthetic/a"))):
        request(store, "update", "Claude", str(version), data=changed)
        rejected(store, "begin", "61", "Claude", data=b"offline",
                 reason="store: configured profile needs a compatible launcher")
    request(store, "update", "Claude", "3", data=profile("Claude", "claude", ["-p"]))
    checkpoint(store)
    begin(store)
    store = fixture(WORK, "alias", MAGIC)
    empty_conversations(store)
    for path in (REF / "harness").glob("*.ktb"):
        if path.stem != "harness_modes":
            (store / path.name).write_bytes(path.read_bytes())
    request(store, "import", data=profile("Work", "codex"))
    threads = decode((store / "threads.ktb").read_bytes())
    row = next(r for r in threads.rows if r[0] == 1)
    (store / "log.ktl").write_bytes(image(store) + record([Put("threads", 1, (*row[:4], "Work", *row[5:]))]))
    assert run(store, "harness", "codex", "lean").returncode == 0
    assert accepted(run(store, "first-request", "1", "2"))[-2:] == ("codex", 1)
    request(store, "update", "Work", "1", data=profile("Work", "claude"))
    assert accepted(run(store, "first-request", "1", "2"))[-2:] == ("claude", 0)
    rejected(store, "thread", "1", "Codex", reason="No enabled profile named Codex")
    checkpoint(store)


def concurrent():
    for action in ("hide", "add", "update"):
        store = fixture(WORK, action, MAGIC)
        args = {"hide": ("hide", "Codex", "0"), "update": ("update", NAME, "1"), "add": ("add",)}[action]
        data = {"hide": b"", "update": UPDATED, "add": ADDED}[action]
        if action == "update":
            request(store, "add", data=ADDED)
        before = rows(store, "list")
        with ExitStack() as stack:
            lock = stack.enter_context((store / "lock").open("a"))
            fcntl.flock(lock, fcntl.LOCK_EX)
            writers = [stack.enter_context(process(TOOL, store, *args)) for _ in range(2)]
            reader = stack.enter_context(process(TOOL, store, "list"))
            for writer in writers:
                writer.stdin.write(data)
                writer.stdin.close()
            fcntl.flock(lock, fcntl.LOCK_UN)
            assert sorted(p.wait(timeout=15) for p in writers) == [0, 2]
            expected = ERRORS[0 if action == "add" else 10]
            assert sorted(p.stderr.read() for p in writers) == [b"", expected + b"\n"]
            output, err = reader.communicate(timeout=15)
            assert reader.returncode == 0 and not err
            assert parse(output.decode()).rows in (before, rows(store, "list"))
        assert len(read(image(store)).transactions) == 1 + int(action == "update")
        checkpoint(store)
    print("profiles: preset safety, alias modes and three competing writer pairs passed")


def torn():
    store = fixture(WORK, "torn", MAGIC)
    path = store / "log.ktl"
    request(store, "add", data=ADDED)
    complete = image(store)
    for cut in (5, 15, 16, 17, len(complete)//2, len(complete)-1):
        path.write_bytes(complete[:cut])
        snapshot(store, "defaults", (0,) * 5)
        request(store, "hide", NAME, "1", error=ERRORS[9])
        request(store, "add", data=ADDED)
        assert image(store) == complete
    path.write_bytes(complete[:-1] + bytes([complete[-1] ^ 1]))
    request(store, "add", data=ADDED, error=b"store: suspect final record")
    rejected(store, "compact", reason="store: suspect final record")
    path.write_bytes(complete + record([Put("provider_args", 1, (4096, "orphan"))]))
    request(store, "list", error=b"store: orphan provider arguments")
    rejected(store, "compact", reason="store: orphan provider arguments")
    path.write_bytes(complete)
    checkpoint(store)


def interruptions():
    tool = instrument(WORK, source())
    for first, total in ((True, 8), (False, 16)):
        for step in range(total):
            with tempfile.TemporaryDirectory(dir=WORK) as temp:
                store = fixture(Path(temp), "restart", MAGIC)
                if first:
                    assert run(store, "harness", "codex", "default").returncode == 0
                    before = image(store)
                    assert before != MAGIC
                    command = ("hide", "Claude", "0")
                else:
                    request(store, "add", data=ADDED)
                    request(store, "hide", NAME, "1")
                    request(store, "update", NAME, "2", data=UPDATED)
                    command = ("compact",)
                with process(tool, store, *command) as child:
                    pause(child, step)
                    child.kill()
                    child.wait(timeout=10)
                if first:
                    assert image(store) == before
                    snapshot(store, "defaults", (0,) * 5)
                    request(store, *command)
                    assert rows(store, "list")[1][4] == 0
                else:
                    snapshot(store, "updated", (0,) * 5 + (3,))
                checkpoint(store)
    print("profiles: six torn appends, damaged data and 24 interrupted replacements passed")


if __name__ == "__main__":
    rust()
    imports()
    bounds()
    selection()
    concurrent()
    torn()
    interruptions()
