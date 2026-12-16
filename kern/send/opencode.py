"""Bound OpenCode on a disposable workspace, native controller and synthetic child."""
from pathlib import Path
from struct import pack
import subprocess
import tempfile

from handoff import (PROVIDER, ROOT, Put, Table, accepted, compact, encode, fixture, image,
                     interrupt, launch_store, parse, record, refused, release, resolve,
                     rows, run, success, target, window)


def command(store):
    return [ROOT / "watch", ROOT, store, "61", "OpenCode", PROVIDER / "opencode_fixture.py",
            "6000", "bound", "preview"]


def prompt(case):
    return (case + ' "π"\n').encode()


def preview(turn, *parts):
    data = bytearray(b"P3P1" + turn)
    offset = 0
    for part in parts:
        raw = part.encode()
        data.extend(pack("<II", offset, len(raw)) + raw)
        offset += len(raw)
    return bytes(data)


def delivery(work):
    for case, parts in (("split", ("π🦀", "\n\n", "next\nline")), ("usage", ("final",)),
                        ("malformed", ()), ("stopmeta", ("waiting",))):
        store, address = fixture(work, case, "OpenCode")
        success(run(store, "save-layout", "61"))
        assert accepted(run(store, "send-target", "61", "desktop")) == (
            address[0], 3, 61, 1, "OpenCode", address[1].decode(), None)
        with window(store, address) as w:
            launch, query = release(w, prompt(case))
            with subprocess.Popen(command(store), stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                                  stderr=subprocess.PIPE) as child:
                child.stdin.write(launch)
                child.stdin.flush()
                prefix = child.stdout.readline()
                key = prefix.split()[2]
                assert prefix == b"started 61 " + key + b" 0\n"
                proof = resolve(store, query)
                assert proof[64:96] == key
                w.call("settle", "active", proof)
                expected = preview(key, *parts)
                if case == "stopmeta":
                    assert child.stderr.read(len(expected)) == expected
                    refused(run(store, "recover", "61", key), b"already has a running agent")
                    out, err = child.communicate(b"!", timeout=10)
                    assert not err
                else:
                    out, err = child.communicate(timeout=10)
                    assert err == expected, err
                assert child.returncode == 0, out
            row, = parse(out.decode()).rows
            status = {"malformed": "failed", "stopmeta": "stopped"}.get(case, "idle")
            assert row == (61, key.decode(), row[2], status)
            assert rows(store, "send_tickets")[0][-2:] == (prompt(case).decode(), key.decode())
            assert target(store, "OpenCode", key.decode())[2]
            compact(store)
            assert resolve(store, query) == proof and not rows(store, "live_turns")
            assert not rows(store, "reply_context")
            message = rows(store, "messages")[-1]
            assert message[0] == row[2]
            if status == "idle":
                assert message[2:4] == ("assistant", "".join(parts))
                usage, = rows(store, "reply_usage")
                assert usage[1:4] == (row[2], "", "opencode")
                assert usage[5:] == ((9, 12, 4, 16, 9, 187500) if case == "usage" else (None,)*6)
            else:
                assert message[2:4] == ("error", "Stopped" if case == "stopmeta" else
                                        "Invalid structured provider response")
                assert not rows(store, "reply_usage")
            refused(launch_store(store, launch, "OpenCode"), b"already decided")
            w.call("done", "idle")
    print("OpenCode: bound acceptance, UTF-8 preview, saved usage, failure, stop and replay passed")


def recovery(work):
    store, address = fixture(work, "recover", "OpenCode")
    with window(store, address) as w:
        text = prompt("split")
        launch, query = release(w, text)
        raw = success(launch_store(store, launch, "OpenCode"))
        key = raw[:32]
        root = bytes(work / "project")
        assert raw[32:] == (pack("<IIq6I", 1, 0, 61, 1, 0, 0, 0, 0, len(text)) +
                            text + pack("<I", len(root)) + root)
        interrupt(w)
    compact(store)
    assert accepted(run(store, "recover", "61", key)) == (61, key.decode(), None, "stopped")
    with window(store, address) as w:
        proof = resolve(store, query)
        assert proof[64:96] == key
        w.call("settle", "reconciled", proof)
    refused(launch_store(store, launch, "OpenCode"), b"already decided")
    assert len(rows(store, "reply_turns")) == 1 and not rows(store, "reply_usage")
    print("OpenCode: lost acknowledgement, orphan recovery and exactly one acceptance passed")


def stale(work):
    store, address = fixture(work, "stale", "OpenCode")
    preset = (1, 0, "OpenCode", "opencode", 1, None, None, None)
    for name, fields, row in (
        ("provider_profiles", "id version name command argc home usage_file usage_account", preset),
        ("provider_args", "id value", (1, "run")),
    ):
        (store / f"{name}.ktb").write_bytes(encode(Table(tuple(fields.split()), (row,))))
    assert target(store, "OpenCode") == address
    success(run(store, "save-layout", "61"))
    extra = work / "second"
    extra.mkdir()
    stat = extra.stat()
    folders = Put("projects", 1, (3, "Turn fixture", "folder_identities", None))
    identity = f"{stat.st_dev}:{stat.st_ino}"
    with window(store, address) as w:
        launch, query = release(w, prompt("usage"))
        clean = image(store)
        for bad in (launch[:-1], launch + b"x", query, launch[:-1] + b"!"):
            refused(launch_store(store, bad, "OpenCode"))
        refused(subprocess.run([*command(store), "review", "1000"], input=launch,
                               capture_output=True, timeout=5), b"review requires Grok")
        assert image(store) == clean
        changes = [
            [Put("disabled", 1, (1, "OpenCode"))],
            [Put("thread_models", 1, (61, "team/unit"))],
            [Put("thread_effort", 1, (61, "high"))],
            [Put("thread_speed", 1, (61, "fast"))],
            [Put("thread_folders", 1, (61, str(extra)))],
            [Put("provider_args", 1, (1, "other"))],
            [folders, Put("folder_identities", 1, (3, 3, str(extra), identity))],
            [Put("folder_identities", 1, (3, 3, str(extra), identity))],
            [Put("folder_identities", 1, (2, 3, str(work / "project"), "1:2"))],
        ]
        for index, value in ((2, "Renamed"), (3, "other"), (5, "/offline"),
                             (6, "/offline/usage"), (7, "synthetic")):
            changed = list(preset)
            changed[1], changed[index] = 1, value
            changes.append([Put("provider_profiles", 1, tuple(changed))])
        for ops in changes:
            before = clean + record(ops)
            (store / "log.ktl").write_bytes(before)
            for profile in ("OpenCode", "desktop"):
                refused(run(store, "send-target", "61", profile))
            refused(run(store, "desktop-target", "61", address[0], "3", "1", "0"))
            refused(run(store, "watch-start", "61", "OpenCode", data=b"x"))
            refused(launch_store(store, launch, "OpenCode"))
            assert image(store) == before
        # A new valid project folder has a different route. Neither a fresh
        # profile argument nor a fresh folder can rebind this dispatch.
        for ops, profile in (
            ([folders, Put("folder_identities", 1, (2, 3, str(extra), identity))], "OpenCode"),
            ([Put("threads", 1, (61, 3, None, "New thread", "Claude", "idle", None)),
              Put("provider_profiles", 1, (1, 1, "Claude", "claude", 1, None, None, None)),
              Put("provider_args", 1, (1, "-p"))], "Claude"),
        ):
            before = clean + record(ops)
            (store / "log.ktl").write_bytes(before)
            assert target(store, profile, rust=False)[1] != address[1]
            refused(launch_store(store, launch, profile), b"destination changed")
            refused(launch_store(store, launch, "OpenCode"))
            assert image(store) == before and not rows(store, "send_tickets")
        w.call("settle", "recovered", resolve(store, query))
        assert w.bodies() == [prompt("usage"), b""]
    print("OpenCode: stale provider, settings, folders, profile metadata, review and bad packets refused")


with tempfile.TemporaryDirectory(dir=ROOT) as root:
    delivery(Path(root))
    recovery(Path(root))
    stale(Path(root))
