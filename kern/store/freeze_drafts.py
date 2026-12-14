"""Normalize only random IDs and wall-clock deadlines in Rust checkpoints."""
from pathlib import Path
import re
import subprocess
import sys
import time

from freeze_revisions import MAGIC, decode, delta, encode, record, snapshot
from forms.table import Table


NAMES = ("project_drafts", "draft_families", "draft_undo")


def normalize(tables, names, earliest, latest):
    # Label each immutable ID by the sequence where it first appeared.
    # Moving the ID to a tombstone must preserve the original label.
    for seq, _, key, _ in tables["project_drafts"].rows:
        assert re.fullmatch("[0-9a-f]{32}", key)
        names.setdefault(key, f"{seq:032x}")
    assert len(set(names.values())) == len(names)
    result = {}
    for name, table in tables.items():
        rows = []
        for row in table.rows:
            cells = []
            for column, value in zip(table.columns, row, strict=True):
                if column in ("draft", "original", "replacement", "family") and value is not None:
                    value = names[value]
                if column == "expires":
                    assert earliest <= value - 600 <= latest, value
                    value = 600
                cells.append(value)
            rows.append(tuple(cells))
        result[name] = Table(table.columns, tuple(rows))
    return result


def page_ids(text, names):
    return re.sub(r'"([0-9a-f]{32})"', lambda m: '"' + names[m[1]] + '"', text)


def freeze(work, importer):
    reference = work / "reference"
    data = work / "data/saves"
    before = snapshot(reference / "store")
    lines = (data / "draft-calls").read_text().splitlines()
    names, cases = {}, []
    earliest = int((data / "draft-00.db").stat().st_mtime) - 1
    with (reference / "drafts.ktl").open("xb") as log:
        log.write(MAGIC)
        for i, line in enumerate(["setup\t\tok", *lines]):
            command, body, result = line.split("\t")
            changed = False
            if result == "ok":
                db = data / f"draft-{i:02}.db"
                directory = work / db.stem
                subprocess.run([importer, db, directory], check=True, timeout=60)
                after = snapshot(directory)
                tables = {n: decode(after[n]) for n in NAMES}
                normal = normalize(tables, names, earliest, int(time.time()))
                after.update({n: encode(t) for n, t in normal.items()})
                changes = list(delta(before, after))
                assert all(c.table in NAMES for c in changes)
                if changes:
                    log.write(record(changes))
                    changed = True
                before = after
            if i:
                args = " ".join(names.get(a, a) for a in command.split())
                cases.append(f"{args}\t{body}\t{result}\t{int(changed)}\n")
    (reference / "drafts.txt").write_text("".join(cases))
    (reference / "drafts.out").write_text(page_ids((data / "draft-pages").read_text(), names))


if __name__ == "__main__":
    freeze(Path(sys.argv[1]), sys.argv[2])
