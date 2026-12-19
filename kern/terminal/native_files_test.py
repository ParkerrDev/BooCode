"""Replay attachment delivery against the standalone viewer and local peers."""
from functools import partial
from pathlib import Path
import shutil
import sys
from tempfile import TemporaryDirectory
from unittest.mock import patch

import delivery_test as d
import files_test as archived
import picked_test as picked
import pty_test
import queued_files_test as queued
from test_host import terminal
from compare import HERE


def main(work):
    with TemporaryDirectory(dir=work) as folder:
        root = Path(folder)
        d.CLI = root
        d.BIN = shutil.copytree(work / ".build", root / ".build")
        d.CLIENT = HERE.parent / "provider/fixture.py"
        terminal.TASK = d.BIN / "terminal"
        native = partial(pty_test.window, native=True)
        with (patch.object(picked, "window", native), patch.object(archived, "window", native),
              patch.object(queued, "window", native), patch.object(d, "window", native)):
            for profile in ("Claude", "Codex", "Grok", "OpenCode"):
                picked.delivery(root, profile)
                archived.delivery(root, 0, profile)
                archived.appended(root, profile)
            archived.delivery(root, 1)
            for case in (archived.append_stale, archived.disputed, archived.cancelled,
                         queued.flow, queued.missing, queued.late, queued.providers, queued.inspect_queue):
                case(root)


if __name__ == "__main__":
    main(Path(sys.argv[1]).absolute())
