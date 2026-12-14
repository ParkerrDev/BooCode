"""Freeze each Rust start, finish and interrupted restart across all imported tables."""
from pathlib import Path
import re
import subprocess
import sys
import time

from freeze_revisions import MAGIC, decode, delta, encode, record, snapshot
from forms.table import Table


def normalize(tables, ids, earliest, latest):
    for row, key, *_ in tables["reply_turns"].rows:
        assert re.fullmatch("[0-9a-f]{32}", key)
        assert ids.setdefault(key, f"{row:032x}") == f"{row:032x}"
    assert len(set(ids.values())) == len(ids)
    result = {}
    for name, table in tables.items():
        rows = []
        for row in table.rows:
            values = dict(zip(table.columns, row, strict=True))
            if "turn" in values:
                values["turn"] = ids[values["turn"]]
            if name == "reply_usage":
                assert earliest <= values["at"] <= latest
                values["at"] = 1
            if name == "reply_turns" and values["reply"] is not None:
                assert 0 <= values["elapsed_ms"] <= 4294967295
                values["elapsed_ms"] = 37
            rows.append(tuple(values.values()))
        result[name] = Table(table.columns, tuple(rows))
    return result


def freeze(work, importer):
    reference = work / "reference"
    data = work / "data/turns"
    before = snapshot(reference / "store")
    ids = {}
    earliest = int((data / "turn-00.db").stat().st_mtime) - 1
    count = len((reference / "turns.txt").read_text().splitlines())
    files = [data / f"turn-{i:02}.db" for i in range(2 * count + 1)]
    with (reference / "turns.ktl").open("xb") as log:
        log.write(MAGIC)
        for i, db in enumerate([*files, data / "restart/recovered.db"]):
            directory = work / db.stem
            subprocess.run([importer, db, directory], check=True, timeout=60)
            after = snapshot(directory)
            changing = ("live_turns", "reply_turns", "reply_usage")
            normal = normalize({n: decode(after[n]) for n in changing}, ids, earliest, int(time.time()))
            after.update({n: encode(t) for n, t in normal.items()})
            # The fixture's added project lives solely in the temporary directory.
            for name in ("projects", "folder_identities"):
                table = decode(after[name])
                rows = list(table.rows)
                row = rows.pop()
                assert str(work / "project") in str(row)
                if name == "projects":
                    rows.append((3, "Turn fixture", '["/synthetic/turn"]', None))
                else:
                    rows.append((2, 3, "/synthetic/turn", "synthetic"))
                after[name] = encode(Table(table.columns, tuple(rows)))
            # run_prepared records a separate diagnostic after finish has committed.
            if i >= 10:
                incident, = decode(after["incidents"]).rows
                assert incident[3:7] == ("Provider", "Turn failed", None, 62)
                after["incidents"] = before["incidents"]
            if i == 2 * count:
                interrupted = before
            if i == 2 * count + 1:
                before = interrupted
            changes = list(delta(before, after))
            assert changes
            log.write(record(changes))
            before = after


if __name__ == "__main__":
    freeze(Path(sys.argv[1]), sys.argv[2])
