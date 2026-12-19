"""Only a wrapper explicitly mapped by the user may run for a custom profile."""

import os
import shutil
import subprocess
import sys
from pathlib import Path
from tempfile import TemporaryDirectory

sys.path.insert(0, os.environ["KERN_TREE"])

from forms.storage import decode, encode
from forms.table import Table, parse

from queue_window_test import (
    bind,
    click,
    completed,
    drain,
    fixture,
    messages,
    mouse,
    next_frame,
    offer,
    paste,
    projects,
    saved,
    send_key,
    window,
)


def profile(db, command, args):
    for name, cols, rows in [
        (
            "provider_args",
            "id value",
            tuple((i + 1, arg) for i, arg in enumerate(args)),
        ),
        (
            "provider_profiles",
            "id version name command argc home usage_file usage_account",
            ((1, 1, "Echo", str(command), len(args), None, None, None),),
        ),
    ]:
        (db / (name + ".ktb")).write_bytes(encode(Table(tuple(cols.split()), rows)))


def scenario(program, root):
    db, args = fixture(program, root, profiles={61: "Echo", 62: "Echo"})
    launcher = root / "wrapper"
    sent = root / "sent"
    bad = root / "untrusted"
    marker = root / "unexpected"
    bad.write_text(
        f"#!/usr/bin/python3 -I\nfrom pathlib import Path\nPath({str(marker)!r}).touch()\n"
    )
    bad.chmod(0o700)
    launcher.write_text(
        f'#!/usr/bin/python3 -I\nfrom pathlib import Path\nimport sys\nassert len(sys.argv)==1\nbody=sys.stdin.buffer.read()\nPath({str(sent)!r}).write_bytes(body)\nprint("Plain count",len(body))\n'
    )
    launcher.chmod(0o700)
    args = args[:-2] + ["--stdin", f"Echo={launcher}"]

    def store(*a):
        return subprocess.run(
            [program.with_name("store"), db, *map(str, a)],
            check=False,
            capture_output=True,
            timeout=10,
        )

    def prompts():
        return parse(store("table", "prompts", 1).stdout.decode()).rows

    def target(path=launcher):
        result = store(
            "desktop-stdin", 61, (db / "sync-id").read_bytes().hex(), 3, 1, 0, path
        )
        assert result.returncode == 0, result
        return result.stdout

    for flags in (
        ["--stdin", "Echo=relative"],
        ["--stdin", "Claude=/tmp/test"],
        ["--stdin", "Echo=/path", "--stdin", "Echo=/another"],
        ["--delivery", "Echo=/path"],
        ["--stdin", "foo bar=/path"],
        ["--stdin", "=does-not-exist"],
    ):
        proc = subprocess.run(
            [program, *args[:-2], *flags],
            env={},
            check=False,
            capture_output=True,
            timeout=10,
        )
        assert proc.returncode == 2 and b"--delivery" in proc.stderr, proc
    assert not (db / "sync-id").exists()
    print("PASS six malformed or unauthorized options refused before opening workspace")
    profile(db, "cat", [])
    with window(program, root, None, args=args) as w:
        prior = target()
        assert prior != target(bad)
        assert store("send-target", 61, "desktop").returncode != 0
        profile(db, "cat", ["x"])
        assert prior != target()
        profile(db, "cat", [])
        assert prior == target()
        assert not marker.exists()
        print(
            "PASS unchanged target, changed arguments, alternate wrapper, unbound refusal"
        )
        bind(w)
        offer(w)
        mouse(w)
        draft = paste(w, b"original")
        click(w, 653, 695)
        held = next_frame(w)
        w.ping()

        assert draft != held and not messages(program, db)
        profile(db, bad, ["-c"])
        changed = target()
        assert prior != changed
        click(w, 631, 620)
        completed(w, refused=True)

        assert not messages(program, db) and not sent.exists() and not marker.exists()
        assert not any("original" in r for r in prompts())
        (rows,) = [
            decode(p.read_bytes()).rows
            for p in args[3].glob("*.ktb")
            if not p.name.startswith("send.")
        ]
        assert len(rows) == 2 and rows[1][-4:] == (1, 8, 8, "original"), rows
        click(w, 653, 695)
        next_frame(w)
        w.ping()

        click(w, 631, 620)
        drain(w, lambda: len(messages(program, db)) == 2)

        w.close()
    assert not marker.exists() and sent.read_bytes() == b"original"
    assert len(messages(program, db)) == 2
    assert b"Plain count 8" in messages(program, db)[1]
    assert len([r for r in prompts() if "original" in r]) == 1
    print(
        "PASS explicitly mapped launcher, refusal on changed metadata, recovered original, safe fresh request"
    )


def race(program, root):
    proxy = root / "proxy"
    shutil.copytree(program.parent, proxy)
    actual = proxy / "watch"
    worker = proxy / "watch.real"
    actual.rename(worker)
    program = proxy / program.name
    db, args = fixture(program, root, profiles={61: "Echo", 62: "Echo"})
    launcher = root / "wrapper"
    unexpected = root / "executed"
    launcher.write_text(
        f"#!/usr/bin/python3 -I\nfrom pathlib import Path\nPath({str(unexpected)!r}).touch()\n"
    )
    launcher.chmod(0o700)
    args = args[:-2] + ["--stdin", f"Echo={launcher}"]
    profile(db, "metadata", ["old"])
    pending = root / "changed"
    pending.mkdir()
    profile(pending, "metadata", ["new"])
    original = db / "provider_args.ktb"
    updated = pending / original.name
    # Synthetic fixture mutates the provider only after final controller release.
    actual.write_text(
        f"#!/usr/bin/python3 -I\nimport os,sys\nos.replace({str(updated)!r},{str(original)!r})\n"
        f"os.execv({str(worker)!r},[{str(worker)!r},*sys.argv[1:]])\n"
    )
    actual.chmod(0o700)
    with window(program, root, None, args=args) as w:
        bind(w)
        offer(w)
        mouse(w)
        paste(w, b"original")
        click(w, 653, 695)
        next_frame(w)
        w.ping()
        click(w, 631, 620)
        completed(w, refused=True)
        assert not updated.exists() and not unexpected.exists()
        assert not messages(program, db)
        prompts = subprocess.check_output(
            [proxy / "store", db, "table", "prompts", "1"]
        )
        assert not any("original" in row for row in parse(prompts.decode()).rows)
        w.close()
    assert saved(program, db, args).endswith(b"\noriginal")
    print(
        "PASS profile argument substitution after final controller release, no execution, message or prompt and original retained"
    )


def open_link(program, root):
    db, args = fixture(program, root, profiles={61: "Claude", 62: "Echo"})
    launcher = root / "trusted wrapper"
    sent = root / "input"
    launcher.write_text(
        f'#!/usr/bin/python3 -I\nfrom pathlib import Path\nimport sys\nassert len(sys.argv)==1\nPath({str(sent)!r}).write_bytes(sys.stdin.buffer.read())\nprint("wrapped")\n'
    )
    launcher.chmod(0o700)
    profile(db, "not-an-executable", [])
    key = (
        subprocess.check_output([program.with_name("store"), db, "workspace-id"])
        .decode()
        .strip()
    )
    link = ["--open", f"p3code://thread/{key}/62"]
    mapping = ["--stdin", f"Echo={launcher}"]
    for flags in (
        link + mapping + link,
        mapping + ["--open", "bogus"],
        link + mapping + mapping,
    ):
        proc = subprocess.run(
            [program, *args, *flags],
            env={},
            check=False,
            capture_output=True,
            timeout=10,
        )
        assert proc.returncode == 2 and b"--stdin" in proc.stderr, proc
    assert not sent.exists()
    rest = ["--slot", "1"]
    for name in ("Codex", "Grok", "OpenCode"):
        rest.extend(["--delivery", f"{name}={program.with_name('local-echo')}"])

    def delivered():
        return projects(program, db, "messages", "62").splitlines()[1:]

    with window(program, root, None, args=args + rest + link + mapping) as w:
        bind(w)
        offer(w)
        assert not sent.exists()
        paste(w, b"open plus stdin")
        send_key(w, 28)
        drain(w, lambda: len(delivered()) == 2)
        w.close()
    assert sent.read_bytes() == b"open plus stdin" and not messages(program, db)
    assert b"wrapped" in delivered()[1]
    sent.unlink()
    with window(program, root, None, args=args + mapping + link) as w:
        w.close()
    assert not sent.exists() and len(delivered()) == 2
    print(
        "PASS --open selected the mapped thread with four built-ins, no implicit dispatch, invalid or duplicate options refused"
    )


def unmapped(program, root):
    db, args = fixture(program, root, profiles={61: "Echo", 62: "Claude"})
    marker = root / "untrusted-ran"
    command = root / "untrusted"
    command.write_text(
        f"#!/usr/bin/python3 -I\nfrom pathlib import Path\nPath({str(marker)!r}).touch()\n"
    )
    command.chmod(0o700)
    profile(db, command, [])
    with window(program, root, None, args=args) as w:
        bind(w)
        offer(w)
        paste(w, b"must remain private")
        send_key(w, 28)
        drain(w, lambda: True)
        w.close()
    assert not marker.exists() and not messages(program, db)
    assert saved(program, db, args).endswith(b"\nmust remain private")
    print(
        "PASS untrusted stored executable never ran without explicit mapping and draft retained"
    )


if __name__ == "__main__":
    for test in (unmapped, open_link, scenario, race):
        with TemporaryDirectory() as d:
            test(Path(sys.argv[1]).resolve(), Path(d))
