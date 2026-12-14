"""Turn imported Rust checkpoints into a small expected log, one delta per commit."""
from pathlib import Path
import os
import subprocess
import sys

sys.path.insert(0, os.environ["KERN_TREE"])
from forms.log import MAGIC, Delete, Put, apply, record
from forms.storage import decode, encode


def snapshot(directory):
    return {p.stem: p.read_bytes() for p in sorted(directory.glob("*.ktb"))}


def keyed(table):
    rows = {row[0]: row for row in table.rows}
    if len(rows) != len(table.rows):
        raise ValueError("revision fixtures require a unique first column")
    return rows


def delta(before, after):
    if before.keys() != after.keys():
        raise ValueError("table set changed during revision")
    for name, image in after.items():
        if before[name] == image:
            continue
        old, new = decode(before[name]), decode(image)
        if old.columns != new.columns:
            raise ValueError(f"{name} schema changed")
        left, right = keyed(old), keyed(new)
        for key in sorted(left.keys() - right.keys()):
            yield Delete(name, (key,))
        for key, row in right.items():
            if left.get(key) != row:
                yield Put(name, 1, row)


def freeze(work, importer, name_prefix):
    reference = work / "reference"
    data = work / "data"
    if name_prefix == "creation":
        data = data / "desktop"
    before = snapshot(reference / "store")
    calls = (reference / f"{name_prefix}s.txt").read_text().splitlines()
    steps = [0] + [i for i, line in enumerate(calls, 1) if line.endswith("\tok")]
    with (reference / f"{name_prefix}s.ktl").open("xb") as log:
        log.write(MAGIC)
        for i in steps:
            db = data / f"{name_prefix}-{i:02}.db"
            directory = work / db.stem
            subprocess.run([importer, db, directory], check=True, timeout=60)
            after = snapshot(directory)
            changes = list(delta(before, after))
            # The frozen deltas must also reproduce the exact KTB1 files
            # emitted by the Rust importer at every compaction boundary.
            names = {op.table for op in changes}
            tables = {name: decode(before[name]) for name in names}
            merged = apply(tables, [changes], dict.fromkeys(tables, 1))
            for name, table in merged.items():
                if encode(table) != after[name]:
                    raise ValueError(f"checkpoint {i} cannot reproduce {name}")
            log.write(record(changes))
            before = after


if __name__ == "__main__":
    for prefix in ("revision", "creation"):
        freeze(Path(sys.argv[1]), sys.argv[2], prefix)
