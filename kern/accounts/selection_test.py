"""Drive the picker through independent processes against disposable Kern tables."""
from contextlib import ExitStack
import fcntl
from pathlib import Path
import shutil
import subprocess
import tempfile

from check import (HERE, TOOL, WORK, checkpoint, image, parse, profile,
                   request, rows, setup)
from recovery import pause, process
from replay import MAGIC, Put, Table, decode, encode, read, record, run
from turns import accepted, rejected
from writes import tables
from workspace_fixture import empty_conversations

NAME = "Café 工作"
STALE = b"Selection changed. Reopen the picker."
CHANGED = b"Provider changed. Reopen settings to see the latest values."
COLUMNS = "thread project version provider profile action last revision command enabled preset"
EFFECTS = ("threads thread_models thread_effort thread_speed thread_folders messages "
           "message_versions context_versions conversation_branches provider_transfers "
           "transfer_details prompt_models message_citations attachments prompts").split()


def reference():
    stages, errors = {}, []
    for line in (HERE / "reference/selection.out").read_text().splitlines():
        if line.startswith("@"):
            current = stages[line[1:]] = {key: [] for key in EFFECTS}
        elif line.startswith("!"):
            errors.append(line[1:].encode())
        else:
            key, row = line.split(" ", 1)
            current[key].append(row)
    return stages, errors


def expected(store, stage):
    result = {}
    for key, lines in STAGES[stage].items():
        columns = decode((store / f"{key}.ktb").read_bytes()).columns
        header = " ".join(columns)
        if key == "attachments":
            # Kern's table parser accepts text, while stored blobs render as hex.
            data = []
            for line in lines:
                prefix, blob = line.rsplit(" 0x", 1)
                row, = parse(header + "\n" + prefix + " ~").rows
                data.append((*row[:-1], bytes.fromhex(blob)))
            result[key] = Table(columns, tuple(data))
        else:
            result[key] = parse("\n".join([header, *lines]))
    return result


def seed(work, name):
    store, _ = setup(work, name)
    empty_conversations(store)
    for key, value in expected(store, "seed").items():
        (store / f"{key}.ktb").write_bytes(encode(value))
    request(store, "add", data=profile(NAME, "codex", ["exec"]))
    return store


def selected(store, thread):
    table = parse(request(store, "selection", str(thread)).decode())
    assert table.columns == tuple(COLUMNS.split())
    row, = table.rows
    assert row[0] == thread
    return row


def choose(store, thread, target):
    _, version, name, command, *_ = next(r for r in rows(store, "list") if r[2] == target)
    return ("assign", *map(str, selected(store, thread)[:8]), name, str(version), command)


def commit(store, args, dest, version):
    before = image(store)
    p = subprocess.run([TOOL, store, *args], input=b"", capture_output=True, timeout=15)
    assert accepted(p) == (dest, version)
    assert parse(p.stdout.decode()).columns == ("thread", "version")
    data = image(store)
    start = read(before).valid
    assert data.startswith(before[:start])
    log = read(MAGIC + data[start:])
    assert not log.torn and len(log.transactions) == 1
    touched = {op.table for op in log.transactions[0]}
    assert "provider_choices" in touched and touched <= {*EFFECTS, "provider_choices"}
    assert selected(store, dest)[2:4] == (version, args[-3])
    request(store, *args, error=STALE)


def comparison(retire):
    store = seed(WORK, f"picker-{retire}")
    tables(store, expected(store, "seed"))
    assert selected(store, 61) == (61, 3, 0, "Claude", 0, 1, 0, 0, "claude", 1, 1)
    assert selected(store, 62) == (62, 3, 0, "Claude", 0, 2, 102, 1, "claude", 1, 1)
    request(store, "hide", NAME, "1")
    for i, thread in enumerate((61, 62)):
        request(store, *choose(store, thread, NAME), error=ERRORS[i])
    request(store, "show", NAME, "2")
    for stage, thread, name, dest, version in (
        ("custom", 61, NAME, 61, 1), ("builtin", 61, "Codex", 61, 2),
        ("fork", 62, NAME, 63, 1), ("move", 63, "Codex", 63, 2),
        ("return", 63, "Claude", 63, 3),
    ):
        commit(store, choose(store, thread, name), dest, version)
        if retire:
            checkpoint(store)
        tables(store, expected(store, stage))
        if name == NAME:
            row = selected(store, dest)
            assert row[4] == 3 and row[8:] == ("codex", 1, 0)
            rejected(store, "begin", str(dest), NAME, data=b"synthetic",
                     reason="store: configured profile needs a compatible launcher")
        if dest == 63:
            assert selected(store, 62)[2:6] == (1, "Claude", 0, 2)
            assert selected(store, 63)[5:8] == (3, 104, 0)
    checkpoint(store)
    tables(store, expected(store, "return"))


def append(store, *ops):
    (store / "log.ktl").write_bytes(image(store) + record(ops))


def conflicts():
    store = seed(WORK, "conflicts")
    args = choose(store, 61, NAME)
    for i, bad in enumerate(("4", "1", "claude", "1", "2", "102", "1"), 2):
        request(store, *args[:i], bad, *args[i+1:], error=STALE)
    request(store, *args[:-1], "claude", error=CHANGED)
    request(store, *args[:-3], NAME.lower(), *args[-2:], error=b"")
    request(store, "selection", "9999", error=b"Query returned no rows")
    request(store, "update", NAME, "1", data=profile(NAME, "codex", ["changed"]))
    request(store, *args, error=CHANGED)
    commit(store, choose(store, 61, NAME), 61, 1)
    back = choose(store, 61, "Claude")
    request(store, "update", NAME, "2", data=profile(NAME, "claude"))
    request(store, *back, error=STALE)
    assert selected(store, 61)[8:] == ("claude", 1, 0)
    back = choose(store, 61, "Claude")
    request(store, "hide", NAME, "3")
    request(store, *back, error=STALE)
    assert selected(store, 61)[3:] == (NAME, 4, 1, 0, 0, "claude", 0, 0)
    rejected(store, "begin", "61", NAME, data=b"synthetic",
             reason="store: unknown or disabled turn provider")
    commit(store, choose(store, 61, "Claude"), 61, 2)
    checkpoint(store)
    request(store, *args, error=STALE)
    choice = choose(store, 62, "Codex")
    assert run(store, "edit", "101", "0", data=b"updated").returncode == 0
    request(store, *choice, error=STALE)
    choice = choose(store, 62, "Codex")
    append(store, Put("messages", 1, (103, 62, "error", "later", None)))
    request(store, *choice, error=STALE)
    choice = choose(store, 62, "Codex")
    assert run(store, "edit", "103", "0", data=b"corrected").returncode == 0
    request(store, *choice, error=STALE)


def restrictions():
    store, _ = setup(WORK, "restricted")
    args = choose(store, 61, "Codex")
    for row in ((61, 3, 1, "Child", "Claude", "idle", None),
                (61, 3, None, "Import", "Claude", "idle", "remote"),
                (61, 3, None, "Busy", "Claude", "running", None),
                (61, 3, None, "Failed", "Claude", "failed", None),
                (62, 3, 61, "Child", "Claude", "idle", None)):
        append(store, Put("threads", 1, row))
        assert selected(store, 61)[5] == 0
        request(store, *args, error=STALE)
        request(store, *choose(store, 61, "Codex"), error=ERRORS[2])
        (store / "log.ktl").write_bytes(MAGIC)
    for key, row in (("live_turns", (61, "busy", 0, 0)),
                     ("ci_owners", (1, "fixture", "check", 61)),
                     ("conversation_branches", (61, 1, 1, 1, 0, "branch"))):
        append(store, Put(key, 1, row))
        request(store, *args, error=STALE)
        assert selected(store, 61)[5] == 0
        (store / "log.ktl").write_bytes(MAGIC)
    assert not (store / "provider_choices.ktb").exists()
    request(store, "import", data=profile("Offline", "unavailable"))
    assert selected(store, 61)[3:] == ("Claude", -1, 1, 0, 0, None, 0, 0)
    commit(store, choose(store, 61, "Offline"), 61, 1)
    assert selected(store, 61)[8:] == ("unavailable", 1, 0)
    request(store, "resolve", "Offline", "1", "unavailable", error=b"Unsupported harness")
    rejected(store, "begin", "61", "Offline", data=b"only synthetic",
             reason="store: configured profile needs a compatible launcher")
    checkpoint(store)


def launch_boundary():
    store, _ = setup(WORK, "launcher")
    request(store, "add", data=profile(NAME))
    stale = choose(store, 61, NAME)
    commit(store, stale, 61, 1)
    rejected(store, "begin", "61", NAME, data=b"synthetic",
             reason="store: configured profile needs a compatible launcher")
    commit(store, choose(store, 61, "Claude"), 61, 2)
    checkpoint(store)
    request(store, *stale, error=STALE)
    assert selected(store, 61)[8:] == ("claude", 1, 1)
    thread, turn, _, provider, *_ = accepted(run(store, "begin", "61", "Claude", data=b"synthetic"))
    assert (thread, provider) == (61, "Claude")
    assert selected(store, 61)[5] == 0
    accepted(run(store, "recover", "61", turn))
    checkpoint(store)


def same_name():
    store = seed(WORK, "same")
    commit(store, choose(store, 62, "Claude"), 62, 1)
    checkpoint(store)
    # Choosing the provider default resets the model without a handoff.
    initial = expected(store, "seed")
    for name in ("thread_models", "thread_effort"):
        t = initial[name]
        initial[name] = Table(t.columns, tuple(r for r in t.rows if r[0] != 62))
    tables(store, initial)
    append(store, Put("provider_choices", 1, (62, 2**63 - 1)))
    request(store, *choose(store, 62, "Codex"), error=b"Provider choice version exhausted")


def unavailable_copy():
    store = seed(WORK, "copy")
    # Inspection and a blank change never need the archive of binary files.
    (store / "attachments.ktb").unlink()
    commit(store, choose(store, 61, NAME), 61, 1)
    request(store, *choose(store, 62, NAME), error=b"ktb: cannot open a table file")
    assert selected(store, 62)[2:4] == (0, "Claude")


def races():
    for thread in (61, 62):
        store = seed(WORK, f"choice-race-{thread}")
        old = selected(store, thread)
        before = image(store)
        args = [choose(store, thread, name) for name in (NAME, "Codex")]
        with ExitStack() as stack:
            lock = stack.enter_context((store / "lock").open("a"))
            fcntl.flock(lock, fcntl.LOCK_EX)
            writers = [stack.enter_context(process(TOOL, store, *a)) for a in args]
            reader = stack.enter_context(process(TOOL, store, "selection", str(thread)))
            fcntl.flock(lock, fcntl.LOCK_UN)
            assert sorted(p.wait(timeout=15) for p in writers) == [0, 2]
            assert sorted(p.stderr.read() for p in writers) == [b"", STALE + b"\n"]
            output, err = reader.communicate(timeout=15)
            assert reader.returncode == 0 and not err
            now = selected(store, thread)
            assert parse(output.decode()).rows in ((old,), (now,))
            assert now[2] == 1
            dest = 61 if thread == 61 else 63
            winner = next(i for i, p in enumerate(writers) if p.returncode == 0)
            assert selected(store, dest)[3] == args[winner][-3]
        assert len(read(MAGIC + image(store)[len(before):]).transactions) == 1
        checkpoint(store)


def torn():
    store = seed(WORK, "choice-torn")
    args = choose(store, 62, NAME)
    before = image(store)
    commit(store, args, 63, 1)
    path = store / "log.ktl"
    full = image(store)
    for size in (1, 11, 12, 13, (len(full)-len(before))//2, len(full)-len(before)-1):
        path.write_bytes(full[:len(before)+size])
        assert selected(store, 62)[2] == 0
        request(store, "selection", "63", error=b"Query returned no rows")
        tables(store, expected(store, "seed"))
        commit(store, args, 63, 1)
        assert image(store) == full
    path.write_bytes(full[:-1] + bytes([full[-1] ^ 1]))
    request(store, *args, error=b"store: suspect final record")
    rejected(store, "compact", reason="store: suspect final record")
    path.write_bytes(full)
    (store / "provider_choices.ktb").unlink()
    request(store, *args, error=b"store: missing provider table")
    rejected(store, "compact", reason="store: missing compaction table")


def interrupted(tool):
    # Stop on both sides of each rename as well as the file and directory syncs.
    for first, steps in ((True, 4), (False, 12)):
        for step in range(steps):
            with tempfile.TemporaryDirectory(dir=WORK) as directory:
                store, _ = setup(Path(directory), "choice-restart")
                args = choose(store, 61, "Codex")
                before = image(store)
                if not first:
                    commit(store, args, 61, 1)
                with process(tool, store, *(args if first else ("compact",))) as child:
                    pause(child, step)
                    child.kill()
                    child.wait(timeout=10)
                if first:
                    assert image(store) == before
                    assert selected(store, 61)[2:4] == (0, "Claude")
                    commit(store, args, 61, 1)
                assert selected(store, 61)[2:4] == (1, "Codex")
                checkpoint(store)
                assert selected(store, 61)[2:4] == (1, "Codex")


def fork_interruptions(tool):
    # Check every partial combination of old and new tables in install order.
    store = seed(WORK, "fork-restart")
    commit(store, choose(store, 61, NAME), 61, 1)
    commit(store, choose(store, 61, "Codex"), 61, 2)
    checkpoint(store)
    commit(store, choose(store, 62, NAME), 63, 1)
    tx, = read(image(store)).transactions
    count = len({op.table for op in tx})
    for index in range(count + 1):
        with tempfile.TemporaryDirectory(dir=WORK) as directory:
            copy = shutil.copytree(store, Path(directory) / "copy")
            with process(tool, copy, "compact") as child:
                pause(child, 4 * index + 2)
                child.kill()
                child.wait(timeout=10)
            assert selected(copy, 62)[2:4] == (1, "Claude")
            assert selected(copy, 63)[2:4] == (1, NAME)
            checkpoint(copy)
            tables(copy, expected(copy, "fork"))
            assert selected(copy, 63)[5:8] == (3, 104, 0)
            commit(copy, choose(copy, 63, "Claude"), 63, 2)


if __name__ == "__main__":
    STAGES, ERRORS = reference()
    comparison(False)
    comparison(True)
    conflicts()
    restrictions()
    launch_boundary()
    same_name()
    unavailable_copy()
    races()
    torn()
    interrupted(WORK / "interrupt")
    fork_interruptions(WORK / "interrupt")
    print("picker: Rust rows, profile and transcript changes, two races, torn appends and interruptions passed")
