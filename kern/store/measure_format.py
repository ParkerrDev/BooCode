"""Pair each store operation with the same call on an identical imported workspace."""
from hashlib import sha256
import os
from random import Random
from pathlib import Path
import shutil
from statistics import median
import subprocess
import sys
from tempfile import TemporaryDirectory
from time import monotonic_ns

REF = Path(__file__).resolve().parent / "reference"


def contents(db):
    return {path.name: path.read_bytes() for path in db.iterdir()}


def history():
    # One shared KTL1 image for both sides. Opening a pane layout must
    # validate committed changes even to tables the command never reads.
    sys.path.insert(0, os.environ["SLOP_TREE"])
    from forms.log import MAGIC, Put, record
    frames = []
    for i in range(160):
        rows = [Put("analysis_cache", 1, (i*100+j+1, f"lookup-{i}-{j}", "a"*200)) for j in range(100)]
        frames.append(record(rows))
    return MAGIC + b"".join(frames)


def history_search():
    from forms.log import MAGIC, Put, record
    from forms.storage import decode, encode
    from forms.table import Table

    columns = decode((REF / "store/messages.ktb").read_bytes()).columns
    marker = "p3-final-message-32768"
    rows = tuple((i, 2, "user" if i % 2 else "assistant",
                  marker if i == 32768 else f"line {i}", None) for i in range(1, 32769))
    frames = [record([Put("messages", 1, row) for row in rows[i:i+128]])
              for i in range(16384, 32768, 128)]
    yield "search_image", marker, encode(Table(columns, rows)), None
    yield "search_replay", marker, encode(Table(columns, rows[:16384])), MAGIC + b"".join(frames)


def write_history():
    """Keep the original owners, prior edits and references in both layouts."""
    from forms.log import MAGIC, Put, record
    from forms.storage import decode, encode
    from forms.table import Table

    base = decode((REF / "store/messages.ktb").read_bytes())
    extra = tuple((i, 1, "user" if i % 2 else "assistant", f"line {i}", None)
                  for i in range(base.rows[-1][0] + 1, 32769))
    rows = base.rows + extra
    assert len(rows) == 32768
    frames = [record([Put("messages", 1, row) for row in rows[i:i+128]])
              for i in range(16384, 32768, 128)]
    yield "image", encode(Table(base.columns, rows)), None
    yield "replay", encode(Table(base.columns, rows[:16384])), MAGIC + b"".join(frames)


def measure(program, root, args, expected, log, messages=None):
    with TemporaryDirectory(dir=root) as path:
        db = shutil.copytree(REF / "store", Path(path) / "workspace")
        (db / "lock").touch(mode=0o600)
        if messages:
            (db / "messages.ktb").write_bytes(messages)
        if log:
            (db / "log.ktl").write_bytes(log)
        before = contents(db)
        request = b"Revised text" if args[0] == "edit" else b""
        start = monotonic_ns()
        result = subprocess.run([program, db, *args], input=request, env={}, capture_output=True,
                                timeout=5, check=True)
        elapsed = monotonic_ns() - start
        assert result.stdout == expected and not result.stderr, result
        after = contents(db)
        if args[0] in ("save-layout", "edit", "thread"):
            prior = before.pop("log.ktl", b"KTL1")
            saved = after.pop("log.ktl")
            assert saved.startswith(prior) and len(saved) > len(prior)
        if args[0] == "save-layout":
            opened = subprocess.run([program, db, "workspace"], env={}, input=b"",
                                    capture_output=True, timeout=5, check=True)
            assert opened.stdout == (REF / "workspace-grid.out").read_bytes() and not opened.stderr
        if args[0] in ("edit", "thread"):
            # Use the current verifier for both sets of saved tables.
            opened = subprocess.run([sys.argv[3], db, "check-links"], env={}, input=b"",
                                    capture_output=True, timeout=5, check=True)
            assert opened.stdout == b"ok\n" and not opened.stderr
        assert before == after
        return elapsed, contents(db)


def order(shuffle):
    starts = [0, 1] * 16
    if shuffle:
        # Balance each eight-pair block while breaking the two-pair period.
        rng = Random(1)
        for offset in range(0, len(starts), 8):
            block = starts[offset:offset+8]
            rng.shuffle(block)
            starts[offset:offset+8] = block
        print("table order {\nsample first_build")
        for i, first in enumerate(starts, 1):
            print(i, first)
        print("}")
    return (0, 1, 0, 1, *starts)


def workload(programs, root, args, expected, log, messages=None, *, starts):
    for i, first in enumerate(starts):
        trials = {}
        for side in (first, 1 - first):
            trials[side] = measure(programs[side], root, args, expected, log, messages)
        assert trials[0][1] == trials[1][1], "saved files changed"
        if i >= 4:
            yield i - 3, trials[0][0], trials[1][0]


def regular_cases():
    log = history()
    print("table history {\nbytes sha256")
    print(len(log), '"' + sha256(log).hexdigest() + '"')
    print("}")
    cases = [
        ("layout", ("layout",), b"id\n2\n11\n", None, None),
        ("logged_layout", ("layout",), b"id\n2\n11\n", log, None),
        ("workspace", ("workspace",), (REF / "workspace.out").read_bytes(), None, None),
        ("save_layout", ("save-layout", "13", "21", "5", "2"), b"", None, None),
    ]
    if sys.argv[4:]:
        for name, marker, messages, frames in history_search():
            cases.append((name, ("find", marker), b"id\n2\n", frames, messages))
            if sys.argv[4] == "--links" and frames:
                cases.append(("common", ("find", "LINE 2"), b"id\n2\n", frames, messages))
    if sys.argv[4:] == ["--links"]:
        cases.append(("new_thread", ("thread", "1", "Codex"), b"id\n61\n", None, None))
        cases.append(("edit", ("edit", "1"), b"", None, None))
    return cases


def write_cases():
    sys.path.insert(0, os.environ["SLOP_TREE"])
    operations = (("edit", ("edit", "1"), b""),
                  ("child", ("thread", "1", "Codex", "1"), b"id\n61\n"),
                  ("root", ("thread", "1", "Codex"), b"id\n61\n"))
    cases = []
    original = (REF/"store/messages.ktb").read_bytes()
    print("table histories {\nlayout image_bytes image_sha256 log_bytes log_sha256")
    for label, messages, frames in [("short", original, None), *write_history()]:
        data = frames or b""
        print(f'"{label}" {len(messages)} "{sha256(messages).hexdigest()}" '
              f'{len(data)} "{sha256(data).hexdigest()}"')
        for name, args, expected in operations:
            cases.append((f"{name}_{label}", args, expected, frames, messages))
    print("}")
    return cases


def main():
    options = sys.argv[4:]
    if len(sys.argv) < 4 or options not in ([], ["--messages"], ["--links"], ["--writes"], ["--writes", "--shuffle"]):
        raise SystemExit("usage: measure_format.py TEMP_DIR EARLIER_STORE CURRENT_STORE "
                         "[--messages|--links|--writes [--shuffle]]")
    root, *programs = map(Path, sys.argv[1:4])
    assert root.is_dir() and all(p.is_file() for p in programs)
    print("table executables {\nbuild sha256 bytes")
    for index, program in enumerate(programs):
        data = program.read_bytes()
        print(index, '"' + sha256(data).hexdigest() + '"', len(data))
    print("}")
    cases = write_cases() if "--writes" in options else regular_cases()
    starts = order("--shuffle" in options)
    for name, args, expected, frames, messages in cases:
        rows = list(workload(programs, root, args, expected, frames, messages, starts=starts))
        print(f"table {name} {{\nsample before_ns after_ns")
        for row in rows:
            print(*row)
        print("}")
        for i in (1, 2):
            times = sorted(row[i] for row in rows)
            print(name, i - 1, "median", median(times), "p95", times[30], file=sys.stderr)


if __name__ == "__main__":
    main()
