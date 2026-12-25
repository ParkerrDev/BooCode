"""The ninth queue slot belongs to recovery. Pass a directory containing durable."""
from tempfile import TemporaryDirectory
from pathlib import Path

from desktop_queue_test import FILES, PREV, ROUTE, checksum_tool, panel, snapshot

TAIL = [(f"queued {i}".encode(), None) for i in range(8)]
ORIGINAL = b"wrong thread"


def seed(p):
    p.active()
    for text, _ in TAIL:
        p.call("queue-text+", "queued", text + ROUTE + PREV, route=64, after=64)
    p.call("pause+", "paused", key=p.state.version)
    p.call("done+", "idle")
    assert not p.state.running and not p.state.phase and p.rows[2:] == TAIL


def start(p, files):
    verb = "first-files+" if files else "first-input+"
    p.call(verb, "invalid", (files or b"") + b"bad\x00" + ROUTE + PREV, route=64, after=64, arg=p.state.draft)
    assert p.rows[0] == (b"", None)
    p.call(verb, "save", (files or b"") + ORIGINAL + ROUTE + PREV, route=64, after=64, arg=p.state.draft)
    p.call("saved+", "held")
    assert p.state.phase == 2 and p.state.count == 8 and not p.state.running
    assert p.rows[1:] == [(ORIGINAL, files), *TAIL]
    return p.state.token


def review_only(p, files):
    assert not p.state.phase and not p.state.running and p.state.count == 9
    assert p.rows[2:] == [(ORIGINAL, files), *TAIL]
    p.call("resume+", "review", key=p.state.version)
    assert not p.state.phase and not p.state.running and p.state.count == 9
    p.call("edit+", "edited", b"new draft", key=p.state.draft)
    p.call("first+", "blocked", ROUTE+PREV, route=64, after=64, arg=p.state.draft)
    assert p.rows == [(b"new draft", None), (b"", None), (ORIGINAL, files), *TAIL]


def occupied(path, checksum, files, killed):
    with panel(path, checksum) as p:
        seed(p)
        token = start(p, files)
        before = snapshot(path).read_bytes()
        p.call("edit+", "busy", b"must not replace held input", key=p.state.draft)
        assert snapshot(path).read_bytes() == before
        if not killed:
            p.call("cancel+", "cancelled")
            assert p.state.retry == token
        p.crash()
    with panel(path, checksum) as p:
        p.call("inspect", "view")
        assert p.rows[0] == (ORIGINAL, files) and p.rows[2:] == TAIL
        assert p.state.retry == token and not p.state.running and not p.state.phase
        before = snapshot(path).read_bytes()
        p.call("view", "view")
        p.call("shelve+", "busy", key=p.state.draft, arg=p.state.version)
        p.call("first-park+", "stale", key=token+1)
        assert snapshot(path).read_bytes() == before
        if files is not None:
            p.thread = 42
            p.active()
            p.queue(b"duplicate sibling", files, expected="duplicate")
            p.thread = 41
            p.call("inspect", "view", key=0)
        p.call("first-park+", "settled", key=token)
        review_only(p, files)
        p.crash()
    with panel(path, checksum) as p:
        p.call("inspect", "view")
        assert p.rows[0] == (b"new draft", None)
        review_only(p, files)
    print("PASS ninth slot, review-only, two restarts, files", bool(files), "killed", killed)


if __name__ == "__main__":
    with TemporaryDirectory() as d:
        root = Path(d)
        checksum = checksum_tool(root)
        for files in (None, FILES):
            for killed in (False, True):
                occupied(root / f"case-{bool(files)}-{killed}", checksum, files, killed)
