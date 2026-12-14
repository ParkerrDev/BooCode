"""Run four Brainshell agents through the installed TUI with real local inference."""
import fcntl
import hashlib
import json
import os
from pathlib import Path
import pty
import runpy
import secrets
import select
import shutil
import sqlite3
import struct
import subprocess
import sys
import termios
import time
import urllib.request

LANES = (1, 2, 3, 4)
HOME = Path.home()/".local/share/omarchycode"
BASE = "http://127.0.0.1:8082/v1"


def isolate():
    if len(sys.argv) != 2 or not __debug__:
        raise SystemExit("Pass the CLI path and enable assertions")
    cli = Path(sys.argv[1]).resolve(strict=True)
    agent = Path(shutil.which("bs") or "bs").resolve(strict=True)
    script = Path(__file__).resolve()
    helper = script.parents[1]/"bin/check-agents"
    os.execvp("bwrap", [
        "bwrap", "--unshare-all", "--share-net", "--die-with-parent",
        "--ro-bind", "/usr", "/usr", "--symlink", "usr/bin", "/bin",
        "--symlink", "usr/lib", "/lib", "--symlink", "usr/lib", "/lib64",
        "--proc", "/proc", "--dev", "/dev", "--tmpfs", "/tmp", "--tmpfs", "/home",
        "--dir", "/home/test", "--dir", "/project", "--chdir", "/project",
        "--clearenv", "--setenv", "HOME", "/home/test", "--setenv", "TERM", "xterm-256color",
        "--setenv", "PATH", "/local:/usr/bin", "--ro-bind", str(cli), "/oc",
        "--ro-bind", str(agent), "/local/bs", "--ro-bind", str(helper), "/check.py",
        "--ro-bind", str(script), "/panes.py", "python3", "-B", "-u", "/panes.py",
    ])


if __file__ != "/panes.py":
    isolate()

harness = runpy.run_path("/check.py")
cli = harness["cli"]


def setup():
    with urllib.request.urlopen(BASE+"/models", timeout=5) as stream:
        model = json.load(stream)["data"][0]["id"]
    config = Path.home()/".config/brainshell"
    config.mkdir(parents=True)
    options = dict(modelID=model, limit=dict(context=131072, output=2048),
                   body=dict(temperature=0.0, reasoning_effort="low"))
    local = dict(settings=dict(baseURL=BASE), models=dict(check=options))
    (config/"brainshell.json").write_text(json.dumps(
        dict(model="local/check", catalog=False, effort="low", providers=dict(local=local))))
    labels = {}
    for n in LANES:
        assert cli("new", "1", "Brainshell") == n
        assert cli("model", str(n), "local/check") == "local/check"
        labels[n] = f"leaf{n}" + secrets.token_hex(3)
        Path(f"note{n}.txt").write_text(labels[n]+"\n")
    harness["seed_history"]()
    return model, labels


def resize(fd, height, width):
    fcntl.ioctl(fd, termios.TIOCSWINSZ, struct.pack("HHHH", height, width, 0, 0))


def snapshot(db):
    return dict(db.execute("select thread,turn from live_turns"))


def work(master, process, labels, db):
    started = time.monotonic()
    seen = {}
    peak = 0
    reads = set()
    previous = {}
    for _ in range(6000):
        if time.monotonic()-started > 110 or process.poll() is not None:
            break
        turns = snapshot(db)
        previous.update(turns)
        peak = max(peak, len(turns))
        if not select.select([master], [], [], .08)[0]:
            continue
        data = os.read(master, 65536)
        if not data:
            break
        reads.update(n for n, in db.execute(
            "select thread from activity where title='read' and status='completed'"))
        for n in turns:
            if labels[n].encode() in data:
                seen.setdefault(n, round(time.monotonic()-started, 3))
        if len(turns) == len(seen) == len(reads) == 4:
            return turns, seen
        if len(previous) == 4 and len(turns) < 4:
            break
    print(dict(peak=peak, reads=list(reads), visible=seen,
               status=[cli("inspect", str(n))["status"] for n in LANES]), file=sys.stderr)
    raise RuntimeError("No overlap of four visible replies")


def exercise(master, process, labels, db):
    def keys(text):
        os.write(master, text.encode())

    def observe(text):
        harness["observe"](master, text.encode())

    observe("Brainshell  /  4")
    for n in LANES:
        prompt = (f"Read note{n}.txt with the read tool. Copy the exact word from it. "
                  "Write 60 lines numbered 01 to 60, each containing its number and that same word. "
                  "No other text. Do not use any other tools.")
        keys(f"\x02{n}{prompt}\r\r")
        observe(f"Brainshell  /  {n}   working")
    turns, seen = work(master, process, labels, db)
    keys("\x021keep\x02\x1b[C")
    observe("Columns 55%")
    keys("\x02\x1b[5~")
    observe("prior-1-3968")
    keys("\x1b[H")
    observe("prior-1-3841")
    resize(master, 20, 78)
    keys("\x1a")
    observe("prior-1-3841")
    resize(master, 40, 132)
    keys("\x1a")
    observe("Brainshell  /  4   working")
    assert snapshot(db) == turns
    keys("\x022\x1a\x03")
    observe("Brainshell  /  2   stopped")
    assert snapshot(db) == {n:t for n, t in turns.items() if n != 2}
    keys("\x1a\x17")
    observe("> keep")
    for _ in range(4000):
        if not snapshot(db):
            break
        if select.select([master], [], [], .1)[0]:
            os.read(master, 65536)
    assert not snapshot(db)
    keys("\x11")
    assert process.wait(timeout=6) == 0
    state = json.loads((HOME/"terminal-1.json").read_text())
    assert state["order"] == [1,3,4] and state["columns"] == 55
    draft = state["drafts"]["1"]
    assert draft["draft"] == "keep" and draft["before"] == 3969 and draft["anchor"] == 0
    assert cli("inspect", "2")["status"] == "stopped"
    counts = {}
    for n in (1,3,4):
        assert cli("inspect", str(n))["status"] == "idle"
        body = db.execute("select body from messages where thread=? order by id desc limit 1", (n,)).fetchone()[0]
        assert labels[n] in body and all(labels[k] not in body for k in LANES if k != n)
        usage = cli("shell-usage", str(n))
        assert usage["output"] > 0
        counts[n] = usage["output"]
    return dict(first_visible_s=seen, stopped=2, completed=counts, columns=55,
                remaining=state["order"], draft_retained=True, before=draft["before"])


def main():
    model, labels = setup()
    master, slave = pty.openpty()
    resize(slave, 40, 132)
    job = subprocess.Popen(["/oc", "tui", "1", "2", "3", "4"], stdin=slave, stdout=slave, stderr=slave)
    os.close(slave)
    try:
        with sqlite3.connect(HOME/"state.db") as db:
            result = exercise(master, job, labels, db)
        result.update(model=model, cli=hashlib.sha256(Path("/oc").read_bytes()).hexdigest(),
                      bs=hashlib.sha256(Path("/local/bs").read_bytes()).hexdigest())
        print(json.dumps(result, indent=2))
    finally:
        if job.poll() is None:
            job.terminate()
            job.wait(timeout=8)
        os.close(master)


main()
