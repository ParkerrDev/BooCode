"""Exercise a database with both sides of the release title upgrade."""
import concurrent.futures
import hashlib
import json
from pathlib import Path
import sqlite3
import sys
import tempfile

from action_learning import Project
from action_naming import brain


def rows(p):
    with sqlite3.connect(p.root/"state/state.db") as db:
        return db.execute("select * from name_formats order by rowid").fetchall()


def upgrade(p, current):
    previous = p.binary
    p.teach("once", p.review("Filename: project map", "project_map.md"))
    p.teach("once", p.review("Filename: new index", "new_index.md"))
    assert p.db("pragma user_version") == 3
    original = rows(p)
    ticket = brain(p, "suggest", "Filename: cold start")["menu"]
    threads = [p.cli("new", "1", "Demo").strip() for _ in range(8)]
    p.binary = current

    def history_for(thread):
        return json.loads(p.cli("brain", "history", thread, "--consent"))

    with concurrent.futures.ThreadPoolExecutor(8) as pool:
        histories = list(pool.map(history_for, threads))
    assert all(h == histories[0] for h in histories)
    assert p.db("pragma user_version") == 4 and rows(p) == original
    assert brain(p, "pick", ticket, 1)["text"] == "cold_start.md"
    p.teach("once", p.review("Release title: IOS-8 add API", "Add API (IOS-8)"))
    p.teach("once", p.review("Write a release title for BK-12 fix dates", "Fix dates (BK-12)"))
    ask = "Write a release title for DEV-1 show CI"
    preview = brain(p, "suggest", ask)
    assert preview["preview"] == "Show CI (DEV-1)"
    upgraded = rows(p)
    assert len(upgraded) == 4 and upgraded[:2] == original

    p.binary = previous
    history = brain(p, "history")["history"]
    assert len(history) == 4
    assert [h["status"] for h in history] == ["retired", "retired", "active", "candidate"]
    assert brain(p, "run", "Filename: after upgrade")["text"] == "after_upgrade.md"
    brain(p, "undo", preview["revision"], fail=True)
    assert p.db("pragma user_version") == 4 and rows(p) == upgraded
    p.binary = current
    assert brain(p, "run", ask)["text"] == preview["preview"]
    assert len((p.root/"calls").read_text().splitlines()) == 4
    return dict(previous=hashlib.sha256(previous.read_bytes()).hexdigest(),
                current=hashlib.sha256(current.read_bytes()).hexdigest(),
                parallel_opens=len(histories), preserved=len(original),
                after_rollback=len(upgraded), restored=preview["preview"])


if __name__ == "__main__":
    old, new = (Path(arg).resolve(strict=True) for arg in sys.argv[1:])
    with tempfile.TemporaryDirectory() as folder:
        print(json.dumps(upgrade(Project(folder, old, old.with_name("pbraincode-engine")), new), indent=2))
