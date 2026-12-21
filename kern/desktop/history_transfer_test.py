"""Compare measured and cold launches across edits and a checked branch."""
from contextlib import closing
from pathlib import Path
from struct import pack_into
from tempfile import TemporaryDirectory

from catalog_test import click
from host import connect
from rewind import Rewind
from rewind_test import MESSAGES, THREADS, replace, rows, sample
from search import Search


def equal(warm, cold):
    assert warm.scroll == cold.scroll and warm.active == cold.active
    assert warm.tree == cold.tree and warm.layout == cold.layout
    assert warm.handover() == cold.handover()
    assert warm.measured_rows() == cold.measured_rows()


def compare(scene, state, saved):
    with connect(scene, state=state, measured=saved) as warm, connect(scene, state=state) as cold:
        equal(warm, cold)
        for event in ((17, 1, 400, 275), (16, 0, 920, 520), (17, 0, 360, 280)):
            for window in (warm, cold):
                window.send(*event)
            equal(warm, cold)


def refusal(scene, state, saved):
    try:
        with connect(scene, state=state, measured=saved):
            raise AssertionError("accepted invalid measured history")
    except ValueError:
        pass


def check(root):
    scene = sample(root, "long")
    with connect(scene) as original:
        assert original.measured_rows() is None
    prefix = tuple((i, 101, "assistant" if i % 2 == 0 else "user",
                    f"Row {i} 漢字 é " + "word " * (i % 32), None) for i in range(1, 65))
    replace(scene, "messages", prefix + MESSAGES)
    with connect(scene) as source:
        source.send(14, value="private draft")
        state, saved = source.handover(), source.measured_rows()
        assert saved and b"private draft" not in saved
        source.send(16, 0, 580, 480)
        small = source.handover()
    compare(scene, state, saved)
    compare(scene, small, saved)
    for at, value in ((0, 0), (4, 5), (8, 4), (8, 96*256), (16, len(saved)), (20, 2049)):
        bad = bytearray(saved)
        pack_into("<I", bad, at, value)
        refusal(scene, state, bytes(bad))
    refusal(scene, state, saved[:-1])

    # Change one role, one body with the same byte count, and one
    # caption. Their old measurements must not reach the new viewport.
    changed = list(prefix)
    changed[0] = (*prefix[0][:2], "assistant", *prefix[0][3:])
    changed[30] = (*prefix[30][:3], "\n"*len(prefix[30][3].encode()), None)
    replace(scene, "messages", tuple(changed) + MESSAGES)
    replace(scene, "reply_context", ((64, 0, 1),))
    compare(scene, state, saved)
    replace(scene, "threads", ((*THREADS[0][:4], "Claude", *THREADS[0][5:]), THREADS[1]))
    compare(scene, state, saved)
    replace(scene, "threads", THREADS)
    owner = Rewind(Search(scene))
    with connect(scene, state=state) as source, closing(owner.open(source)) as page:
        target = click(page.window, "rewind-confirm")[1]
        with closing(owner.confirm(page, source, target)) as result:
            with connect(scene, state=result.window.handover()) as fresh:
                equal(result.window, fresh)
    assert len(rows(scene, "messages", 103)) == len(prefix)+2


if __name__ == "__main__":
    with TemporaryDirectory() as folder:
        check(Path(folder))
    print("measured history: exact cold layouts, changed bytes, roles, widths, captions, provider and rewind passed")
