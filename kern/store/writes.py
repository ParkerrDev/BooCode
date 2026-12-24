"""Run Rust's frozen writes on imported tables, checking every durable change."""
import fcntl
import os
import shutil
import subprocess
import tempfile
from pathlib import Path

from replay import HERE, STORE, apply, decode, read, record, render, run

REF = HERE / "reference"


def image(store):
    path = store / "log.ktl"
    return path.read_bytes() if path.exists() else b""


def request(store, args, body, accepted=True, output=b"", changed=True):
    before = image(store)
    p = run(store, *args, data=body)
    assert (p.returncode == 0) == accepted and p.stdout == output, (args, p.returncode, p.stderr)
    after = image(store)
    if not accepted or not changed:
        assert after == before, args
        return
    log = read(after)
    assert not log.torn and len(log.transactions) == len(read(before).transactions) + 1
    assert after.endswith(record(log.transactions[-1]))


def tables(store, expected):
    for name, table in expected.items():
        p = run(store, "table", name, "1")
        assert p.returncode == 0 and p.stdout == render(table).encode(), (name, p.stderr)


def frozen(store, stage):
    # refresh compares all tables after reimport and retains just the changes.
    expected = {p.stem: decode(p.read_bytes()) for p in (REF / stage).glob("*.ktb")}
    log = read(image(store))
    touched = {op.table for tx in log.transactions for op in tx}
    assert touched == set(expected), touched ^ set(expected)
    base = {n: decode((store / f"{n}.ktb").read_bytes()) for n in expected}
    assert apply(base, log.transactions, dict.fromkeys(base, 1)) == expected
    tables(store, expected)
    # A second replay over already updated KTB1 files is idempotent.
    for name in expected:
        shutil.copyfile(REF / stage / f"{name}.ktb", store / f"{name}.ktb")
    tables(store, expected)
    return base


def edits(store):
    first = None
    for line in (REF / "edits.txt").read_text().splitlines():
        call, data = line.split(":")
        status, command, key = call.split()
        body = bytes.fromhex(data)
        request(store, [command, key], body, status == "ok")
        if status == "ok" and first is None:
            first = image(store), body
            assert '"first 😀  "' in run(store, "threads").stdout.decode()
    for name in ("threads", "2", "8", "18"):
        args = ["threads"] if name == "threads" else ["messages", name]
        answer = run(store, *args)
        assert answer.returncode == 0 and answer.stdout == (REF / f"edited-{name}.out").read_bytes()
    return first, frozen(store, "edited")


def titles(store):
    # Project the Rust edit sequence onto just Store::title.
    for line in (REF / "edits.txt").read_text().splitlines():
        call, data = line.split(":")
        status, _, key = call.split()
        if status == "ok":
            thread = {"17": "18", "7": "8"}.get(key, "2")
            request(store, ["title", thread, key], bytes.fromhex(data), changed=key in ("2", "17"))
    request(store, ["title", "9999", "2"], b"missing", changed=False)
    request(store, ["title", "2", "2"], b"bad\0", False)
    assert all(op.table == "threads" for tx in read(image(store)).transactions for op in tx)
    tables(store, {"threads": decode((REF / "edited/threads.ktb").read_bytes())})


def inserts(store):
    for table in (REF / "edited").glob("*.ktb"):
        shutil.copyfile(table, store / table.name)
    for line in (REF / "inserts.txt").read_text().splitlines():
        key, role, data, result = line.split(" ", 3)
        accepted = result != "reject"
        request(store, ["message", "2", key, role], bytes.fromhex(data), accepted,
                (result + "\n").encode() if accepted else b"", result.endswith(" 1"))
    for args, data in [(("9999", "other", "user"), b"missing"),
                       (("1", "incoming", "user"), b"conflict"),
                       (("2", "bad", "unknown"), b"role"),
                       (("2", "nul", "user"), b"a\0b"),
                       (("2", "incoming", "user"), b"x" * 2097153)]:
        request(store, ["message", *args], data, False)
    answer = run(store, "messages", "2")
    assert answer.returncode == 0 and answer.stdout == (REF / "inserted-2.out").read_bytes()
    assert set(frozen(store, "inserted")) == {"messages", "prompts"}


def torn(store, first, base):
    complete, body = first
    path = store / "log.ktl"
    for i in range(len(complete)):
        path.write_bytes(complete[:i])
        tables(store, base if i in (0, 3, 15, len(complete) - 1) else {"revisions": base["revisions"]})
    request(store, ["edit", "3"], b"busy", False)
    request(store, ["edit", "2"], body)
    assert image(store) == complete
    path.write_bytes(complete + complete[4:-1])
    request(store, ["edit", "2"], body, False)
    request(store, ["edit", "2"], b"next")
    assert image(store).startswith(complete)
    damage = bytearray(image(store))
    damage[16] ^= 1
    path.write_bytes(damage)
    request(store, ["edit", "2"], b"broken", False)


def boundaries(store):
    for key, size in (("2", 131072), ("7", 131072), ("60", 2097152)):
        request(store, ["edit", key], b"x" * (size + 1), False)
        request(store, ["edit", key], b"\xf0\x90", False)
        request(store, ["edit", key], b"x" * size)
        request(store, ["edit", key], b"x" * size, False)
    # A producer can leave the pipe open. Reject a known oversize body
    # immediately and keep the stale-version check ahead of validation.
    before = image(store)
    for args, reason in (
        (["edit", "60"], b"Enter a reply up to 2 MiB"),
        (["edit", "60", "-1"], b"Message changed on another client"),
        (["message", "2", "oversize", "user"], b"Message exceeds 2 MiB"),
    ):
        with subprocess.Popen([STORE, store, *args], stdin=subprocess.PIPE,
                              stdout=subprocess.PIPE, stderr=subprocess.PIPE) as p:
            p.stdin.write(b"x" * 2097153)
            p.stdin.flush()
            try:
                status = p.wait(timeout=5)
            except subprocess.TimeoutExpired:
                p.kill()
                raise AssertionError(f"{args} waited for EOF after the body limit") from None
            assert status == 2 and not p.stdout.read() and p.stderr.read().startswith(reason), args
        assert image(store) == before


def wait_for_writer(store, first):
    # Publish a competing edit while this editor waits. It must see the
    # committed body when it gets the lock and reject the duplicate edit.
    complete, body = first
    with (store / "lock").open("a+b") as held:
        fcntl.flock(held, fcntl.LOCK_EX)
        p = subprocess.Popen([STORE, store, "edit", "2"], stdin=subprocess.PIPE,
                             stdout=subprocess.PIPE, stderr=subprocess.PIPE)
        try:
            p.communicate(body, timeout=0.2)
            raise AssertionError("editor did not wait for exclusive access")
        except subprocess.TimeoutExpired:
            (store / "log.ktl").write_bytes(complete)
        finally:
            fcntl.flock(held, fcntl.LOCK_UN)
    out, err = p.communicate(timeout=15)
    assert p.returncode == 2 and not out and b"unchanged" in err and image(store) == complete


def concurrent(store):
    # An unlocked read before taking the lock would allow duplicate successes.
    procs = [subprocess.Popen([STORE, store, "edit", "2"], stdin=subprocess.PIPE,
                              stdout=subprocess.PIPE, stderr=subprocess.PIPE) for _ in range(6)]
    for p in procs:
        p.stdin.write(b"same")
        p.stdin.close()
    assert sum(p.wait(timeout=15) == 0 for p in procs) == 1
    assert len(read(image(store)).transactions) == 1


def main():
    with tempfile.TemporaryDirectory(dir=os.environ["STORE_TMP"]) as work:
        def fresh(name):
            return shutil.copytree(REF / "store", Path(work) / name)

        first, base = edits(fresh("edits"))
        titles(fresh("titles"))
        inserts(fresh("inserts"))
        torn(fresh("torn"), first, base)
        boundaries(fresh("limits"))
        wait_for_writer(fresh("locked"), first)
        concurrent(fresh("race"))
        print(f"writes: {len(base)} edited tables, titles and inserts match Rust, replay, truncations, limits and race passed")


if __name__ == "__main__":
    main()
