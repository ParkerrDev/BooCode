"""Require viable incorrect builds to disagree with independent observations."""
import os
from pathlib import Path
import subprocess
import sys

import compare

HERE = Path(__file__).resolve().parent
WORK = Path(sys.argv[1]).parent


def observe():
    with compare.client() as c:
        old = c.hold(b"old")
        c.call("cancel", "cancelled")
        c.hold(b"next")
        stale = c.call("now", key=old)
    with compare.client() as c:
        c.hold(b"held")
        remaining = c.call("tick", now=2999)
        c.call("tick", now=3000)
        changed = c.call("release", route=99)
    with compare.client() as c:
        c.hold(b"sent")
        c.release()
        c.queue(b"follow")
        c.call("ack", "active", arg=9)
        c.call("view", "view")
        target = c.rows[-1][1]
    return stale.phase, remaining.left, changed.phase, target


def check():
    source = (HERE / "controller.kn").read_text()
    expected = (2, 1, 0, 9)
    assert observe() == expected
    changes = [
        ("key==0 || key!=token[p]", "key==0 || token[p]==0", 3),
        ("3000-elapsed", "2999-elapsed", 0),
        ("route!=destination[row] || after", "route==0 || after", 4),
        ("previous[r]=arg1", "previous[r]=0", 0),
    ]
    for index, (before, after, wrong) in enumerate(changes):
        assert source.count(before) == 1
        staged = WORK / "control.kn"
        staged.write_text(source.replace(before, after))
        compare.EXE = WORK / f"mutant-{index}"
        subprocess.run([os.environ["KERN"], "build", staged, "--include", os.environ["KERN_TREE"],
                        "--io", "-o", compare.EXE], check=True, timeout=60)
        actual = observe()
        assert actual == expected[:index] + (wrong,) + expected[index + 1:], (before, actual)
    print("ok   four controls detect stale release, early expiry, wrong route and lost predecessor")


if __name__ == "__main__":
    check()
