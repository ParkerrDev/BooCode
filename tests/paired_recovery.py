#!/usr/bin/env python3
"""Exercise the installed Linux and Mac clients with interrupted and overlapping writes."""
from contextlib import closing, contextmanager
import hashlib
import json
import os
from pathlib import Path
import secrets
import select
import shlex
import sqlite3
import statistics
import subprocess
import sys
import tempfile
import time


APP = Path.home() / ".local/bin/p3code"
RUNS = 10


def versions():
    folder = APP.resolve(strict=True).parent
    return {name: hashlib.sha256((folder / name).read_bytes()).hexdigest()
            for name in ("omarchycode", "omarchycode-remote")}


def favorites(*names):
    return [["Echo", name] for name in sorted(names)]


class Workspace:
    def __init__(self, root, side):
        self.root = root
        self.side = side
        self.db = root / "state.db"
        self.profile = root / "paired"
        self.env = dict(os.environ, HOME=str(root), TASTO_HOME=str(root),
                        PBRAINCODE_HOME=str(root), OMARCHYCODE_HOME=str(root))
        self.providers = json.dumps([{"name": n, "command": "cat"} for n in ("Echo", side)])
        (root / "providers.json").write_text(self.providers)
        assert int(self.cli("new", "1", "Echo")) == 1
        assert int(self.cli("project", "Pair settings", root)) == 2
        with closing(sqlite3.connect(self.db)) as db:
            assert db.execute("SELECT count(*) FROM preference_receipts").fetchone() == (0,)

    def cli(self, *args, body="", failure=None):
        result = subprocess.run([APP, *args], cwd=self.root, env=self.env, input=body,
                                text=True, capture_output=True, timeout=20)
        if failure is None:
            if result.returncode:
                raise RuntimeError(f"{args[0]} failed: {result.stderr[:240]}")
        else:
            assert result.returncode and failure in result.stderr, result.stderr[:240]
        return result.stdout

    def edit(self, change):
        snap = json.loads(self.cli("preferences"))
        change(snap["value"])
        saved = json.loads(self.cli("preferences", "apply", body=json.dumps(snap)))
        assert saved["value"] == snap["value"]

    def sync(self, *flags, **options):
        start = time.perf_counter_ns()
        self.cli("remote", "sync", self.profile, *flags, **options)
        return round((time.perf_counter_ns() - start) / 1_000_000, 3)

    def break_commit(self):
        with closing(sqlite3.connect(self.db, isolation_level=None)) as db:
            db.execute("""CREATE TRIGGER stop_commit BEFORE INSERT ON preference_receipts
                       WHEN NEW.sender=1 BEGIN SELECT RAISE(ABORT,'fixture interruption'); END""")
            self.sync(failure="fixture interruption")
            db.execute("DROP TRIGGER stop_commit")
        pending, = self.root.glob("sync-*.pending")
        assert pending.stat().st_mode & 0o777 == 0o600

    @contextmanager
    def writing(self):
        # Keep real SQLite write locks on both machines throughout the route change.
        with closing(sqlite3.connect(self.db, isolation_level=None)) as db:
            db.execute("BEGIN IMMEDIATE")
            ui = json.loads(db.execute("SELECT body FROM interface").fetchone()[0])
            assert ui["models"]["favorites"] == favorites("base", "temporary")
            if self.side == "Linux":
                settings = json.loads(db.execute("SELECT body FROM settings").fetchone()[0])
                assert settings["theme"] == "dark" and ui["compact"]
                settings["theme"] = "black"
                db.execute("UPDATE settings SET body=?", (json.dumps(settings),))
                ui["models"]["favorites"] = favorites("linux")
            else:
                ui["chat"]["plain"] = True
                ui["models"]["favorites"] = favorites("base", "temporary", "mac")
            db.execute("UPDATE interface SET body=?, revision=revision+1", (json.dumps(ui),))
            db.execute("INSERT INTO project_drafts(project,body) VALUES(2,?)", (self.side + " draft",))
            for label in ("Shared", self.side):
                db.execute("INSERT INTO prompts(body) VALUES(?)", (label + " prompt",))
            yield
            db.commit()

    def verify(self, theme="black"):
        assert (self.root / "providers.json").read_text() == self.providers
        assert json.loads(self.cli("settings"))["theme"] == theme
        snap = json.loads(self.cli("preferences"))
        ui = snap["value"]
        assert ui["chat"]["plain"] and ui["compact"]
        assert ui["models"]["favorites"] == favorites("linux", "mac")
        assert not list(self.root.glob("sync-*.pending"))
        with closing(sqlite3.connect(self.db)) as db:
            assert db.execute("SELECT body FROM prompts ORDER BY body").fetchall() == [
                ("Linux prompt",), ("Mac prompt",), ("Shared prompt",)]
            assert db.execute("SELECT body FROM project_drafts WHERE project=2 ORDER BY body").fetchall() == [
                ("Linux draft",), ("Mac draft",)]
            assert db.execute("PRAGMA quick_check").fetchall() == [("ok",)]
            assert not db.execute("PRAGMA foreign_key_check").fetchall()
            assert db.execute("SELECT count(*) FROM preference_receipts").fetchone() == (1,)
        return snap["revision"], hashlib.sha256(json.dumps(ui, sort_keys=True).encode()).hexdigest()


def measure(client):
    samples = [client.sync() for _ in range(RUNS)]
    return {"samples_ms": samples, "median_ms": round(statistics.median(samples), 3)}


def on_mac(client):
    build = versions()
    client.cli("remote", "pair", client.profile, body=input())
    assert client.profile.stat().st_mode & 0o777 == 0o600
    client.sync()
    results = {"mac": build, "primary": measure(client)}
    print("ready", flush=True)
    assert input() == "interrupt"
    client.cli("settings", "dark")
    client.edit(lambda ui: ui["models"].update(favorites=favorites("base", "temporary")))
    client.break_commit()
    assert not json.loads(client.cli("preferences"))["value"]["compact"]
    print("interrupted", flush=True)
    assert input() == "begin"
    with client.writing():
        print("writing", flush=True)
        assert input() == "commit"
    print("saved", flush=True)
    assert input() == "recover"
    results["recovery_ms"] = client.sync()
    original = client.verify()
    results["fallback"] = measure(client)
    assert client.verify() == original
    print(original[1], flush=True)
    assert input() == "compete"
    client.cli("settings", "light")
    client.sync(failure="Both devices changed theme")
    client.verify("light")
    print("conflict", flush=True)
    assert input() == "resolve"
    client.sync("--prefer-remote")
    assert client.verify("system") == original
    print("resolved", flush=True)
    assert input() == "restore"
    results["return_ms"] = client.sync()
    assert client.verify("system") == original
    print("restored", flush=True)
    assert input() == "disable"
    client.break_commit()
    client.cli("disable", "Echo")
    client.sync()
    assert client.verify("dark") == original
    assert json.loads(client.cli("settings")).get("provider") is None
    with closing(sqlite3.connect(client.db)) as db:
        assert db.execute("SELECT name FROM disabled").fetchall() == [("Echo",)]
    print("disabled", flush=True)
    assert input() == "enable"
    client.cli("enable", "Echo")
    client.sync()
    assert json.loads(client.cli("settings"))["provider"] == "Echo"
    print("enabled", flush=True)
    assert input() == "revoked"
    client.sync(failure="rejected this key")
    assert client.verify("dark") == original
    assert versions() == build
    print(json.dumps(results), flush=True)


def invitation(server, key, ports):
    qr = server.root / "pair.svg"
    first, second = [f"http://127.0.0.1:{p}" for p in ports]
    server.cli("remote", "invite", key, "sync", first, qr, second)
    png = subprocess.check_output(["magick", qr, "png:-"], timeout=10)
    return subprocess.check_output(["zbarimg", "--quiet", "--raw", "-"], input=png,
                                   stderr=subprocess.PIPE, timeout=10).decode().strip()


def stop(job):
    if job.poll() is None:
        job.terminate()
        try:
            job.wait(timeout=8)
        except subprocess.TimeoutExpired:
            job.kill()
            job.wait(timeout=5)


def gateway(server, key, port):
    job = subprocess.Popen([APP, "remote", key, "--sync", "--port", str(port)],
                           cwd=server.root, env=server.env, stderr=subprocess.PIPE, text=True)
    try:
        assert select.select([job.stderr], [], [], 10)[0]
        line = job.stderr.readline().strip()
        assert line.startswith("Listening on 127.0.0.1:"), line
        return job, int(line.rsplit(":", 1)[1])
    except BaseException:
        stop(job)
        raise


@contextmanager
def tunnel(root, host, port, ports, peer_mode="--peer"):
    options = ["BatchMode=yes", "StrictHostKeyChecking=yes", "ExitOnForwardFailure=yes",
               "ConnectTimeout=6", "ControlPersist=no"]
    ssh = ["ssh", "-T", "-S", str(root / "transport")]
    for option in options:
        ssh.extend(["-o", option])
    routes = [f"127.0.0.1:{p}:127.0.0.1:{port}" for p in ports]
    script = "python3 -c " + shlex.quote(Path(__file__).read_text()) + " " + shlex.quote(peer_mode)
    peer = subprocess.Popen([*ssh, "-M", "-R", routes[0], "--", host, script],
                            stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True)

    def exchange(request, expected=None):
        print(request, file=peer.stdin, flush=True)
        if not select.select([peer.stdout], [], [], 50)[0]:
            raise RuntimeError(f"Timeout waiting for {expected}")
        response = peer.stdout.readline().strip()
        if expected is not None and response != expected:
            raise RuntimeError(f"Missing confirmation of {expected}")
        return response

    def switch(to):
        for operation, route in (("forward", routes[to]), ("cancel", routes[1 - to])):
            subprocess.run([*ssh, "-O", operation, "-R", route, "--", host],
                           check=True, timeout=10)

    try:
        yield exchange, switch
        assert peer.wait(timeout=10) == 0
    finally:
        peer.stdin.close()
        try:
            peer.wait(timeout=8)
        except subprocess.TimeoutExpired:
            stop(peer)


def on_linux(server, host):
    build = versions()
    key = server.root / "key"
    key.write_text(secrets.token_hex(32))
    server.edit(lambda ui: ui["models"].update(favorites=favorites("base")))
    ports = (35000 + secrets.randbelow(15000), 50000 + secrets.randbelow(10000))
    job, port = gateway(server, key, 0)
    try:
        with tunnel(server.root, host, port, ports) as (exchange, switch):
            exchange(invitation(server, key, ports), "ready")
            device, scope, _ = server.cli("remote", "devices").strip().split("\t")
            assert scope == "sync"
            server.edit(lambda ui: ui.update(compact=True))
            exchange("interrupt", "interrupted")
            stop(job)
            with server.writing():
                exchange("begin", "writing")
                switch(1)
            exchange("commit", "saved")
            job, _ = gateway(server, key, port)
            digest = exchange("recover")
            original = server.verify()
            assert digest == original[1]
            server.cli("settings", "system")
            exchange("compete", "conflict")
            assert server.verify("system") == original
            exchange("resolve", "resolved")
            switch(0)
            exchange("restore", "restored")
            server.cli("settings", "dark", "Echo")
            exchange("disable", "disabled")
            assert json.loads(server.cli("settings"))["provider"] == "Echo"
            exchange("enable", "enabled")
            server.cli("remote", "revoke", device)
            result = json.loads(exchange("revoked"))
            assert server.verify("dark") == original
            assert not server.cli("remote", "devices").strip()
            assert versions() == build
            result["linux"] = build
            print(json.dumps(result, indent=2))
    finally:
        stop(job)


def drafts(ws, *args, **kwargs):
    return json.loads(ws.cli("drafts", "2", *args, **kwargs))


def draft_set(ws, *expect):
    page = drafts(ws)
    rows = page["rows"]
    assert sorted(row["body"] for row in rows) == sorted(expect), rows
    assert all(row.get("parallel", False) == (len(expect) > 1) for row in rows)
    assert not json.loads(ws.cli("drafts", "1"))["rows"]
    with closing(sqlite3.connect(ws.db)) as db:
        assert db.execute("SELECT count(*) FROM prompts").fetchone() == (0,)
    return {row["body"]: row["id"] for row in rows}


def draft_peer(client):
    build = versions()
    client.cli("remote", "pair", client.profile, body=input())
    result = {"mac": build, "initial_ms": client.sync()}
    original = draft_set(client, "first")["first"]
    print("ready", flush=True)
    assert input() == "edit"
    drafts(client, "edit", original, body="Mac offline")
    print("edited", flush=True)
    assert input() == "interrupt"
    with closing(sqlite3.connect(client.db, isolation_level=None)) as db:
        db.execute("""CREATE TRIGGER stop_draft BEFORE INSERT ON project_drafts
                   WHEN NEW.body='Linux offline' BEGIN SELECT RAISE(ABORT,'draft interruption'); END""")
        client.sync(failure="draft interruption")
        db.execute("DROP TRIGGER stop_draft")
    draft_set(client, "Mac offline")
    print("interrupted", flush=True)
    assert input() == "resume"
    result["reconnect_ms"] = client.sync()
    both = draft_set(client, "Linux offline", "Mac offline")
    client.cli("drafts", "2", "edit", original, body="stale", failure="changed elsewhere")
    assert drafts(client)["undo"]["id"] == original
    result["replay"] = measure(client)
    assert draft_set(client, *both) == both
    print(json.dumps(both), flush=True)
    assert input() == "remove"
    drafts(client, "remove", both["Linux offline"])
    result["remove_ms"] = client.sync()
    draft_set(client, "Mac offline")
    print("removed", flush=True)
    assert input() == "undo"
    drafts(client, "undo", both["Linux offline"])
    result["undo_ms"] = client.sync()
    restored = draft_set(client, *both)
    assert restored["Linux offline"] != both["Linux offline"]
    print(json.dumps(restored), flush=True)
    assert input() == "race"
    drafts(client, "remove", restored["Mac offline"])
    result["race_ms"] = client.sync()
    end = draft_set(client, "Linux offline", "newer")
    assert drafts(client)["undo"]["id"] == restored["Mac offline"]
    drafts(client, "forget", restored["Mac offline"])
    assert drafts(client)["undo"] is None
    assert versions() == build
    print(json.dumps(dict(result, final=end)), flush=True)


def draft_host(server, host):
    build = versions()
    key = server.root / "key"
    key.write_text(secrets.token_hex(32))
    ports = (35000 + secrets.randbelow(15000), 50000 + secrets.randbelow(10000))
    drafts(server, "save", body="first")
    original = draft_set(server, "first")["first"]
    job, port = gateway(server, key, 0)
    try:
        with tunnel(server.root, host, port, ports, "--draft-peer") as (exchange, switch):
            exchange(invitation(server, key, ports), "ready")
            stop(job)
            drafts(server, "edit", original, body="Linux offline")
            exchange("edit", "edited")
            job, _ = gateway(server, key, port)
            exchange("interrupt", "interrupted")
            both = draft_set(server, "Linux offline", "Mac offline")
            stop(job)
            switch(1)
            job, _ = gateway(server, key, port)
            assert json.loads(exchange("resume")) == both
            exchange("remove", "removed")
            draft_set(server, "Mac offline")
            assert drafts(server)["undo"] is None
            restored = json.loads(exchange("undo"))
            assert draft_set(server, *both) == restored
            drafts(server, "edit", restored["Mac offline"], body="newer")
            result = json.loads(exchange("race"))
            assert draft_set(server, "Linux offline", "newer") == result.pop("final")
            assert versions() == build
            print(json.dumps(dict(result, linux=build), indent=2))
    finally:
        stop(job)


if __name__ == "__main__":
    if len(sys.argv) == 3 and sys.argv[1] == "--drafts" and __debug__:
        os.umask(0o077)
        with tempfile.TemporaryDirectory() as folder:
            draft_host(Workspace(Path(folder), "Linux"), sys.argv[2])
        sys.exit(0)
    if len(sys.argv) != 2 or not __debug__:
        sys.exit("usage: python3 tests/paired_recovery.py [--drafts] SSH_HOST (assertions required)")
    os.umask(0o077)
    with tempfile.TemporaryDirectory() as folder:
        if sys.argv[1] == "--draft-peer":
            draft_peer(Workspace(Path(folder), "Mac"))
        elif sys.argv[1] == "--peer":
            on_mac(Workspace(Path(folder), "Mac"))
        else:
            on_linux(Workspace(Path(folder), "Linux"), sys.argv[1])
