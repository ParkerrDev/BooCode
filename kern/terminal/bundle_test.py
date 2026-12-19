"""Exercise a relocated terminal with only the release binaries in its tool directory."""
from functools import partial
import os
from pathlib import Path
from shlex import quote
import shutil
import subprocess
import sys
from tempfile import TemporaryDirectory

from unittest.mock import patch

import bundle
import delivery_test as d
import project_test
from pty_test import window


def rejected(folder):
    try:
        bundle.manifest(folder)
    except ValueError:
        return
    raise AssertionError("unexpected executable accepted")


def verify(build, root, arm):
    original = root / "bundle"
    bundle.package(build, original, arm=arm)
    folder = root / "moved elsewhere"
    folder.mkdir()
    tools = original.rename(folder / ".build")
    assert bundle.manifest(tools) == (tools / "SHA256SUMS").read_text()
    assert bundle.machine((tools / "viewer").read_bytes()) == (183 if arm else 62)
    extra = tools / "terminal.py"
    extra.touch()
    rejected(tools)
    extra.unlink()
    viewer = tools / "viewer"
    image = viewer.read_bytes()
    viewer.write_bytes(b"#!/bin/sh\nexit 0\n")
    rejected(tools)
    viewer.write_bytes(image)
    assert bundle.manifest(tools) == (tools / "SHA256SUMS").read_text()
    if arm:
        # Only the test harness needs wrappers to run foreign child executables.
        emulator = quote(shutil.which("qemu-aarch64-static"))
        for name in bundle.TOOLS:
            exe = tools / name
            binary = exe.rename(tools / (name + ".arm"))
            exe.write_text(f'#!/bin/sh\nexec {emulator} -0 "$0" {quote(str(binary))} "$@"\n')
            exe.chmod(0o700)
    return folder


def main(work):
    with TemporaryDirectory(dir=work) as tmp:
        root = Path(tmp)
        build = work / ".build"
        app = verify(build, root, (build / "viewer.arm").exists())
        d.BIN = app / ".build"
        d.CLI = app
        with patch.object(project_test, "window", partial(window, native=True)):
            workspace, drafts = project_test.initial(root)
            project_test.additional(root, workspace, drafts)
        peer = root / "echo"
        subprocess.run([os.environ["KERN"], "--json", "build", bundle.HERE / "loopback.kn",
                        "--io", "-o", peer], check=True)
        store, private = d.fixture(root, "demo")
        args = d.args(store, private, 61, 62, child=peer)
        with window(app, *args, native=True) as w:
            w.screen()
            w.screen(b"hello" + d.SEND, marker=b"Sending in")
            d.wait(w, b"Completed")
            w.screen(b"pending", marker=b"pending")
            w.finish(0, d.QUIT)
        with window(app, *args, native=True) as w:
            assert "pending" in str(w.screen())
            w.finish(0, d.QUIT)
        assert len(d.rows(store, "send_tickets")) == 1
        assert d.rows(store, "messages")[-1][3] == "Local echo: hello"
        print("relocated bundle passed static checks, empty PATH send, draft recovery and no duplicate ticket")


if __name__ == "__main__":
    main(Path(sys.argv[1]).absolute())
