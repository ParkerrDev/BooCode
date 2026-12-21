"""Replay terminal streams through the native launcher with an empty PATH."""
from functools import partial
from pathlib import Path
from tempfile import TemporaryDirectory
from unittest.mock import patch
import shutil
import sys

import activity_test as activity
import delivery_test as d
import opencode_test as oc
import preview_test as preview
import pty_test


def concurrent(root):
    from editor_test import saved
    from launch_test import replace

    store, private = d.fixture(root, "concurrent")
    threads = d.decode((store / "threads.ktb").read_bytes()).rows
    replace(store, "threads", [*threads, *((n, 3, None, "New thread", "Claude", "idle", None)
                                          for n in (63, 64))])
    ids = (61, 62, 63, 64)
    names = ("left", "right", "second", "off")
    with preview.client(store, private, *ids) as w:
        w.screen()
        w.screen(b"".join(d.TAB + name.encode() + d.SEND for name in names), marker=b"Sending in")
        for name in names:
            preview.step(store, name)
        for _ in range(20):
            page = d.wait(w, b"live-")
            if all("live-" + name in str(page) for name in names):
                break
        assert sorted(row[0] for row in d.rows(store, "live_turns")) == list(ids)
        page = w.screen(b"".join(d.TAB + f"draft-{i}".encode() for i in ids),
                        resize=(40, 160), marker=b"draft-64")
        for n, name in enumerate(names):
            pane = "\n".join(text for (x, y), (_, text) in page.items()
                             if x == n % 2 * 80 and (y >= 19) == (n >= 2))
            assert "live-" + name in pane and f"draft-{ids[n]}" in pane, pane
            assert all("live-" + other not in pane for other in names if other != name)
        w.screen(b"\x02" + b"2" + d.STOP, marker=b"Stopp")
        for name in ("left", "second", "off"):
            preview.step(store, name, "grow")
            preview.step(store, name, "end")
        for _ in range(20):
            page = d.wait(w, b"Completed")
            if str(page).count("Completed") == 3 and "Stopped" in str(page):
                break
        assert str(page).count("Completed") == 3 and "Stopped" in str(page), page
        w.finish(0, d.QUIT)
    preview.absent(private, "live-", "extra-")
    with preview.client(store, private, *ids) as w:
        page = w.screen()
        assert all(f"draft-{i}" in str(page) for i in ids)
        w.finish(0, d.QUIT)
    drafts = saved(private, store)
    assert all(drafts[i][-1] == f"draft-{i}" for i in ids)
    assert not d.rows(store, "live_turns") and len(d.rows(store, "send_tickets")) == 4
    replies = {r[1]: r[3] for r in d.rows(store, "messages") if r[2] == "assistant"}
    assert all(replies[i] == "saved " + name for i, name in zip(ids, names) if i != 62)
    assert replies.get(62) != "saved right"
    print("four native streams, resize, independent drafts, one stop, three completions and restart")


def main(work):
    with TemporaryDirectory(dir=work) as folder:
        root = Path(folder)
        d.CLI = root
        d.BIN = shutil.copytree(work / ".build", root / ".build")
        native = partial(pty_test.window, native=True)
        with patch.object(preview, "window", native), patch.object(activity, "window", native), patch.object(oc, "window", native):
            for case in (preview.reference, preview.siblings, concurrent, preview.failure, preview.restart,
                         activity.live, activity.only, oc.stock):
                case(root)


if __name__ == "__main__":
    main(Path(sys.argv[1]).absolute())
