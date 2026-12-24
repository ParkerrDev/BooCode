"""Compare the native editor transfer with the previous desktop implementation."""
import errno
import fcntl
import gc
import os
import random
import sys
from pathlib import Path
from struct import pack, pack_into, unpack_from

import host
from host import editor_transfer
from search import Cell, CHANGED, Parked


def split_state(state, threads):
    # Preserve each native block verbatim, including the typing group,
    # directed selection, visual affinity and the entire redo tail.
    if not 48 <= len(state) <= 262296 + 4208744:
        raise ValueError("Invalid editor state.")
    end, count = unpack_from("<II", state)
    if count != len(threads) or not 40 <= end <= min(len(state)-8, 262296):
        raise ValueError(CHANGED)
    size, histories = unpack_from("<II", state, end)
    if size + end != len(state) or histories != count:
        raise ValueError(CHANGED)
    at, history = 40, end+8
    parts = {}
    for thread in threads:
        if (at+28 > end or history+24 > len(state) or unpack_from("<q", state, at)[0] != thread
                or unpack_from("<q", state, history)[0] != thread):
            raise ValueError(CHANGED)
        following = at+28+unpack_from("<I", state, at+24)[0]
        stop = history+24+unpack_from("<I", state, history+20)[0]
        if following > end or stop > len(state):
            raise ValueError(CHANGED)
        parts[thread] = state[at:following], state[history:stop]
        at, history = following, stop
    if at != end or history != len(state):
        raise ValueError(CHANGED)
    return parts


def reference_switch(state, threads, slot, target, parked):
    parts = split_state(state, threads)
    origin = threads[slot-1]
    if unpack_from("<q", state, 32)[0] != origin or target in parts or not 0 < target < 2**63:
        raise ValueError(CHANGED)
    remaining = {k: v for k, v in parked.items() if k not in parts}
    incoming = remaining.pop(target, (pack("<qQIII", target, 0, 0, 0, 0), pack("<qIIII", target, 0, 0, 0, 0)))
    draft, history = parts[origin]
    if len(draft) > 28 or len(history) > 24:
        if len(remaining) >= 64:
            raise ValueError("Finish a draft before opening another thread.")
        remaining[origin] = draft, history
    parts[origin] = incoming
    prefix = bytearray(state[:40])
    pack_into("<q", prefix, 32, target)
    prefix.extend(b"".join(d for d, _ in parts.values()))
    edits = b"".join(h for _, h in parts.values())
    if len(prefix) > 40 + len(threads)*28 + 262144:
        raise ValueError("The open drafts would exceed 256 KiB.")
    pack_into("<I", prefix, 0, len(prefix))
    return bytes(prefix) + pack("<II", 8+len(edits), len(threads)) + edits, remaining


def records(owner, text=b"", redo=b""):
    draft = pack("<qQIII", owner, 17, len(text), 0, len(text)) + text
    history = pack("<qIIII", owner, int(bool(redo)), 0, 0, len(redo)) + redo
    return draft, history


def snapshot(parts, active):
    body = b"".join(d for d, _ in parts)
    edits = b"".join(h for _, h in parts)
    return (pack("<II24sq", 40+len(body), len(parts), bytes(range(24)), active) + body
            + pack("<II", 8+len(edits), len(parts)) + edits)


def refused(call, *args, **options):
    try:
        call(*args, **options)
    except ValueError as error:
        return str(error)
    raise AssertionError(f"{call.__name__} accepted invalid state")


def seed(parked):
    cells = []
    rows = bytearray()
    for owner, (d, h) in parked.items():
        cell = Cell()
        assert os.write(cell.fd, d+h) == len(d)+len(h)
        cell.seal()
        cells.append(cell)
        rows.extend(pack("<qIII", owner, cell.fd, len(d), len(h)))
    return Parked(tuple(cells), bytes(rows), any(len(d)>28 for d, _ in parked.values()))


def materialize(directory):
    data = {}
    assert len(directory.rows) == 20*len(directory.cells) <= 1280
    assert len(set(directory.cells)) == len(directory.cells)
    seals = fcntl.F_SEAL_WRITE | fcntl.F_SEAL_GROW | fcntl.F_SEAL_SHRINK | fcntl.F_SEAL_SEAL
    for i, cell in enumerate(directory.cells):
        owner, fd, d, h = unpack_from("<qIII", directory.rows, i*20)
        assert owner not in data and fd == cell.fd and not os.get_inheritable(fd)
        assert fcntl.fcntl(fd, fcntl.F_GET_SEALS) & seals == seals
        assert os.fstat(fd).st_size == d+h <= 1314356
        raw = os.pread(fd, d+h, 0)
        assert len(raw) == d+h
        data[owner] = raw[:d], raw[d:]
    return data


def switch_state(state, threads, slot, target, parked, *, origin=0):
    old = seed(parked)
    moved, candidate, order, skip = old.stage(state, threads, slot, target, origin=origin)
    assert materialize(old) == parked
    assert order == [target if i == slot else t for i,t in enumerate(threads, 1)]
    assert skip == (0 if target in parked or origin else slot)
    saved = materialize(candidate)
    assert candidate.dirty == any(len(d)>28 for d, _ in saved.values())
    return moved, saved


def replay():
    rng = random.Random(913)
    for i in range(128):
        count = 1+i%4
        threads = rng.sample(range(1, 100), count)
        slot = rng.randrange(1, count+1)
        origin = threads[slot-1]
        target = 2**63-1-i
        parts = [records(t, rng.randbytes(rng.randrange(90)), rng.randbytes(rng.randrange(90)))
                 for t in threads]
        if i%3 == 0:
            parts[slot-1] = records(origin)
        state = snapshot(parts, origin)
        # Build the expected records from individual fields, independently of
        # the offsets used by the transfer task. Include inactive editors.
        initial = snapshot(parts, threads[0])
        for dest in (origin, target):
            new = parts.copy()
            d, e = parts[slot-1]
            new[slot-1] = (pack("<q", dest) + d[8:], pack("<q", dest) + e[8:])
            assert editor_transfer("redirect", initial, threads, slot=slot, origin=origin,
                                   target=dest) == snapshot(new, dest), i
        parked = {100: records(100, b"unrelated"), origin: records(origin, b"old")}
        if i%2:
            parked[target] = records(target, b"new", b"redo")
        saved = dict(parked)
        expected = reference_switch(state, threads, slot, target, parked)
        actual = switch_state(state, threads, slot, target, parked)
        assert actual == expected and parked == saved, i
        order = threads.copy()
        order[slot-1] = target
        editor_transfer("compare", expected[0], order, actual[0])
    print("editor transfer: 256 provider changes matched exact draft and history bytes")
    print("editor transfer: 128 switches matched previous desktop bytes and parked records")


def limits():
    ids = (1, 2, 3, 4)
    parts = [records(t, b"d"*65536, b"h"*1052160) for t in ids]
    state = snapshot(parts, 1)
    assert len(state) == 4471040
    redirected = editor_transfer("redirect", state, ids, slot=1, origin=1, target=5)
    assert editor_transfer("redirect", redirected, (5, 2, 3, 4), slot=1, origin=5, target=1) == state
    editor_transfer("compare", state, ids, state)
    parked = {5: records(5, b"a"*65536, b"b"*1052160)}
    moved, cache = switch_state(state, ids, 1, 5, parked)
    assert switch_state(moved, (5, 2, 3, 4), 1, 1, cache) == (state, parked)
    parked[5] = records(5, b"a"*65537)
    assert "256 KiB" in refused(switch_state, state, ids, 1, 5, parked)
    refused(editor_transfer, "compare", state, ids, state+b"x")
    full = {t: records(t, b"saved") for t in range(5, 69)}
    assert "Finish a draft" in refused(switch_state, state, ids, 1, 69, full)
    assert len(switch_state(state, ids, 1, 5, full)[1]) == 64
    empty = snapshot([records(1)], 1)
    assert switch_state(empty, (1,), 1, 69, full)[1] == full
    redo = snapshot([records(1, redo=b"redo")], 1)
    assert switch_state(redo, (1,), 1, 69, {})[1][1] == records(1, redo=b"redo")
    print("editor transfer: full draft, history and parking budgets, empty editor with redo")


def directory_replay():
    # Retained editors share their sealed files with each proposal.
    # Compare both directories even on abandoned transactions.
    rng = random.Random(341)
    cache = {i: records(i, str(i).encode(), b"redo") for i in range(2, 66)}
    live = seed(cache)
    state = snapshot([records(1, b"initial", b"redo")], 1)
    owner = 1
    for i in range(196):
        target = rng.choice(sorted(cache))
        expected = reference_switch(state, [owner], 1, target, cache)
        moved, proposed, order, skip = live.stage(state, [owner], 1, target)
        assert (moved, materialize(proposed)) == expected
        assert proposed.dirty and order == [target] and skip == 0
        assert len(set(proposed.cells) & set(live.cells)) == 63
        assert materialize(live) == cache and target in cache and target not in materialize(proposed)
        if i % 4:
            live, owner = proposed, target
            state, cache = expected
    assert "Rewind changed" in refused(live.stage, state, [owner], 1, min(cache), origin=owner)
    assert "Finish a draft" in refused(live.stage, state, [owner], 1, 66)
    assert materialize(live) == cache
    # A redo-only entry is retained without triggering a draft warning.
    empty = snapshot([records(1)], 1)
    undo = snapshot([records(1, redo=b"redo")], 1)
    _, pending, _, skip = Parked().stage(undo, [1], 1, 2)
    assert pending and not pending.dirty and skip == 1
    back, final, _, skip = pending.stage(snapshot([records(2)], 2), [2], 1, 1)
    assert back[40:] == undo[40:] and not final and not final.dirty and skip == 0
    _, fresh, _, _ = Parked().stage(empty, [1], 1, 2)
    assert not fresh and not fresh.cells
    print("editor parking: 147 commits, 49 rollbacks, full directory and redo-only return")


def bad_directory():
    cache = {3: records(3, b"a"), 4: records(4, b"b")}
    live = seed(cache)
    state = snapshot([records(1, b"c")], 1)
    for offset, fmt, value in ((0, "q", 0), (20, "q", 3), (8, "I", 2), (28, "I", live.cells[0].fd),
                               (12, "I", 27), (12, "I", 262173), (16, "I", 23),
                               (16, "I", 1052185), (12, "I", 30)):
        rows = bytearray(live.rows)
        pack_into("<"+fmt, rows, offset, value)
        refused(Parked(live.cells, bytes(rows)).stage, state, [1], 1, 3)
    for rows in (live.rows[:-1], live.rows+b"x", live.rows*33):
        refused(Parked(live.cells, rows).stage, state, [1], 1, 3)
    assert materialize(live) == cache
    refused(Parked(live.cells[::-1], live.rows).stage, state, [1], 1, 3)
    for suffix in (b"", b"extra"):
        cell = Cell()
        d, h = cache[4]
        os.write(cell.fd, d+h[:-1]+suffix)
        cell.seal()
        rows = pack("<qIII", 4, cell.fd, len(d), len(h))
        refused(Parked((cell,), rows).stage, state, [1], 1, 4)
    # Two previews can coexist. Neither may reuse the other's displaced draft.
    _, first, _, _ = live.stage(state, [1], 1, 3)
    _, second, _, _ = live.stage(snapshot([records(1, b"d")], 1), [1], 1, 3)
    assert materialize(first)[1] == records(1, b"c")
    assert materialize(second)[1] == records(1, b"d")
    assert materialize(live) == cache
    print("editor parking: invalid owners, overlapping slots, sizes and truncation refused")


def cell_lifetime():
    state = snapshot([records(1, b"saved", b"redo")], 1)
    _, live, _, _ = Parked().stage(state, [1], 1, 2)
    fd = live.cells[0].fd
    try:
        os.pwrite(fd, b"x", 0)
    except OSError as error:
        assert error.errno == errno.EPERM
    else:
        raise AssertionError("parked editor was writable")
    os.lseek(fd, 5, os.SEEK_SET)
    restored, other, _, _ = live.stage(snapshot([records(2, b"other")], 2), [2], 1, 1)
    assert restored == state and os.lseek(fd, 0, os.SEEK_CUR) == 5
    discarded = other.cells[0].fd
    del other
    gc.collect()
    try:
        os.fstat(discarded)
    except OSError as error:
        assert error.errno == errno.EBADF
    else:
        raise AssertionError("abandoned editor descriptor still open")
    assert materialize(live) == {1: records(1, b"saved", b"redo")}
    print("editor parking: write seals, independent offsets and abandoned descriptor cleanup")


def malformed():
    parts = [records(1, b"a"), records(2, b"bc", b"redo")]
    state = snapshot(parts, 1)
    ids = (1, 2)
    end, = unpack_from("<I", state)
    for slot in (0, 1, 2):
        refused(editor_transfer, "compare", state, ids, snapshot(parts, 2), slot=slot)
    for offset, fmt, value in ((48, "q", -1), (48, "q", 1099511627778), (56, "I", 2), (60, "I", 2)):
        bad = bytearray(state)
        pack_into("<"+fmt, bad, offset, value)
        refused(editor_transfer, "validate", bytes(bad), ids)
        refused(editor_transfer, "compare", state, ids, bytes(bad), slot=1)
    for at in (0, 4, 40, 64, 69, 93, end, end+4, end+8, end+28, end+32, end+52):
        bad = bytearray(state)
        pack_into("<I", bad, at, 0xffffffff)
        refused(editor_transfer, "validate", bytes(bad), ids)
        refused(editor_transfer, "redirect", bytes(bad), ids, slot=1, origin=1, target=3)
    for bad in (state[:-1], state+b"a", b"", state[:40]):
        refused(editor_transfer, "validate", bad, ids)
    for slot, origin, target in ((0, 1, 3), (1, 2, 3), (1, 1, 2), (1, 1, 0), (2, 3, 3)):
        assert "picker" in refused(editor_transfer, "redirect", state, ids, slot=slot,
                                   origin=origin, target=target)
    for args in ({"extra": b"x"}, {"size": 1}, {"count": 1}):
        refused(editor_transfer, "redirect", state, ids, slot=1, origin=1, target=3, **args)
    refused(editor_transfer, "validate", state, (2, 1))
    refused(editor_transfer, "validate", snapshot([records(1)]*2, 1), (1, 1))
    for slot, target in ((0, 3), (1, 2), (2, 3), (1, 0), (1, 2**63)):
        refused(switch_state, state, ids, slot, target, {})
    refused(switch_state, state, ids, 2, 3, {}, origin=1)
    moved, _ = switch_state(state, ids, 2, 3, {}, origin=2)
    assert unpack_from("<q", moved, 32) == (3,)
    for bad in (records(4), (records(3)[0], records(4)[1]), (b"x", b"y"),
                (records(3)[0]+b"x", records(3)[1]), (records(3)[0], records(3)[1][:-1])):
        refused(switch_state, state, ids, 1, 3, {3: bad})
    changed = snapshot([parts[0], records(2, b"bc", b"edit")], 1)
    refused(editor_transfer, "compare", state, ids, changed)
    refused(editor_transfer, "compare", state, ids, changed, slot=1)
    editor_transfer("compare", state, ids, changed, slot=2)
    refused(editor_transfer, "compare", state, ids, changed[:-1], slot=2)
    print("editor transfer: bad owners, sizes, order, focus, redo and recovery exceptions")


def draft_rows():
    from contextlib import contextmanager
    from io import BytesIO
    from types import SimpleNamespace
    from delivery_editor import Editor, editors

    class Capture:
        revision = 9
        sent = None

        @contextmanager
        def request(self, verb, row):
            self.sent = (verb, row)
            yield SimpleNamespace(stdout=BytesIO(f"ok {self.revision+1} 0\n".encode()))

    rng = random.Random(7139)
    largest = (1 << 63)-1
    capture = Capture()
    for case in range(40):
        count = 1 + case % 4
        source = bytearray(f"{count}\n".encode())
        expected = []
        total = 0
        for pane in range(1, count+1):
            text = "".join(rng.choices("x β字💭\r\n", k=rng.randrange(64)))
            if case == 39:
                text = "字x"*16384
            raw = text.encode()
            total += len(raw)
            a, c = (len(text[:rng.randrange(len(text)+1)].encode()) for _ in range(2))
            owner = (largest, largest-pane, 0 if pane == 1 else largest, pane)
            source += (" ".join(map(str, (*owner, a, c, len(raw))))+"\n").encode()+raw
            expected.append((*owner, a, c, text))
        actual = editors(bytes(source))
        assert len(actual) == count
        for item, row in zip(actual, expected, strict=True):
            room = 262144-total+len(row[-1].encode())
            assert item == Editor(*row, room) and item.space == room
        item = actual[-1]
        prefix = " ".join(map(str, row[:4])).encode()
        for replacement in (None, "", "雪\n💭"):
            data = (item.text if replacement is None else replacement).encode()
            a, c = (item.anchor, item.caret) if replacement is None else (len(data),)*2
            expected_row = prefix + (f" {a} {c} {len(data)}".encode() if data else b"") + b"\n" + data
            rev = capture.revision
            item.checkpoint(capture, replacement)
            assert capture.sent == ("put" if data else "clear", expected_row)
            assert capture.revision == rev+1
    checkpoint = capture.sent, capture.revision
    refused(item.checkpoint, capture, "x"*(room+1))
    refused(item.checkpoint, capture, "x\0y")
    assert (capture.sent, capture.revision) == checkpoint
    print("editor transfer: 40 snapshots, 100 editor budgets and 120 exact recovery operations")


def invalid_drafts():
    from delivery_editor import editors

    row = b"1 2 0 1 0 0 0\n"
    glyph = "💭".encode()
    cases = [b"", b"0\n", b"5\n"+row*5, b"1\n"+row+b"x", b"2\n"+row,
             b"2\n"+row+b"1 2 0 2 0 0 0\n", b"1\n"+row[:-1],
             b"1\n1 2 0 1 0 0 1\n\0", b"1\n1 2 0 1 0 0 1\n\xff",
             b"1\n1 2 0 1 0 0 1\n", b"1\n1 2 0 1 0 0 262145\n"+b"x"*262145,
             b"2\n1 2 0 1 0 0 262144\n"+b"x"*262144+b"1 3 0 2 0 0 1\ny"]
    for i, bad in enumerate((0, 0, -1, 2, 5, 5, -1)):
        for value in (bad, 2**63, 10**180):
            fields = [1, 2, 0, 1, 0, 0, 4]
            fields[i] = value
            cases.append(b"1\n"+(" ".join(map(str, fields))+"\n").encode()+glyph)
    for a, c in ((1, 0), (0, 2), (3, 4)):
        cases.append(f"1\n1 2 0 1 {a} {c} 4\n".encode()+glyph)
    for source in cases:
        refused(editors, source)
    print("editor transfer:", len(cases), "malformed drafts refused")


if __name__ == "__main__":
    if len(sys.argv) == 2:
        host.TRANSFER = Path(sys.argv[1]).resolve()
    replay()
    limits()
    directory_replay()
    bad_directory()
    cell_lifetime()
    malformed()
    draft_rows()
    invalid_drafts()
