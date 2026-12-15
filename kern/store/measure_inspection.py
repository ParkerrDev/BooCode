"""Time inspection and compaction on distinct 128-byte attachments, Linux only."""
from hashlib import sha256, shake_256
from pathlib import Path
import os
import shutil
import sys
from tempfile import TemporaryDirectory, TemporaryFile
from time import monotonic_ns

from forms.log import MAGIC, Delete, Put, record
from forms.storage import encode
from forms.table import Table
from inspect_test import COLUMNS, HERE, TABLE, render, row
from measure_format import order


def timed(program, store, command, expected):
    with TemporaryFile() as output:
        argv = [program, str(store), *command]
        actions = [(os.POSIX_SPAWN_DUP2, output.fileno(), 1)]
        start = monotonic_ns()
        pid = os.posix_spawn(program, argv, {}, file_actions=actions)
        waited, status, usage = os.wait4(pid, 0)
        elapsed = monotonic_ns() - start
        assert pid == waited and status == 0, (program, command, status)
        output.seek(0)
        assert output.read() == expected
        return elapsed, round((usage.ru_stime + usage.ru_utime) * 1e9)


def measure(store, programs, starts, name, contents):
    rows = tuple(row(i, data) for i, data in enumerate(contents, 1))
    raw = encode(Table(COLUMNS, rows))
    updated = row(2, b"edited")
    frame = MAGIC + record([Delete("attachments", (1,)), Put("attachments", 1, updated)])
    final = (updated, *rows[2:])
    compacted = encode(Table(COLUMNS, final))
    path, log = store / "attachments.ktb", store / "log.ktl"
    for command in (TABLE, ("compact",)):
        reading = command == TABLE
        expected = render(final) if reading else b""
        print(f"table {name}_{command[0]} {{")
        print("sample earlier_ns earlier_cpu_ns current_ns current_cpu_ns")
        for i, first in enumerate(starts):
            pair = {}
            for side in (first, 1-first):
                path.write_bytes(raw)
                log.write_bytes(frame)
                pair[side] = timed(programs[side], store, command, expected)
                assert path.read_bytes() == (raw if reading else compacted)
                assert log.read_bytes() == (frame if reading else MAGIC)
            if i >= 4:
                print(i-3, *pair[0], *pair[1], flush=True)
        print("}")


def main():
    programs = sys.argv[1:3]
    print("table builds {\nside bytes sha256")
    for i, program in enumerate(programs):
        raw = Path(program).read_bytes()
        print(i, len(raw), f'"{sha256(raw).hexdigest()}"')
    print("}")
    starts = order(True)
    with TemporaryDirectory(dir=os.environ["STORE_TMP"]) as folder:
        store = shutil.copytree(HERE / "reference/store", Path(folder) / "store")
        keys = range(8192)
        measure(store, programs, starts, "varied", (shake_256(str(i).encode()).digest(128) for i in keys))
        measure(store, programs, starts, "counter", (b"x"*120 + f"{i:08}".encode() for i in keys))


if __name__ == "__main__":
    main()
