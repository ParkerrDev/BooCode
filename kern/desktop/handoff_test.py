"""Crash boundaries between the shared branch frame and the private desktop checkpoint."""
from contextlib import closing, contextmanager
from dataclasses import replace
from pathlib import Path
import fcntl
import os
from statistics import median
import subprocess
import sys
import tempfile
from time import perf_counter_ns
from unittest.mock import patch

from delivery_editor import editors
from host import Display, connect
from panes_test import check_order, click, image, store
from picker_test import CUSTOM, draw, edit, labels, review, workspace
from recovery import Autosave, Recovery
from forms.storage import decode
import handoff
import picker


@contextmanager
def refused(reason):
    try:
        yield
    except (OSError, ValueError) as error:
        assert reason in str(error), error
    else:
        raise AssertionError(reason)


def directory(scene):
    return scene.directory.with_name(scene.directory.name + "-private")


def receipt(scene):
    marker, = directory(scene).glob("*.handoff.ktb")
    return marker


def lost(root, name, *, before=False, profile="Codex", size=0):
    scene = workspace(root, name)
    stage = picker.staged

    @contextmanager
    def stop(*args):
        with stage(*args) as preview:
            yield preview
            if before:
                raise OSError("before acknowledgement")
        raise OSError("lost acknowledgement")

    with closing(Recovery(scene, directory(scene), 1)) as rec, connect(scene) as w:
        if size:
            w.send(29, 2)
            w.send(31, 2, size, size-3, "x" * (size-3) + "猫")
        else:
            edit(w)
        rec.save(w.editors())
        original = editors(w.editors())
        with closing(picker.Picker(scene, w.action(50)[1], rec, w.editors())) as page:
            choice = review(page, profile, f"Hand off to {profile} on a new branch", "Hand off")
            with patch.object(picker, "staged", stop), refused("acknowledgement"):
                page.apply(w.handover(), choice, rec)
        assert editors(w.editors()) == original
    check_order(scene, 61, 62 if before else 63)
    marker = receipt(scene)
    assert marker.stat().st_mode & 0o777 == 0o600
    assert original[1].text.encode() not in marker.read_bytes()
    assert original[1].text.encode() not in (scene.directory / "log.ktl").read_bytes()
    row, = decode(marker.read_bytes()).rows
    assert row[5:8] == (1, 62, 63) and row[-1] == profile
    return scene, original


@contextmanager
def reopened(scene, pane=2, slot=1):
    with closing(Recovery(scene, directory(scene), slot, opening=True)) as rec:
        with closing(Display(scene, recovery=rec)) as display:
            w = display.window
            w.send(29, pane)
            with closing(picker.Picker(scene, w.action(50)[1], rec, w.editors())) as page:
                yield rec, w, page


def check_unavailable(scene, pane=2, slot=1):
    with reopened(scene, pane, slot) as (rec, w, page):
        assert page.offer is None
        assert all(node.key != "picker-copy" for node in page.window.tree)
        assert not picker.recovery_hint(scene, rec, w.editors())


def stopped_process(root):
    # The child dies after the shared commit, before the UI sees the
    # replacement. Its renderer and slot lease must close with the pipes.
    scene = workspace(root, "killed")
    child = subprocess.run([sys.executable, "-B", __file__, "--interrupt", str(root)],
                           capture_output=True, timeout=15)
    assert child.returncode == 74, (child.returncode, child.stderr)
    check_order(scene, 61, 63)
    with reopened(scene) as (rec, w, page):
        assert page.offer and page.offer.origin == 62
        _, args = click(page.window, "picker-copy")
        save = rec.save

        def locked(data):
            with (scene.directory / "lock").open("a+b") as handle:
                try:
                    fcntl.flock(handle, fcntl.LOCK_EX | fcntl.LOCK_NB)
                except BlockingIOError:
                    return save(data)
                raise AssertionError("writer entered before private publication")

        with patch.object(rec, "save", locked), closing(page.recover(w.handover(), w.editors(), rec, args)) as new:
            assert editors(new.window.editors())[1].text == "Private π\n漢字"
    print("handoff: abrupt client exit, slot release and writer exclusion through private save")


def interrupt_child(root):
    from host import Workspace
    scene = Workspace(root / "killed", editable=True)
    with closing(Recovery(scene, directory(scene), 1)) as rec, connect(scene) as w:
        edit(w)
        rec.save(w.editors())
        with closing(picker.Picker(scene, w.action(50)[1], rec, w.editors())) as page:
            choice = review(page, "Codex", "Hand off to Codex on a new branch", "Hand off")
            with closing(page.apply(w.handover(), choice, rec)):
                os._exit(74)


def interrupted(root):
    cancelled, original = lost(root, "cancelled", before=True)
    check_unavailable(cancelled)
    with reopened(cancelled) as (_, w, _):
        assert editors(w.editors()) == original
    for size, profile in ((0, "Codex"), (262144, CUSTOM)):
        scene, original = lost(root, f"lost-{size}", profile=profile, size=size)
        store(scene, "compact")
        check_unavailable(scene, slot=2)
        shared = image(scene)
        with reopened(scene) as (rec, w, page):
            assert "pane 2" in picker.recovery_hint(scene, rec, w.editors())
            # The GTK focus click reaches dispatch even on an empty editor.
            timer = Autosave(rec, None, None, w.editors, None)
            timer.handoff_snapshot = w.editors()
            w.send(29, 1)
            w.send(38, 2, 0, 0)
            timer.changed()
            assert timer.generation == 0 and timer.handoff_snapshot == w.editors()
            assert not editors(w.editors())[1].text
            assert page.offer and page.offer.provider == profile
            for width, height in ((320, 240), (480, 360), (1420, 900)):
                draw(scene, page.window, width, height)
                assert "Copy private draft from thread 62" in labels(page.window)
                assert page.window.action(18)[0] == "ignore"
                assert click(page.window, "picker-copy") == ("recover-handoff", (62, 63))
            assert page.window.action(15)[0] == "back"
            assert not editors(w.editors())[1].text
        with reopened(scene) as (rec, w, page):
            before = rec.revision
            cmd, args = click(page.window, "picker-copy")
            assert cmd == "recover-handoff"
            with refused("Review"):
                page.recover(w.handover(), w.editors(), rec, (61, 63))
            with patch.object(handoff, "Display", side_effect=ValueError("paint failed")), refused("paint"):
                page.recover(w.handover(), w.editors(), rec, args)
            assert rec.revision == before and not editors(w.editors())[1].text
            with patch.object(rec, "request", wraps=rec.request) as requests, closing(
                    page.recover(w.handover(), w.editors(), rec, args)) as copied:
                assert [call.args[0] for call in requests.call_args_list] == ["copy-offer", "checkpoint"]
                assert rec.revision == before + 1 and copied.window.active == 2
                assert editors(copied.window.editors()) == (original[0], replace(original[1], thread=63))
                with refused("changed"):
                    page.recover(w.handover(), w.editors(), rec, args)
        with reopened(scene) as (rec, w, page):
            assert not page.offer and editors(w.editors())[1] == replace(original[1], thread=63)
            # Clearing a recovered draft never offers the old copy again.
            w.send(11, 2, value="a")
            w.send(6)
            assert not editors(w.editors())[1].text
            rec.save(w.editors())
        check_unavailable(scene)
        assert image(scene) == shared
        store(scene, "save-layout", 61, 62)
        with reopened(scene) as (_, w, _):
            assert editors(w.editors()) == original
    print("handoff: cancellation, lost acknowledgement, compaction, full editor, directed selection and clear")


def changed(root):
    for reason in ("source", "branch", "edit", "retarget", "panes", "identity", "typing", "checkpoint"):
        scene, _ = lost(root, "stale-" + reason)
        with reopened(scene) as (rec, w, page):
            assert page.offer
            _, args = click(page.window, "picker-copy")
            if reason in ("source", "branch"):
                store(scene, "message", 62 if reason == "source" else 63, "later", "user", data=b"later")
            if reason == "edit":
                store(scene, "edit", 1190, data=b"changed")
            if reason == "retarget":
                other = review(page, "Claude", "Return to Claude", "Done")
                with closing(page.apply(w.handover(), other)):
                    pass
            if reason == "panes":
                store(scene, "save-layout", 63, 61)
            if reason == "identity":
                (scene.directory / "sync-id").write_bytes(bytes(16))
            if reason == "typing":
                w.send(14, value="newer typing")
            if reason == "checkpoint":
                rec.save(w.editors())
            revision = rec.revision
            shared, state = image(scene), w.handover()
            with refused("changed"):
                page.recover(state, w.editors(), rec, args)
            assert image(scene) == shared and rec.revision == revision and w.handover() == state
            assert not picker.recovery_hint(scene, rec, w.editors())
    print("handoff: changed transcripts, recipient, workspace, pane order, revision and newer typing refused")


def protected(root):
    scene = workspace(root, "occupied")
    with closing(Recovery(scene, directory(scene), 1)) as rec, connect(scene) as w:
        edit(w)
        rec.save(w.editors())
        with closing(picker.Picker(scene, w.action(50)[1])) as page:
            choice = review(page, "Codex", "Hand off to Codex on a new branch", "Hand off")
            identity = scene.directory / "sync-id"
            scope = identity.read_bytes()
            identity.write_bytes(bytes(16))
            with refused("Workspace changed"):
                page.apply(w.handover(), choice, rec)
            identity.write_bytes(scope)
            target = replace(editors(w.editors())[1], thread=63)
            with closing(picker.Picker(scene, w.action(50)[1])) as other:
                w.send(14, value="unsaved")
                with refused("Save the original"):
                    other.apply(w.handover(), choice, rec)
            rec.save(w.editors())
            target.checkpoint(rec, "already here")
            with refused("already has"):
                page.apply(w.handover(), choice, rec)
        check_order(scene, 61, 62)
    broken, _ = lost(root, "broken")
    marker = receipt(broken)
    marker.write_bytes(marker.read_bytes()[:-1])
    with reopened(broken) as (rec, w, page):
        assert page.warning and not page.offer and rec.task is None
        w.send(14, value="still editable")
        rec.save(w.editors())
    print("handoff: unsaved original, occupied successor and corrupt private record refused")


def probe_scene(root, case, size):
    if case == "absent":
        scene = workspace(root, f"{case}-{size}")
    else:
        scene, _ = lost(root, f"{case}-{size}")
        if case == "current":
            return scene
    with connect(scene) as w, closing(Recovery(scene, directory(scene), 1)) as rec:
        parked = replace(editors(w.editors())[0], thread=1001, space=size)
        parked.checkpoint(rec, "x" * size)
    return scene


def read_count(rec):
    # Linux counts bytes returned by reads even with a warm page cache.
    io = Path(f"/proc/{rec.task.pid}/io")
    if not io.exists():
        return None
    fields = dict(line.split(": ") for line in io.read_text().splitlines())
    return int(fields["rchar"])


def probes(root):
    for case in ("absent", "expired", "current"):
        scene = probe_scene(root, case, 1024 * 1024)
        with closing(Recovery(scene, directory(scene), 1)) as rec, connect(scene) as w:
            snapshot = w.editors()
            if case != "current":
                # A negative probe must skip both the saved and live editor bytes.
                snapshot = b"1\n1 61 0 1 0 0 262144\n" + b"x"*262144
            before = read_count(rec)
            offer = handoff.available(picker.TOOL, scene, rec, snapshot)
            middle = read_count(rec)
            assert handoff.pending(rec, snapshot) == offer
            end = read_count(rec)
            if case == "current":
                assert offer and (offer.origin, offer.dest) == (62, 63)
            else:
                assert offer is None
                if before is not None:
                    assert middle - before <= 1100 and end - middle >= 1024 * 1024
            # Even a valid record cannot authorize a copy after damage
            # to the main checkpoint. A negative probe only hides a button.
            saved, = directory(scene).glob("*.desktop.1.ktb")
            saved.write_bytes(saved.read_bytes()[:-1])
            if case != "current":
                assert handoff.pending(rec, snapshot, advisory=True) is None
            with refused("table checksum mismatch"):
                handoff.pending(rec, snapshot, advisory=case == "current")
            assert rec.task is None
    print("handoff: absent and expired records skip editor bytes, fresh offers and copies revalidate")


def live_budget(root):
    scene, _ = lost(root, "live-budget")
    with reopened(scene) as (rec, w, page):
        expected = page.offer
        snapshot = w.editors()
        for delta in (0, 1):
            n = 262144 - expected.size + delta
            live = f"2\n1 61 0 1 0 {n} {n}\n".encode() + b"a"*n + b"1 63 0 2 0 0 0\n"
            assert editors(live)[1].space == expected.size - delta
            for advisory in (True, False):
                result = handoff.pending(rec, live, advisory=advisory)
                assert result == (None if delta else expected)
            result, block = handoff.query_offer(rec, live, "copy-offer", 2)
            assert result == (None if delta else expected)
            assert (block is None) == bool(delta)
        assert rec.revision == expected.revision and w.editors() == snapshot
    print("handoff: full live budget and first excess byte agree for hint, review and copy")


def measure_opens(root):
    for case, size in (("absent", 32), ("absent", 262144), ("absent", 1048576),
                       ("expired", 1048576), ("current", 0)):
        scene = probe_scene(root, case, size)
        saved, = directory(scene).glob("*.desktop.1.ktb")
        samples = {False: [], True: []}
        for pair in range(23):
            for advisory in ((False, True) if pair % 2 else (True, False)):
                with connect(scene) as w:
                    start = perf_counter_ns()
                    with closing(Recovery(scene, directory(scene), 1)) as rec:
                        rec.restore(w)
                        check = perf_counter_ns()
                        offer = handoff.pending(rec, w.editors(), advisory=advisory)
                        end = perf_counter_ns()
                        assert bool(offer) == (case == "current")
                        if pair >= 3:
                            samples[advisory].append((end - start, end - check))

        def medians(advisory):
            return tuple(round(median(v) / 1e6, 3) for v in zip(*samples[advisory]))
        print(case, saved.stat().st_size, "bytes, median (reopen, check) ms, full", medians(False),
              "probe", medians(True))


def measure(root):
    scene = workspace(root, "bench")
    baseline = image(scene)
    samples = {"plain": [], "private": [], "check": []}
    with connect(scene) as w, closing(Recovery(scene, directory(scene), 1)) as rec:
        edit(w)
        rec.save(w.editors())
        state = w.handover()
        with closing(picker.Picker(scene, w.action(50)[1])) as page:
            choice = review(page, "Codex", "Hand off to Codex on a new branch", "Hand off")
            for pair in range(23):
                for mode in (("plain", "private") if pair % 2 else ("private", "plain")):
                    start = perf_counter_ns()
                    with closing(page.apply(state, choice, rec if mode == "private" else None)) as new:
                        elapsed = perf_counter_ns() - start
                        if pair >= 3:
                            samples[mode].append(elapsed)
                        if mode == "private":
                            with connect(scene) as empty:
                                snapshot = empty.editors()
                                start = perf_counter_ns()
                                hint = picker.recovery_hint(scene, rec, snapshot)
                                elapsed = perf_counter_ns() - start
                                assert hint and "pane 2" in hint
                                if pair >= 3:
                                    samples["check"].append(elapsed)
                        assert new.window.record()[1] == w.record()[1]
                    # Only this synthetic workspace is reset between pairs.
                    for name, content in image(scene).items():
                        target = scene.directory / name
                        if name not in baseline and name != "sync-id":
                            target.unlink()
                        elif name in baseline and content != baseline[name]:
                            target.write_bytes(baseline[name])
    for name, result in samples.items():
        assert len(result) == 20
        print(name, "median ms", f"{median(result)/1e6:.3f}")


if __name__ == "__main__":
    if len(sys.argv) == 3 and sys.argv[1] == "--interrupt":
        interrupt_child(Path(sys.argv[2]))
    with tempfile.TemporaryDirectory(dir="/var/tmp") as folder:
        if sys.argv[1:] == ["--measure-opens"]:
            measure_opens(Path(folder))
            sys.exit(0)
        if sys.argv[1:] == ["--measure"]:
            measure(Path(folder))
            sys.exit(0)
        stopped_process(Path(folder))
        interrupted(Path(folder))
        changed(Path(folder))
        protected(Path(folder))
        probes(Path(folder))
        live_budget(Path(folder))
