"""Turns go both ways between BooCode and a real, throwaway T3 Code.

    T3_APP=/path/of/unpacked/T3 python3 -B remote/tests/t3/both_ways.py

T3 Code runs in an empty home inside a namespace without network, so nothing
of the person's is read or reached. BooCode's side is `t3_code.rs`, the code
the app runs. No agent runs in T3 Code: a turn made there is written into the
throwaway database, as a finished run with two messages.
"""
import datetime
import json
import os
import pathlib
import signal
import sqlite3
import subprocess
import sys
import tempfile
import time
import urllib.request

HERE = pathlib.Path(__file__).resolve().parent
DATA = ".t3/userdata"


def build():
    out = subprocess.run(
        ["cargo", *os.environ.get("CARGO_TOOLCHAIN", "").split(), "test", "-p", "omarchycode-remote",
         "--test", "t3_code", "--no-run", "--message-format=json"],
        cwd=HERE.parents[2], stdout=subprocess.PIPE, check=True, text=True)
    made = [json.loads(line) for line in out.stdout.splitlines() if line.startswith("{")]
    return next(m["executable"] for m in made if m.get("executable") and m["target"]["name"] == "t3_code")


class Box:
    def __init__(self, home, driver):
        self.home, self.driver, self.port, self.turns = pathlib.Path(home), driver, 4100, 0
        self.server = None

    def start(self):
        log = open(self.home / "server.log", "a")
        self.server = subprocess.Popen(
            ["bash", "-c", f"t3 serve --port {self.port} --host 127.0.0.1"],
            stdout=log, stderr=log, start_new_session=True)
        for _ in range(150):
            try:
                urllib.request.urlopen(f"http://127.0.0.1:{self.port}/.well-known/t3/environment", timeout=2)
                return
            except OSError:
                time.sleep(0.2)
        sys.exit((self.home / "server.log").read_text()[-3000:])

    def stop(self):
        os.killpg(self.server.pid, signal.SIGTERM)
        self.server.wait(20)
        # The shell goes first. T3 Code still puts its house in order.
        for _ in range(100):
            try:
                os.killpg(self.server.pid, 0)
            except ProcessLookupError:
                return
            time.sleep(0.2)
        sys.exit("T3 Code did not stop")

    def begin(self, *step):
        env = {**os.environ, "T3_BOX": str(self.home), "T3_STEP": json.dumps(step), "HOME": str(self.home)}
        return subprocess.Popen([self.driver, "--ignored", "--exact", "step"], env=env,
                                stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True)

    def do(self, *step):
        run = self.begin(*step)
        said = run.communicate(timeout=120)[0]
        assert run.returncode == 0, said
        told = json.loads((self.home / "told.json").read_text())
        shown = [step[0], "(code)"] if step[0] == "link" else step
        print("  boocode", *shown, "->", json.dumps(told)[:300])
        return told

    def code(self):
        """A plain code, as T3 Code's own page makes it."""
        out = subprocess.run(["bash", "-c", "t3 auth pairing create --json"], capture_output=True, text=True)
        assert out.returncode == 0, out.stderr
        return json.loads(out.stdout)

    def db(self, write=False):
        mode = "rw" if write else "ro"
        return sqlite3.connect(f"file:{self.home / DATA / 'statev2.sqlite'}?mode={mode}", uri=True, timeout=20)

    def shown(self):
        """The conversations T3 Code shows: those that are not archived."""
        db = self.db()
        keys = [k for k, in db.execute("SELECT thread_id FROM orchestration_v2_projection_threads"
                                       " WHERE archived_at IS NULL AND deleted_at IS NULL")]
        return {k: [json.loads(p)["text"] for p, in db.execute(
            "SELECT payload_json FROM orchestration_v2_projection_messages WHERE thread_id=?"
            " ORDER BY created_at,message_id", [k])] for k in keys}

    def count(self):
        return self.db().execute("SELECT count(*),count(archived_at) FROM orchestration_v2_projection_threads").fetchone()

    def earlier(self, seconds):
        """As if everything was said that much earlier, in this throwaway BooCode."""
        with sqlite3.connect(self.home / "boocode/state.db", timeout=20) as db:
            db.execute("UPDATE message_times SET at=at-?", [seconds])

    def tools(self):
        """What T3 Code offers to a linked environment."""
        link = json.loads((self.home / "boocode/devices/t3-code.json").read_text())
        head = {"authorization": "Bearer " + link["token"], "content-type": "application/json",
                "accept": "application/json, text/event-stream", "mcp-protocol-version": "2025-06-18"}

        def ask(method, params):
            body = json.dumps({"jsonrpc": "2.0", "id": 1, "method": method, "params": params}).encode()
            url = f"http://127.0.0.1:{self.port}/mcp"
            with urllib.request.urlopen(urllib.request.Request(url, body, head), timeout=20) as said:
                head.update({"mcp-session-id": said.headers["mcp-session-id"]} if said.headers["mcp-session-id"] else {})
                text = said.read().decode()
            last = [line[5:] for line in text.splitlines() if line.startswith("data:")] or [text]
            return json.loads(last[-1])["result"]

        ask("initialize", {"protocolVersion": "2025-06-18", "capabilities": {},
                           "clientInfo": {"name": "BooCode", "version": "0"}})
        return [tool["name"] for tool in ask("tools/list", {})["tools"]]

    def there(self, thread, prompt):
        """A finished turn in T3 Code."""
        self.turns += 1
        db = self.db(True)
        now = datetime.datetime.now(datetime.timezone.utc)
        at = lambda ms: (now + datetime.timedelta(milliseconds=ms)).isoformat(timespec="milliseconds")[:-6] + "Z"
        made = {"createdBy": "user", "creationSource": "web"}
        run = f"run:test:{self.turns}"
        with db:
            db.execute("INSERT INTO orchestration_v2_projection_runs(run_id,thread_id,ordinal,provider,status,"
                       "requested_at,completed_at,payload_json,provider_instance_id)"
                       " VALUES(?,?,?,'claudeAgent','completed',?,?,?,'claudeAgent')",
                       [run, thread, self.turns, at(1), at(3), json.dumps({
                           **made, "id": run, "threadId": thread, "ordinal": self.turns,
                           "providerInstanceId": "claudeAgent",
                           "modelSelection": {"instanceId": "claudeAgent", "model": "claude-opus-5-6"},
                           "providerThreadId": None, "userMessageId": f"message:test:{self.turns}:0",
                           "rootNodeId": None, "activeAttemptId": None, "status": "completed",
                           "requestedAt": at(1), "startedAt": at(1), "completedAt": at(3),
                           "checkpointId": None, "contextHandoffId": None})])
            for n, (role, text) in enumerate([("user", prompt), ("assistant", prompt + " (T3)")]):
                name = f"message:test:{self.turns}:{n}"
                body = json.dumps({**made, "id": name, "threadId": thread, "runId": run, "nodeId": None,
                                   "role": role, "text": text, "attachments": [], "streaming": False,
                                   "createdAt": at(n + 1), "updatedAt": at(n + 1)})
                db.execute("INSERT INTO orchestration_v2_projection_messages(message_id,thread_id,run_id,role,"
                           "streaming,created_at,updated_at,payload_json) VALUES(?,?,?,?,0,?,?,?)",
                           [name, thread, run, role, at(n + 1), at(n + 1), body])
            db.execute("UPDATE orchestration_v2_projection_threads SET updated_at=? WHERE thread_id=?", [at(3), thread])
        db.close()
        print("  t3 code", thread[-8:], "says", prompt)


def echoed(*prompts):
    return [line for prompt in prompts for line in (prompt, prompt)]


def same(seen, wanted, what):
    assert seen == wanted, f"{what}\n  seen   {seen}\n  wanted {wanted}"
    print("ok:", what)


def only(box):
    shown = box.shown()
    assert len(shown) == 1, shown
    return next(iter(shown.items()))


def main(box):
    box.start()
    box.do("follow")
    assert box.do("link", "wrong-code"), "a wrong code is refused"
    code = box.code()
    assert box.do("link", code["credential"]) is None
    kept = box.home / "boocode/devices/t3-code.json"
    same(oct(kept.stat().st_mode & 0o777), "0o600", "the link is the owner's alone")
    assert box.do("link", code["credential"]), "a code works once"

    thread = str(box.do("say", "new", "one"))
    same(box.do("now")["sent"], 1, "a new thread goes there")
    first, bodies = only(box)
    same(bodies, echoed("one"), "it arrived whole")
    again = box.do("now")
    same((again["sent"], again["brought"], again["more"]), (0, 0, False), "nothing goes twice")

    box.there(first, "two")
    same(box.do("now")["brought"], 2, "a turn made there comes back")
    here = echoed("one") + ["two", "two (T3)"]
    same(box.do("show")["threads"][thread], here, "into the same thread")
    same(box.do("now")["sent"], 0, "and does not go back")

    box.there(first, "three")
    box.do("say", thread, "four")
    same(box.do("now")["sent"], 1, "both changed: one fuller copy goes")
    second, bodies = only(box)
    assert second != first
    mine = box.do("show")["threads"][thread]
    same(sorted(bodies), sorted(mine), "both sides hold the same")
    same(sorted(mine), sorted(here + ["three", "three (T3)", "four", "four"]), "nothing lost, nothing twice")
    same(box.count(), (2, 1), "the older copy is archived, not deleted")

    print("restart, at another address")
    box.stop()
    box.do("say", thread, "five")
    closed = box.do("now")
    assert closed["problem"] and closed["more"] and closed["sent"] == 0, closed
    box.port = 4101
    box.start()
    same(box.do("now")["sent"], 1, "the same link works after a restart")
    third, bodies = only(box)
    same(bodies[-2:], echoed("five"), "what waited arrived")
    same(box.do("now")["sent"], 0, "and once")

    print("a thread T3 Code made, continued here")
    foreign(box, third)
    lively(box, thread)
    kills(box, thread)
    end(box, thread)


def foreign(box, model):
    """An original of T3 Code: the row of a thread, without BooCode's mark."""
    db = box.db(True)
    names = [r[1] for r in db.execute("PRAGMA table_info(orchestration_v2_projection_threads)")]
    row = dict(zip(names, db.execute("SELECT * FROM orchestration_v2_projection_threads WHERE thread_id=?", [model]).fetchone()))
    payload = json.loads(row["payload_json"])
    payload.update(id="thread:made-there", title="Made there")
    row.update(thread_id="thread:made-there", title="Made there", payload_json=json.dumps(payload))
    with db:
        db.execute(f"INSERT INTO orchestration_v2_projection_threads({','.join(names)})"
                   f" VALUES({','.join('?' * len(names))})", [row[n] for n in names])
    db.close()
    box.there("thread:made-there", "origin")
    before = set(box.do("show")["threads"])
    same(box.do("now")["brought"], 2, "it comes here")
    new, = set(box.do("show")["threads"]) - before
    same(box.do("now")["sent"], 0, "untouched, it does not go back")
    box.do("say", new, "onward")
    box.do("now")
    shown = box.shown()
    assert "thread:made-there" not in shown, "the original is archived once the fuller copy is there"
    wanted = ["origin", "origin (T3)", *echoed("onward")]
    same([b for b in shown.values() if "origin" in b], [wanted], "one fuller copy is shown")
    box.do("now")
    same(box.do("show")["threads"][new], wanted, "and it is still one thread here")


def lively(box, thread):
    print("a lively thread waits until it is quiet")
    mine = lambda: next((k, b) for k, b in box.shown().items() if "one" in b)
    before, _ = mine()
    made = box.count()[0]
    for n in range(4):
        box.do("say", thread, f"lively {n}")
        told = box.do("round")
        assert told["sent"] == 0 and 170 <= told["later"] <= 180 and not told["problem"], told
    same(box.count()[0], made, "four turns in a row send nothing")
    # T3 Code's agent goes on with the older copy meanwhile.
    box.there(before, "meanwhile")
    told = box.do("round")
    same((told["brought"], told["sent"]), (2, 0), "a turn made there meanwhile comes here at once")
    box.earlier(200)
    told = box.do("round")
    same((told["sent"], told["later"]), (1, None), "quiet, it goes")
    after, bodies = mine()
    same(bodies, box.do("show")["threads"][thread], "whole, with the turn made there")
    same((box.count()[0], bodies.count("meanwhile")), (made + 1, 1), "five turns left one older copy")
    # And one on the copy that was just put away.
    box.there(before, "straggler")
    same(box.do("round")["brought"], 2, "a turn on the older copy comes here too")
    box.earlier(200)
    same(box.do("round")["sent"], 1, "and goes with the next")
    last, bodies = mine()
    assert last not in (before, after)
    same(bodies, box.do("show")["threads"][thread], "both sides hold the same")

    print("BooCode closes")
    box.do("say", thread, "goodbye")
    told = box.do("close")
    assert told["took"] < 1200, told
    same(told["round"]["sent"], 1, "what waited went")
    same(mine()[1][-2:], echoed("goodbye"), "it is there")
    told = box.do("close")
    assert told["round"] is None and told["took"] < 300, told
    names = box.tools()
    print("  tools for threads:", *sorted(n for n in names if "thread" in n or "delete" in n))


def kills(box, thread):
    print("killed at any moment")
    killed = 0
    for n in range(24):
        box.do("say", thread, f"kill {n}")
        run = box.begin("now")
        time.sleep(0.01 + n * 0.012)
        killed += run.poll() is None
        run.kill()
        run.communicate()
    assert killed > 4, killed
    box.do("now")
    mine = box.do("show")["threads"][thread]
    same(len(mine), len({m for m in mine if m.startswith("kill")}) * 2 + 24, f"killed {killed} times, nothing twice here")
    with_kills = [b for b in box.shown().values() if "kill 0" in b]
    same(with_kills, [mine], "one copy there, with every turn")


def end(box, thread):
    print("the link ends")
    token = json.loads((box.home / "boocode/devices/t3-code.json").read_text())["token"]
    kept = (box.home / "boocode/devices/t3-code.json").read_bytes()
    for file in (box.home / "boocode").glob("state.db*"):
        assert token.encode() not in file.read_bytes(), file
    assert box.do("unlink") is None
    same(box.do("show")["link"], "None", "unlinked")
    box.do("say", thread, "later")
    same(box.do("now")["sent"], 0, "nothing goes without a link")
    # The file as it was: T3 Code must have forgotten it.
    path = box.home / "boocode/devices/t3-code.json"
    path.write_bytes(kept)
    path.chmod(0o600)
    ended = box.do("now")
    same((ended["link"], ended["sent"]), ("Ended", 0), "T3 Code took the link back")
    code = box.code()
    whole = f"http://phone.example:9/pair#token={code['credential']}"
    assert box.do("link", whole) is None
    same(box.do("now")["sent"], 1, "linked again with a whole link, what waited goes")
    mine = box.do("show")["threads"][thread]
    same([b for b in box.shown().values() if "later" in b], [mine], "all of it is there")


if __name__ == "__main__":
    if os.environ.get("T3_BOX_HOME"):
        box = Box(os.environ["T3_BOX_HOME"], os.environ["T3_DRIVER"])
        try:
            main(box)
        finally:
            if box.server and box.server.poll() is None:
                box.stop()
        print("all good")
    else:
        with tempfile.TemporaryDirectory(prefix="t3-both-ways-") as home:
            root = pathlib.Path(home)
            (root / "proj").mkdir()
            subprocess.run(["git", "-C", root / "proj", "init", "-q"], check=True)
            (root / "boocode").mkdir(mode=0o700)
            (root / "boocode/providers.json").write_text('[{"name":"Claude","command":"tail","args":["-n","1"]}]')
            env = {**os.environ, "T3_BOX_HOME": home, "T3_DRIVER": build()}
            sys.exit(subprocess.run([HERE / "box.sh", home, sys.executable, "-B", __file__], env=env).returncode)
