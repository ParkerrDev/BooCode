"""Offline picker edits through a private Wayland fixture and local synthetic peer."""

import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

from limits_profiles_test import profile
from park_window_test import click, mouse
from project_window_test import REF
from queue_window_test import bind, offer, paste
from send_window_test import (
    MIXED,
    completed,
    drain,
    fixture,
    message,
    messages,
    next_frame,
    send_key,
    window,
)


def accounts(app, db, *args, body=b"", expected=0):
    proc = subprocess.run(
        [app.with_name("accounts"), db, *map(str, args)],
        check=False,
        input=body,
        capture_output=True,
        timeout=10,
    )
    assert proc.returncode == expected, (args, proc.returncode, proc.stderr)
    return proc.stdout


def image(db):
    return {
        f.name: f.read_bytes() for f in db.iterdir() if f.is_file() and f.name != "lock"
    }


def details(w):
    w.quota_loading = send_key(w, 38, 4)
    listing = next_frame(w)
    detail = click(w, 250, 134)
    assert detail != listing
    return listing, detail


def toggle(w):
    # A very quick refresh can replace the intermediate checking screen
    # before a compositor buffer becomes available.
    click(w, 930, 102)
    final = next_frame(w)
    if final == w.quota_loading:
        final = next_frame(w)
    return final


def cancellation(app, root):
    db = shutil.copytree(REF / "store", root / "db")
    args = ["--workspace", db, "--recovery", root / "private"]
    with window(app, root, None, args=args) as w:
        mouse(w)
        draft = send_key(w, 30)
        before = image(db)
        listing, detail = details(w)
        assert send_key(w, 1) == listing
        assert send_key(w, 1) == draft
        assert image(db) == before
        assert details(w) == (listing, detail)
        w.peer.sendall(
            message(7, 0, 9, 8, 930 * 256, 102 * 256)
            + message(7, 3, 10, 11, 272, 1)
            + message(7, 2, 12, 260 * 256, 280 * 256)
            + message(7, 3, 13, 14, 272, 0)
        )
        w.ping()
        send_key(w, 19, 4)
        assert next_frame(w) == listing and image(db) == before
        assert click(w, 250, 134) == detail
        hidden = toggle(w)
        assert hidden != listing
        assert b'1 1 "Codex" "codex" 0 ' in accounts(app, db, "list")
        assert (db / "provider-change").read_bytes() == b"Codex"
        assert b'"Codex"' not in accounts(app, db, "picker")
        snapshot = image(db)
        send_key(w, 19, 4)
        assert next_frame(w) == hidden and image(db) == snapshot
        assert send_key(w, 1) == draft
        w.close()
    with window(app, root, None, args=args) as w:
        mouse(w)
        assert w.initial == draft
        assert details(w)[0] == hidden
        assert toggle(w) == listing
        assert b'1 2 "Codex" "codex" 1 ' in accounts(app, db, "picker")
        assert send_key(w, 1) == draft
        w.close()
    print(
        "PASS canceled card, dragged release, reload without writes, exact Hide and Show after restart, draft retained"
    )


def stale(app, root):
    db = shutil.copytree(REF / "store", root / "db")
    args = ["--workspace", db, "--recovery", root / "private"]
    with window(app, root, None, args=args) as w:
        mouse(w)
        listing, detail = details(w)
        accounts(app, db, "hide", "Codex", 0)
        accounts(app, db, "show", "Codex", 1)
        before = image(db)
        refused = toggle(w)
        assert refused not in (listing, detail) and image(db) == before
        send_key(w, 19, 4)
        assert next_frame(w) == listing
        assert click(w, 250, 134) == detail
        hidden = toggle(w)
        assert hidden != listing and b'1 3 "Codex" "codex" 0 ' in accounts(
            app, db, "list"
        )
        w.close()
    print(
        "PASS stale visible version refused without notification, Ctrl+R reload permits exact new version"
    )


def selectors(app, root):
    db = shutil.copytree(REF / "store", root / "db")
    ident = accounts(app, db, "workspace-id").decode().strip()
    other = ("0" if ident[0] != "0" else "1") + ident[1:]
    accounts(
        app, db, "import", body=b"=" + profile("Other", "claude") + profile("Café")
    )
    before = image(db)
    for name, ver, key, idx, op in [
        ("Other", 1, ident, 1, "hide"),
        ("Café", 2, ident, 2, "hide"),
        ("Café", 1, other, 2, "hide"),
        ("Café", 1, ident, 1, "hide"),
        ("Cafe", 1, ident, 2, "hide"),
        ("Café", 1, ident, 2, "show"),
    ]:
        accounts(app, db, "desktop-" + op, name, ver, key, idx, expected=2)
        assert image(db) == before
    note = db / "provider-change"
    sentinel = root / "external"
    sentinel.write_bytes(b"unused")
    note.symlink_to(sentinel)
    accounts(app, db, "desktop-hide", "Café", 1, ident, 2, expected=2)
    assert note.is_symlink() and sentinel.read_bytes() == b"unused"
    note.unlink()
    assert image(db) == before
    with window(
        app, root, None, args=["--workspace", db, "--recovery", root / "private"]
    ) as w:
        mouse(w)
        listing, _ = details(w)
        assert toggle(w) != listing
        assert note.read_bytes() == "Café".encode()
        assert b'1 1 "Other" "claude" 1 ' in accounts(app, db, "picker")
        accounts(app, db, "resolve", "Café", 2, "codex", expected=2)
        w.close()
    print(
        "PASS exact workspace, original row, UTF-8 name, Codex command, expected state, stale version, symlink refusal"
    )


def last(app, root):
    db = shutil.copytree(REF / "store", root / "db")
    accounts(app, db, "import", body=b"=" + profile("Only"))
    with window(
        app, root, None, args=["--workspace", db, "--recovery", root / "private"]
    ) as w:
        mouse(w)
        listing, detail = details(w)
        before = image(db)
        assert toggle(w) not in (listing, detail)
        assert image(db) == before and b'"Only"' in accounts(app, db, "picker")
        send_key(w, 19, 4)
        assert next_frame(w) == listing
        w.close()
    print("PASS last enabled provider retained, retry reload is read-only")


def disabled(app, root):
    db, args = fixture(app, root, ids=(61,), profiles={61: "Codex"})
    peer = root / "Codex"
    peer.write_text(
        MIXED.replace(
            'assert call("turn/start")["input"][0]["text"] == "b"',
            """
    answer = call("turn/start")["input"][0]["text"]
    path.with_suffix(".last").write_text(answer)
    """,
        )
    )
    peer.chmod(0o700)
    peer.with_suffix(".finish").touch()
    with window(app, root, None, args=args[:-1] + [f"Codex={peer}"]) as w:
        bind(w)
        offer(w)
        mouse(w)
        paste(w, b"remember")
        send_key(w, 28)
        next_frame(w)
        send_key(w, 28, 12)
        completed(w)
        first = messages(app, db)
        assert len(first) == 2 and b"remember" in first[1]
        peer.with_suffix(".last").unlink()
        opening, _ = details(w)
        assert toggle(w) != opening
        assert b'"Codex"' not in accounts(app, db, "picker")
        for name in ("Claude", "Brainshell", "OpenCode"):
            accounts(app, db, "hide", name, 0)
        accounts(app, db, "hide", "ChatGPT", 0, expected=2)
        send_key(w, 1)
        paste(w, b"no")
        send_key(w, 28)
        refusal = next_frame(w)
        assert refusal[:4] == bytes.fromhex("011288ff")
        drain(
            w,
            lambda: (
                len(
                    Path(f"/proc/{w.child.pid}/task/{w.child.pid}/children")
                    .read_text()
                    .split()
                )
                == 2
            ),
        )
        assert messages(app, db) == first and not peer.with_suffix(".last").exists()
        details(w)
        assert toggle(w) == opening
        assert b'"Codex"' in accounts(app, db, "picker")
        send_key(w, 1)
        send_key(w, 30, 4)
        paste(w, b"again")
        send_key(w, 28)
        next_frame(w)
        send_key(w, 28, 12)
        drain(w, lambda: len(messages(app, db)) == 4)
        result = messages(app, db)
        assert (
            len(result) == 4
            and result[:2] == first
            and b"remember" in result[-1]
            and b"again" in result[-1]
        )
        w.close()
    print(
        "PASS offline Hide prevents delivery, Show restores sending with exact prior history"
    )


if __name__ == "__main__":
    for case in (cancellation, stale, selectors, last, disabled):
        with tempfile.TemporaryDirectory() as tmp:
            case(Path(sys.argv[1]).resolve(), Path(tmp))
