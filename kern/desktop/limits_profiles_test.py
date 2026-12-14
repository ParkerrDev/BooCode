"""Real, isolated profile transactions with the native limits renderer."""
from contextlib import ExitStack, closing
import os
from pathlib import Path
import subprocess
import tempfile

from catalog_test import click
from host import HERE, Workspace, connect
from limits import limits_page
from limits_test import BACK, IGNORE, NOW, REF, frame, has, repaint, supply
from panes_test import fixture, image
from statistics_test import labels, redraw


def query(scene, *command, data=b""):
    result = subprocess.run([HERE / "build/accounts", scene.directory, *command],
                            input=data, capture_output=True, check=True, timeout=15)
    return result.stdout


def profile(name, command="codex"):
    raw = name.encode()
    cmd = command.encode()
    return str(len(raw)).encode() + b":" + raw + f" {len(cmd)}:".encode() + cmd + b" [] - - -\n"


def reject(scene, reason, fn, *args):
    before = image(scene)
    try:
        fn(*args)
    except ValueError as error:
        assert reason in str(error), error
    else:
        raise AssertionError("Expected refusal")
    assert image(scene) == before


def editor(scene, w):
    redraw(w, "limits-add")
    frame(scene, w)
    assert w.action(7) == w.action(13) == w.action(85) == IGNORE
    assert w.record()[1] == b"" and w.action(16, 5) == ("fits", ())
    w.send(14, 0, 0, 0, "Discard me")
    w.send(11, 2, 0, 0, "z")
    assert w.record()[1] == b""
    w.send(11, 3, 0, 0, "z")
    assert w.record()[1] == b"Discard me"
    repaint(w, w.action(15))
    redraw(w, "limits-add")
    w.send(11, 2, 0, 0, "z")
    assert w.record()[1] == b""
    redraw(w, "limits-discard")
    redraw(w, "limits-add")
    assert w.action(18) == click(w, "limits-save") == ("limit-add", ())
    assert w.action(19) == ("warning", (0,))


def write_flow(root, size):
    scene = fixture(root, f"local-{size[0]}")
    reject(scene, "writable", limits_page, Workspace(scene.directory))
    before = image(scene)
    with ExitStack() as stack:
        workspace = stack.enter_context(connect(scene))
        workspace.send(14, 0, 0, 0, "Uncommitted prompt")
        workspace.send(14, 0, 0, 0, "!")
        workspace.send(0, 1)
        saved = workspace.handover()
        assert workspace.action(76) == ("limits", ())
        page = stack.enter_context(closing(limits_page(scene, now=NOW)))
        w = page.window
        w.send(16, 0, *size)
        frame(scene, w)
        assert {"Codex", "In picker", "No limits feed. Remaining usage is unknown."} <= set(labels(w))
        assert not {"Claude", "OpenCode", "Signed in", "Signed out"}.intersection(labels(w))
        redraw(w, "limits-profile-1")
        frame(scene, w)
        assert {"Hide", "Sign-in status, quota and credits are unknown."} <= set(labels(w))
        assert not has(w, "limits-use-reset")
        redraw(w, "limits-back")
        editor(scene, w)
        for value in ("", "cOdEx", "bad/name", "two\nrows", "é" * 25, "   "):
            w.send(11, 2, 0, 0, "a")
            if value:
                w.send(14, 0, 0, 0, value)
            reject(scene, "48 UTF-8 bytes", page.change, *w.action(18), w.record()[1])
            assert w.record()[1] == value.encode()
        assert image(scene) == before
        w.send(11, 2, 0, 0, "a")
        w.send(14, 0, 0, 0, "Café Work")
        frame(scene, w)
        added = stack.enter_context(closing(page.change(*click(w, "limits-save"), w.record()[1])))
        w = added.window
        w.send(16, 0, *size)
        frame(scene, w)
        assert "Café Work" in labels(w)
        codex = query(scene, "get", "Codex", "0")
        expected = codex.replace(b"5:Codex", "10:Café Work".encode())
        assert query(scene, "get", "Café Work", "1") == expected
        redraw(w, "limits-profile-2")
        hide = click(w, "limits-visibility")
        assert hide == ("limit-hide", (2, 1, *"Café Work".encode()))
        hidden = stack.enter_context(closing(added.change(*hide)))
        reject(scene, "Ctrl+R", added.change, *hide)
        assert "Café Work".encode() not in query(scene, "picker")
        w = hidden.window
        w.send(16, 0, *size)
        frame(scene, w)
        assert {"Café Work", "Hidden"} <= set(labels(w))
        redraw(w, "limits-profile-2")
        assert "Show" in labels(w) and "Hide" not in labels(w)
        show = click(w, "limits-visibility")
        assert show == ("limit-show", (2, 2, *"Café Work".encode()))
        with closing(hidden.change(*show)) as shown:
            assert labels(shown.window).count("In picker") == 2
            assert "Café Work".encode() in query(scene, "picker")
            assert query(scene, "get", "Café Work", "3") == expected
            assert shown.window.action(15) == BACK
        assert workspace.handover() == saved
        workspace.send(11, 2, 0, 0, "z")
        assert workspace.record()[1] == b"Uncommitted prompt"
        workspace.send(11, 3, 0, 0, "z")
        assert workspace.record()[1] == b"Uncommitted prompt!"
        assert all(b"Uncommitted prompt" not in blob for blob in image(scene).values())


def provenance(root):
    scene = fixture(root, "provenance")
    data = (profile("Hydronautica") + profile("Main", "claude") + profile("Third", "Codex") +
            profile("Custom", "/synthetic/codex") + profile("Third local"))
    query(scene, "import", data=b"=" + data)
    query(scene, "hide", "Third local", "1")
    source = root / "readings.kn"
    source.write_bytes((REF / "sample.kn").read_bytes())
    with closing(limits_page(scene, source, now=NOW)) as page:
        w = page.window
        w.send(16, 0, 480, 360)
        redraw(w, "limits-accounts")
        frame(scene, w)
        assert labels(w).count("Hydronautica") == 1
        assert {"Third local", "Hidden", "In picker"} <= set(labels(w))
        assert "Custom" not in labels(w)
        for key in ("limits-linked-1", "limits-linked-3"):
            redraw(w, key)
            assert not has(w, "limits-visibility")
            redraw(w, "limits-back")
        redraw(w, "limits-profile-1")
        assert {"In picker", "Hide", "Snapshot", "Pro Lite"} <= set(labels(w))
        assert "Reported hidden" not in labels(w)
        redraw(w, "limits-back")
        redraw(w, "limits-windows")
        redraw(w, "limits-member-4")
        frame(scene, w)
        cmd = click(w, "limits-visibility")
        assert cmd == ("limit-hide", (1, 1, *b"Hydronautica"))
        source.write_bytes(b"invalid replacement")
        with closing(page.change(*cmd)) as changed:
            w = changed.window
            redraw(w, "limits-profile-1")
            assert {"Hidden", "Show", "Pro Lite"} <= set(labels(w))
            stale = click(w, "limits-visibility")
            query(scene, "update", "Hydronautica", "2", data=b"=" + profile("Hydronautica", "claude"))
            reject(scene, "Ctrl+R", changed.change, *stale)
            assert b"Hydronautica" not in query(scene, "picker")
    with closing(limits_page(scene)) as current:
        assert "Hydronautica" not in labels(current.window)
        assert "Third local" in labels(current.window)
    # A reading with the same name and a different case remains unrelated.
    supply(source, '0 "third local" 1 1 ~ "Current" 9 ~', "")
    with closing(limits_page(scene, source)) as page:
        w = page.window
        redraw(w, "limits-accounts")
        redraw(w, "limits-profile-1")
        assert not has(w, "limits-use-reset") and "Show" in labels(w)
        redraw(w, "limits-back")
        redraw(w, "limits-linked-1")
        assert not has(w, "limits-visibility")
    injected = b"table limit_profiles {\nid version name command enabled supported lean\n}\n"
    source.write_bytes(source.read_bytes() + injected)
    reject(scene, "invalid limits snapshot", limits_page, scene, source)
    source.write_bytes((REF / "sample.kn").read_bytes() + b"table reports {\nid\n}\n")
    reject(scene, "Invalid limits snapshot", limits_page, scene, source)


def boundaries(root):
    scene = fixture(root, "single")
    query(scene, "import", data=b"=" + profile("One"))
    with closing(limits_page(scene)) as page:
        w = page.window
        redraw(w, "limits-profile-1")
        reject(scene, "at least one", page.change, *click(w, "limits-visibility"))
    scene = fixture(root, "none")
    query(scene, "import", data=b"=" + profile("Single", "claude"))
    with closing(limits_page(scene)) as page:
        assert "No Codex profiles configured." in labels(page.window)
        redraw(page.window, "limits-add")
        page.window.send(14, 0, 0, 0, "é" * 24)
        with closing(page.change(*page.window.action(18), page.window.record()[1])) as created:
            assert "é" * 24 in labels(created.window)
    scene = fixture(root, "oversize")
    # Command escaping can make an otherwise valid list exceed the page budget.
    rows = b"".join(profile(f"Other {i}", "x" + "\x01" * 4095) for i in range(22))
    query(scene, "import", data=b"=" + profile("Local") + rows)
    reject(scene, "512 KiB", limits_page, scene)


def paging(root):
    scene = fixture(root, "maximum")
    names = ["Profile " + str(i) for i in range(63)] + ["W" * 48]
    query(scene, "import", data=b"=" + b"".join(map(profile, names)))
    query(scene, "hide", names[-1], "1")
    with closing(limits_page(scene)) as page:
        w = page.window
        w.send(16, 0, 480, 360)
        seen = []
        for _ in range(64):
            frame(scene, w)
            seen.extend(label for label in labels(w) if label in names)
            if not has(w, "limits-next"):
                break
            redraw(w, "limits-next")
        assert seen == names
        redraw(w, "limits-profile-64")
        frame(scene, w)
        assert {"Show", "Hidden", names[-1]} <= set(labels(w))
        with closing(page.change(*click(w, "limits-visibility"))) as refreshed:
            refreshed.window.send(16, 0, 480, 360)
            assert names[-1] in labels(refreshed.window)
            assert not has(refreshed.window, "limits-next")
        redraw(w, "limits-back")
        redraw(w, "limits-add")
        w.send(14, 0, 0, 0, "One too many")
        reject(scene, "64 providers", page.change, *w.action(18), w.record()[1])
    rows = '\n'.join(f'0 "Extra {i}" 0 0 ~ "Signed out" ~ ~' for i in range(32))
    with closing(limits_page(scene, supply(root / "extra.kn", rows, ""))) as page:
        w = page.window
        w.send(16, 0, 1420, 1800)
        redraw(w, "limits-accounts")
        for first in (1, 33, 65):
            frame(scene, w)
            assert f"{first} to {first + 31} of 96" in labels(w)
            if first < 65:
                redraw(w, "limits-next")
        redraw(w, "limits-linked-32")
        assert "Extra 31" in labels(w) and not has(w, "limits-visibility")


if __name__ == "__main__":
    with tempfile.TemporaryDirectory(dir=os.environ.get("TMPDIR", "/var/tmp")) as folder:
        root = Path(folder)
        for size in ((480, 360), (1420, 900)):
            write_flow(root, size)
        provenance(root)
        boundaries(root)
        paging(root)
    print("limits profiles: add, picker changes, conflicts, snapshots, bounds and parked undo passed")
