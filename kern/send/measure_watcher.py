"""Time explicit offline delivery through the real watcher on two store builds."""
from hashlib import sha256
from multiprocessing import get_context
from pathlib import Path
import resource
import shutil
import subprocess
import sys
import tempfile
from time import monotonic_ns

from history_test import edited, measurements, prepare
from handoff import (MAGIC, PAIRED, ROOT, accepted, image, interrupt, parse, read,
                     release, success, window)
from measure_format import order

COLUMNS = ("target", "release", "accept", "complete", "resolve", "settle", "total", "cpu")


def dispatch(root, store, peer, launch):
    cmd = [root / "watch", root, store, "61", "Claude", peer, "12000", "bound"]
    with subprocess.Popen(cmd, stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                          stderr=subprocess.PIPE, bufsize=0) as child:
        assert child.stdin.write(launch) == len(launch)
        child.stdin.close()
        child.stdin = None
        announcement = child.stdout.readline()
        started = monotonic_ns()
        answer, errors = child.communicate(timeout=20)
        assert child.returncode == 0 and not errors, (announcement, errors)
    return started, announcement, answer


def observe(root, store, peer, address):
    cpu = resource.getrusage(resource.RUSAGE_CHILDREN)
    start = monotonic_ns()
    target = subprocess.run([root / "store", store, "send-target", "61", "Claude"],
                            input=b"", capture_output=True, timeout=15)
    ready = monotonic_ns()
    with window(store, address) as w:
        launch, query = release(w)
        interrupt(w)
    sent = monotonic_ns()
    started, announcement, answer = dispatch(root, store, peer, launch)
    completed = monotonic_ns()
    proof = success(subprocess.run([root / "store", store, "send-resolve", "61"],
                                   input=query, capture_output=True, timeout=15))
    resolved = monotonic_ns()
    with window(store, address) as w:
        w.call("settle", "reconciled", proof)
    settled = monotonic_ns()
    after = resource.getrusage(resource.RUSAGE_CHILDREN)
    used = after.ru_utime - cpu.ru_utime + after.ru_stime - cpu.ru_stime
    assert accepted(target) == (address[0], address[1].decode(), address[2].decode())
    turn = announcement.split()[2]
    assert announcement == b"started 61 " + turn + b" 0\n"
    assert proof[:64] == query[4:68] and proof[64:96] == turn and len(proof) == 160
    reply, = parse(answer.decode()).rows
    assert reply[:2] == (61, turn.decode()) and reply[3] == "idle"
    times = (start, ready, sent, started, completed, resolved, settled)
    return (*[b - a for a, b in zip(times, times[1:])], settled - start, round(used * 1e9))


def verify(root, store, before, address, measured):
    saved = image(store)
    assert saved.startswith(before)
    log = read(MAGIC + saved[len(before):])
    assert not log.torn
    first, second = log.transactions
    ticket, = [op.row for op in first if op.table == "send_tickets"]
    assert ticket[2] == address[0] and ticket[7:9] == (address[1].decode(), address[2].decode())
    assert ticket[11] == PAIRED.decode()
    assert [op.row for op in first if op.table == "messages"] == [
        (ticket[10], 61, "user", ticket[11], None)]
    assert [op.row for op in second if op.table == "messages"] == [
        (ticket[10] + 1, 61, "assistant", "final", None)]
    if measured:
        reply = ticket[10] + 1
        assert [op.row for op in second if op.table == "reply_context"] == [(reply, 23, 0)]
        assert [(op.row[1], op.row[2], op.row[-1]) for op in second if op.table == "reply_usage"] == [
            (reply, "a", 0), (reply, "π", None)]
        assert [op.row[1:] for op in second if op.table == "tool_details"] == [("a.rs", None, 1)]
    result = subprocess.run([root / "store", store, "check-links"], capture_output=True, timeout=15)
    assert success(result) == b"ok\n"


def sample_child(root, store, peer, address, pipe):
    values = observe(root, store, peer, address)
    # A fresh process has no earlier child peak, including fixture generation.
    peak = resource.getrusage(resource.RUSAGE_CHILDREN).ru_maxrss
    pipe.send((*values, peak))
    pipe.close()


def measured_sample(root, store, peer, address):
    ctx = get_context("fork")
    read_end, write_end = ctx.Pipe(duplex=False)
    with read_end, write_end:
        child = ctx.Process(target=sample_child, args=(root, store, peer, address, write_end))
        child.start()
        write_end.close()
        child.join(60)
        if child.is_alive():
            child.terminate()
            child.join()
            raise TimeoutError("watcher measurement")
        assert child.exitcode == 0, child.exitcode
        return read_end.recv()


def compare(work, roots, importer, starts, label, size, replay, mode):
    measured = mode == "--receipts"
    base, address, peer, ticket = prepare(work, importer, size, replay, tools=2 if measured else 0)
    if measured:
        measurements(work, base, importer, peer, size)
    if mode == "--mixed":
        address = edited(base, ticket)
    before = image(base)
    fields = [f"{k}_ns" for k in COLUMNS]
    if measured:
        fields.append("peak_kib")
    sample = measured_sample if measured else observe
    print(f"table {label} {{")
    print("sample first_side", *(f"{s}_{k}" for s in ("earlier", "current") for k in fields))
    for i, first in enumerate(starts):
        output = {}
        for side in (first, 1 - first):
            with tempfile.TemporaryDirectory(dir=work) as directory:
                store = shutil.copytree(base, Path(directory) / "copy")
                output[side] = sample(roots[side], store, peer, address)
                verify(roots[side], store, before, address, measured)
        if i >= 4:
            print(i - 3, first, *output[0], *output[1], flush=True)
    print("}")


def main():
    if sys.argv[5:] not in ([], ["--mixed"], ["--receipts"]) or len(sys.argv) < 5:
        raise SystemExit("usage: measure_watcher.py CURRENT SLOP_TREE IMPORTER EARLIER [--mixed | --receipts]")
    roots = (Path(sys.argv[4]).resolve(), ROOT.resolve())
    importer = Path(sys.argv[3]).resolve()
    print("table executables {\nbuild sha256 bytes")
    for i, root in enumerate(roots):
        for shared in ("durable", "watch", "provider", "receipt"):
            assert (root / shared).read_bytes() == (ROOT / shared).read_bytes()
        data = (root / "store").read_bytes()
        print(i, f'"{sha256(data).hexdigest()}"', len(data))
    print("}")
    starts = order(True)
    mode = sys.argv[5] if len(sys.argv) == 6 else ""
    cases = (("short", 32, 0), ("large", 16384, 0), ("replayed", 8192, 4096))
    if mode == "--receipts":
        cases = (("short", 32, 0), ("medium", 8192, 0), ("large", 65536, 0))
    for label, size, replay in cases:
        with tempfile.TemporaryDirectory() as directory:
            compare(Path(directory), roots, importer, starts, label, size, replay, mode)


if __name__ == "__main__":
    main()
