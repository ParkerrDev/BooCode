"""Exercise restart with a text follow-up queued after release, before acceptance."""

from pathlib import Path
from tempfile import TemporaryDirectory

from desktop_queue_test import (
    FILES,
    OTHER,
    ROUTE,
    checksum_tool,
    decode,
    panel,
    snapshot,
)


def scenario(path, checksum, files, accepted):
    key = b"original"
    row = b"early"
    with panel(path, checksum) as p:
        p.call("bind", "view", key=0)
        p.call(
            "first-files+" if files else "first-input+",
            "save",
            (files or b"") + key + ROUTE,
            route=64,
            arg=p.state.draft,
        )
        query = p.release(b"")
        p.call("queue-text+", "busy", row + ROUTE, route=64)
        assert p.packet("dispatch").endswith(key)
        p.call("queue-text+", "queued", row + ROUTE, route=64)
        assert p.rows[1:] == [(key, files), (row, None)]
        before = snapshot(path).read_bytes()
        p.call("queue-text+", "invalid", row + ROUTE, key=p.state.token + 1, route=64)
        p.queue(b"denied", OTHER, expected="busy")
        p.call("edit+", "busy", b"denied", key=p.state.draft)
        assert snapshot(path).read_bytes() == before
        p.crash()
    with panel(path, checksum) as p:
        p.call("inspect", "view")
        assert p.rows[1:] == [(key, files), (row, None)]
        assert not p.packet("dispatch") and p.packet("probe") == query
        p.call("queue-text+", "busy", row + ROUTE, route=64)
        receipt = b"c" * 32 if accepted else bytes(32)
        p.call(
            "settle-lost+",
            "reconciled" if accepted else "recovered",
            p.proof(query, receipt),
        )
        assert p.rows[2:] == [(row, None)] and not p.state.running
        assert p.rows[0] == ((b"", None) if accepted else (key, files))
        record = decode(snapshot(path).read_bytes()).rows[-1]
        assert record[13] == 0
        assert bool(record[10]) == accepted, record
        if not accepted:
            p.call("first-park+", "settled", key=p.state.retry)
        p.crash()
    with panel(path, checksum) as p:
        p.call("inspect", "view")
        assert p.rows[2:] == (
            [(row, None)] if accepted else [(key, files), (row, None)]
        )
        assert not p.state.running and not p.state.phase
    print("PASS restart and settled early row", bool(files), accepted)


if __name__ == "__main__":
    with TemporaryDirectory() as tmp:
        root = Path(tmp)
        checksum = checksum_tool(root)
        for files in (None, FILES):
            for accepted in (False, True):
                scenario(root / f"{bool(files)}-{accepted}", checksum, files, accepted)
