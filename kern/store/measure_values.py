"""Measure native compaction on matched copies. Time only the child process."""
from hashlib import sha256
import os
from pathlib import Path
import shutil
import subprocess
import sys
from tempfile import TemporaryDirectory
from time import monotonic_ns

sys.path.insert(0, os.environ["SLOP_TREE"])
from forms.log import MAGIC, Put, read, record
from forms.storage import decode, encode
from forms.table import Table


REF = Path(__file__).resolve().parent / "reference"


def payloads():
    yield "revisions", None, None, (REF / "revisions.ktl").read_bytes()
    for name, count, fields in (
        ("messages", 32768, lambda i: (2, "assistant", f"reply {i}", None)),
        ("reply_usage", 20000, lambda i: (i, "m", "codex", i, i, None, 0, i, None, i)),
        ("prompt_models", 4096, lambda i: ("Codex", None, ("é" if i % 2 else "β") * 256)),
    ):
        columns = decode((REF / "store" / f"{name}.ktb").read_bytes()).columns
        rows = tuple((i, *fields(i)) for i in range(1, count+1))
        log = MAGIC + record([Put(name, 1, (count+1, *fields(count+1)))])
        yield name, f"{name}.ktb", encode(Table(columns, rows)), log


def samples(store, tools, log):
    names = {store / f"{op.table}.ktb" for frame in read(log).transactions for op in frame}
    earlier = {path: path.read_bytes() for path in names}
    expected = None
    journal = store / "log.ktl"
    for trial in range(36):
        elapsed = [0, 0]
        for side in (trial % 2, 1 - trial % 2):
            for path, data in earlier.items():
                path.write_bytes(data)
            journal.write_bytes(log)
            start = monotonic_ns()
            result = subprocess.run([tools[side], store, "compact"], check=True, env={},
                                    capture_output=True, timeout=30)
            elapsed[side] = monotonic_ns() - start
            assert not result.stdout and not result.stderr and journal.read_bytes() == MAGIC
            final = {path: path.read_bytes() for path in names}
            if expected is None:
                expected = final
                assert final != earlier
            assert final == expected
        if trial >= 4:
            yield trial-3, *elapsed


def main():
    if len(sys.argv) != 3:
        raise SystemExit("usage: measure_values.py EARLIER_STORE CURRENT_STORE")
    tools = [Path(name).resolve() for name in sys.argv[1:]]
    print("table executables {\nbuild sha256 bytes")
    for i, path in enumerate(tools):
        data = path.read_bytes()
        print(i, '"' + sha256(data).hexdigest() + '"', len(data))
    print("}")
    with TemporaryDirectory() as folder:
        for name, image, payload, log in payloads():
            store = shutil.copytree(REF / "store", Path(folder) / name)
            if image:
                (store / image).write_bytes(payload)
            print(f"table {name} {{\nsample before_ns after_ns")
            for row in samples(store, tools, log):
                print(*row)
            print("}")


if __name__ == "__main__":
    main()
