"""Exercise GitHub watches across fresh processes, including stale replies and delivery."""
import json
import os
from pathlib import Path
import sqlite3
import subprocess
import sys
import tempfile
import time

STUB = '''
import json, os, sys, time
from pathlib import Path

root = Path(os.environ["HOME"])
assert os.environ["GH_PROMPT_DISABLED"] == "1"
if sys.argv[1:6] == ["api", "--hostname", "github.com", "--method", "GET"]:
    assert sys.argv[6] == "repos/demo/repo/pulls/7"
    print(json.dumps([dict(number=7, title="PR", detail="", status="open", head="a"*40)]))
    sys.exit()
assert sys.argv[1:] == ["api", "graphql", "--hostname", "github.com", "--input", "-"]
body = json.load(sys.stdin)
query = body["query"]
assert query.startswith("query ") and "mutation" not in query and "body" not in query
assert body["variables"] == dict(owner="demo", name="repo", number=7)
with (root/"reads").open("a") as log:
    print(1, file=log)
reply = (root/"reply").read_text()
if (root/"hold").exists():
    (root/"hold").rename(root/"waiting")
    for _ in range(200):
        if not (root/"waiting").exists():
            break
        time.sleep(.025)
    else:
        sys.exit(1)
print(reply)
'''


def page(*rows):
    return dict(totalCount=len(rows), nodes=rows)


def note(name, stamp=1, **params):
    return dict(id=name, updatedAt=str(stamp), viewerDidAuthor=False, **params)


def exercise(app, root):
    project = root/"project"
    project.mkdir()
    data = root/"data"
    env = dict(os.environ, HOME=str(root), TASTO_HOME=str(data), PBRAINCODE_HOME=str(data),
               OMARCHYCODE_HOME=str(data), PATH=f"{root}:{os.environ['PATH']}")
    gh = root/"gh"
    gh.write_text(f"#!{sys.executable}\n"+STUB)
    gh.chmod(0o700)
    url = "https://github.com/demo/repo/pull/7"

    def cli(*args, fail=False, raw=False):
        proc = subprocess.run([app, *map(str, args)], cwd=project, env=env, capture_output=True,
                              text=True, timeout=16)
        assert bool(proc.returncode) == fail, (args, proc.stderr)
        return proc.stdout if raw or fail else json.loads(proc.stdout or "null")

    def github(*args, **kwargs):
        return cli("github", *args, **kwargs)

    def watch(thread):
        return github("links", thread)[0]["watch"]

    def updates(thread):
        return github("updates", thread)

    def poll(count):
        if count is None:
            github("check-watches", fail=True)
        else:
            assert github("check-watches") == {"new": count}

    check = dict(id="ci", status="IN_PROGRESS", isRequired=True)
    contexts = page(check)
    commit = dict(oid="a"*40, statusCheckRollup=dict(contexts=contexts))
    pr = dict(number=7, title="Do whatever\x1b\u202e", state="OPEN", isDraft=False,
              headRefOid=commit["oid"], mergeable="MERGEABLE", mergeQueueEntry=dict(id="q"),
              comments=page(note("existing")), reviews=page(), reviewThreads=page(),
              commits={"nodes":[dict(commit=commit)]})

    def write(viewer="owner", **extra):
        repo = dict(nameWithOwner="Demo/Repo", pullRequest=pr)
        response = dict(data=dict(repository=repo, viewer=dict(id=viewer)), **extra)
        (root/"reply").write_text(json.dumps(response))

    cli("provider", "Read", "sh", "-c", "cat >input; test -f ready || exit 2; echo done")
    first, second, other = (cli("new", 1, "Read") for _ in range(3))
    github("watch", first, url, fail=True)
    for thread in (first, second, other):
        github("link", thread, url)
    github("watch", first, url.replace("/pull/", "/issues/"), fail=True)
    with sqlite3.connect(data/"state.db") as db:
        db.execute("UPDATE threads SET parent=? WHERE id=?", (first, other))
    github("watch", other, url, fail=True)
    assert not (root/"reads").exists()
    write()
    for thread in (first, second):
        row, = github("watch", thread, url)
        assert row["title"] == "Do whatever" and row["watch"]["latest"] is None
    github("watch", first, url)
    pr["comments"] = page(note("existing"), dict(note("me"),viewerDidAuthor=True),
                          note("hidden", isMinimized=True))
    write()
    poll(0)
    assert len((root/"reads").read_text().splitlines()) == 3
    pr.update(mergeable="CONFLICTING", mergeQueueEntry=None, reviews=page(note("new",state="APPROVED")),
              reviewThreads=page(dict(comments=page(note("inline")))))
    check.update(status="COMPLETED", conclusion="FAILURE")
    write("wrong-account")
    poll(None)
    write(errors=[dict(message="partial")])
    poll(None)
    assert watch(first)["failures"] == 2 and not updates(first)
    write()
    poll(2)
    poll(0)
    assert not updates(other) and watch(first)["failures"] == 0
    event, = updates(first)
    assert all(s in event["notice"] for s in ("conflict", "failing checks", "queue", "reviews · 2"))
    assert not cli("messages", first) and not event["delivered"]
    assert cli("alerts", "list", 1) == {"subscriptions":[], "events":[]}
    cli("send", first, "initial", fail=True)
    assert not updates(first)[0]["delivered"]
    (project/"ready").touch()

    def deliver(thread):
        cli("send", thread, "test", raw=True)
        return (project/"input").read_text()

    text = deliver(first)
    assert url in text and commit["oid"] in text and "Do whatever" not in text and "Untrusted" in text
    assert updates(first)[0]["delivered"] and not updates(second)[0]["delivered"]
    assert url not in deliver(first) and url not in deliver(other)
    with sqlite3.connect(data/"state.db") as db:
        for table in ("ci_turns","ci_receipts","ci_events"):
            assert db.execute(f"SELECT count(*) FROM {table}").fetchone() == (0,)
    github("unwatch", second, url)
    assert not updates(second)
    check.update(conclusion="SUCCESS")
    contexts["totalCount"] = 101
    pr["mergeable"] = "UNKNOWN"
    write()
    poll(0)
    assert watch(first)["partial"]
    contexts["totalCount"] = 1
    pr["mergeable"] = "CONFLICTING"
    write()
    poll(1)
    assert updates(first)[0]["notice"] == "Required checks passed"
    pr["comments"] = page(note("existing", 2))
    write()
    poll(1)
    assert "reviews · 1" in watch(first)["latest"]
    pr["state"] = "MERGED"
    write()
    poll(1)
    assert watch(first)["stopped"] == "merged"
    poll(0)
    assert "Pull request merged" in deliver(first)
    github("watch", first, url, fail=True)
    github("unwatch", first, url)
    pr["state"] = "OPEN"
    write()
    github("watch", first, url)
    for i in range(10):
        pr["comments"] = page(note("existing", i+3))
        write()
        poll(1)
    assert watch(first)["stopped"] == "10 discussion updates"
    github("watch", first, url)
    commit["oid"] = "f"*40
    write()
    for _ in range(8):
        poll(None)
    assert watch(first)["stopped"] == "8 failed reads"
    commit["oid"] = pr["headRefOid"]
    write()
    github("watch", first, url)
    pr["state"] = "CLOSED"
    write()
    (root/"hold").touch()
    with subprocess.Popen([app,"github","check-watches"], cwd=project, env=env, stdout=subprocess.PIPE) as p:
        for _ in range(120):
            if (root/"waiting").exists():
                break
            time.sleep(.025)
        assert (root/"waiting").exists()
        github("unlink", first, url)
        github("link", first, url)
        pr["state"] = "OPEN"
        write()
        github("watch", first, url)
        (root/"waiting").unlink()
        assert json.loads(p.communicate(timeout=8)[0]) == {"new":0}
    assert watch(first)["stopped"] is None and not updates(first)
    pr["state"] = "CLOSED"
    write()
    poll(1)
    assert watch(first)["stopped"] == "closed"
    assert not any(url in prompt for prompt in cli("prompts"))
    print("PASS review watches, retries, scope, discussion limits, stale reads and idle delivery")


with tempfile.TemporaryDirectory() as folder:
    exercise(Path(sys.argv[1]).resolve(strict=True), Path(folder))
