"""Exercise read-only usage through the packaged Wayland client and synthetic profiles."""
from pathlib import Path
import shutil
import sys
import tempfile

from limits_host_test import Fixture
from park_window_test import click, mouse
from private_window_test import window
from project_window_test import REF
from send_window_test import next_frame, send_key


def offline(program, root):
    db = shutil.copytree(REF / "store", root / "offline")
    args = ["--workspace", db, "--recovery", root / "private"]
    with window(program, root, None, args=args) as w:
        mouse(w)
        draft = send_key(w, 30)
        loading = send_key(w, 38, 4)
        profiles = next_frame(w)
        assert profiles != draft and profiles != loading
        assert send_key(w, 48) == profiles
        assert send_key(w, 19, 4) == loading
        assert next_frame(w) == profiles
        detail = click(w, 250, 134)
        assert detail != profiles
        assert send_key(w, 1) == profiles
        assert send_key(w, 1) == draft
        w.close()
    with window(program, root, None, args=args) as w:
        assert w.initial == draft
        w.close()
    print("PASS offline profile, detail, refresh, input isolation and resumed draft")


def online(program, root):
    fixture = Fixture(program.parent, root, [25])
    args = ["--workspace", fixture.db, "--recovery", root / "private",
            "--limits-live", root, fixture.peer]
    with window(program, root, None, args=args) as w:
        mouse(w)
        draft = send_key(w, 48)
        loading = send_key(w, 38, 4)
        first = next_frame(w)
        assert first != loading
        assert click(w, 245, 118) != first
        assert send_key(w, 1) == first
        home = fixture.homes[0]
        (home / "case").write_text("88")
        assert send_key(w, 19, 4) == loading
        second = next_frame(w)
        assert second != first and second != loading
        assert send_key(w, 1) == draft
        assert send_key(w, 38, 4) == loading
        assert next_frame(w) == second
        fixture.peer.rename(root / "old")
        fixture.peer.write_text("#!/bin/sh\n: > \"$0.ran\"\n")
        fixture.peer.chmod(0o700)
        assert send_key(w, 19, 4) == loading
        refused = next_frame(w)
        assert refused not in (first, second, loading, draft)
        assert send_key(w, 19, 4) == loading
        assert next_frame(w) == refused
        assert not (root / "peer.ran").exists()
        assert send_key(w, 1) == draft
        w.close()
    print("PASS linked account, refreshed quota, replaced peer refused and draft unchanged")


if __name__ == "__main__":
    for test in (offline, online):
        with tempfile.TemporaryDirectory() as folder:
            test(Path(sys.argv[1]).resolve(), Path(folder))
