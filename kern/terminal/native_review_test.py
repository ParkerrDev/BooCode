"""Exercise the standalone permission path with local protocol peers."""
from functools import partial
from pathlib import Path
from tempfile import TemporaryDirectory
from unittest.mock import patch
import shutil
import sys

import delivery_test as d
import pty_test
import review_test as r


def defaults(root):
    for flags in (["--review-grok"], ["--edit", root, "--review-grok"],
                  ["--edit", root, "--send", "Claude", r.CHILD, "--review-grok"],
                  ["--edit", root, "--send", "Grok", r.CHILD, "--review-grok", "--review-grok"],
                  ["--edit", root, "--send", "Grok", r.CHILD, "--review-grok", "--preview"]):
        with r.window(d.CLI, *flags, root) as w:
            assert w.child.wait(timeout=5) == 64
    store, private = r.scene(root, "deny")
    with r.client(store, private, review=False, preview=True) as w:
        assert "Review" not in r.text(r.launch(w, b"Completed"))
        w.finish(0, r.QUIT)
    r.outcome(store, "denied")
    print("native review flags rejected and default delivery denied")


def main(work):
    with TemporaryDirectory(dir=work) as folder:
        root = Path(folder)
        d.CLI = root
        d.BIN = shutil.copytree(work / ".build", root / ".build")
        with patch.object(r, "window", partial(pty_test.window, native=True)):
            for case in (defaults, r.repeated, r.maximum, r.changing, r.spoof, r.followup, r.stopping):
                case(root)


if __name__ == "__main__":
    main(Path(sys.argv[1]).absolute())
