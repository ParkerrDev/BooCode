"""Release one prepared turn through competing OpenAir adapters."""
from concurrent.futures import ThreadPoolExecutor
from contextlib import contextmanager
import json
import os
from pathlib import Path
import select
import subprocess
import sys
import tempfile
import threading
import time


def cli(*args, body="", ok=True):
    call = subprocess.run([app, *args], input=body, text=True, cwd=home, env=env,
                          capture_output=True, timeout=8)
    assert (call.returncode == 0) == ok, call.stderr[:160]
    if not ok:
        assert "ticket" not in call.stdout
        return
    return json.loads(call.stdout)


@contextmanager
def ready(prompt, seconds=10):
    worker = subprocess.Popen([app, "openair-ready", thread, str(seconds)], stdin=subprocess.PIPE,
                              stdout=subprocess.PIPE, stderr=subprocess.PIPE, cwd=home, env=env,
                              text=True)
    try:
        worker.stdin.write(prompt)
        worker.stdin.close()
        worker.stdin = None
        assert select.select([worker.stdout], [], [], 5)[0]
        line = worker.stdout.readline()
        assert line and prompt not in line
        grant = json.loads(line)
        assert grant.pop("seconds") == seconds
        assert set(grant) == {"thread", "ticket"} and grant["thread"] == int(thread)
        yield worker, grant
    finally:
        if worker.poll() is None:
            worker.terminate()
            worker.wait(timeout=5)


def release(grant, name="one", gate=None):
    request = {"schema_version": 1, "id": name, "action": "launch", "params": grant}
    if gate is not None:
        gate.wait(timeout=3)
    result = cli("openair-plugin", body=json.dumps(request))
    assert result["id"] == name and result["schema_version"] == 1
    if result["ok"]:
        assert result["result"] == {"started": True}
    else:
        assert result["error"]["code"] == "rejected"
    assert grant["ticket"] not in json.dumps(result)
    return result["ok"]


def race(index):
    prompt = f"Launch once {index}"
    with ready(prompt) as (owner, grant):
        gate = threading.Barrier(2)
        start = time.perf_counter_ns()
        with ThreadPoolExecutor(max_workers=2) as pool:
            attempts = [pool.submit(release, grant, str(i), gate) for i in range(2)]
            assert sum(call.result(timeout=10) for call in attempts) == 1
        elapsed = round((time.perf_counter_ns() - start) / 1_000_000, 3)
        # Echo repeats the conversation, which can fill a small pipe before exit.
        owner.communicate(timeout=6)
        assert owner.returncode == 0
        assert not release(grant)
        rows = cli("messages", thread)
        assert sum(r["role"] == "user" and r["body"] == prompt for r in rows) == 1
        return elapsed


if __name__ == "__main__":
    if len(sys.argv) != 2 or not __debug__:
        sys.exit("usage: python3 tests/openair_launch.py CLI (assertions required)")
    app = Path(sys.argv[1]).resolve(strict=True)
    with tempfile.TemporaryDirectory(dir="/tmp") as folder:
        home = Path(folder)
        env = dict(os.environ, HOME=folder, TASTO_HOME=folder,
                   OMARCHYCODE_HOME=folder, PBRAINCODE_HOME=folder)
        (home / "providers.json").write_text(json.dumps([
            {"name": "Echo", "command": "cat"}, {"name": "Other", "command": "cat"}]))
        thread = str(cli("new", "1", "Echo"))
        for limit, body in [(0, "bad"), (121, "bad"), (1, " "), (1, "bad\0prompt"),
                            (1, "/github help"), (1, "x" * 131073)]:
            cli("openair-ready", thread, str(limit), body=body, ok=False)
        with ready("wrong provider") as (worker, stale):
            cli("disable", "Echo")
            assert not release(stale)
            assert worker.wait(timeout=5) != 0
            assert not cli("messages", thread)
        cli("enable", "Echo")
        samples = [race(i) for i in range(10)]
        assert not list(home.glob(".oa-*"))
        print(json.dumps({"races_ms": samples, "single_deliveries": len(samples)}))
