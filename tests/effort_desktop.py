"""Exercise saved stops in a private Omarchy desk with no provider credentials."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import sqlite3
import tempfile
import time

from PIL import Image

from countdown_desktop import Project, start, wait_for, workspace

DRAFT = "Keep this private draft"
STOPS = [
    ("Codex", "gpt-6.3-astra", "low"),
    ("Codex", "gpt-6.3-astra", "medium"),
    ("Codex", "gpt-6.3-astra", "high"),
    ("Antigravity", "gemini-4-neon", "high"),
    ("Claude", "claude-fable-5-2", "high"),
    ("Codex", "gpt-6.3-astra", "ultra"),
]
KEYS = [("Down", 3), ("Right", 4), ("Down", 5), ("Down", 5),
        ("Up", 4), ("Left", 3), ("Up", 2), ("Up", 1), ("Left", 0), ("Up", 0)]


def prepare(home, cli):
    project = Project(home, cli)
    project.env["PATH"] = os.pathsep.join([str(home), "/usr/bin", "/bin"])
    for name in ("codex", "claude", "opencode", "agy"):
        (home / name).symlink_to(home / "counter")
    project.cli("provider", "Antigravity", "agy")
    project.cli("settings", "black")
    stops = [dict(provider=p, model=m, effort=e) for p, m, e in STOPS]
    provider, model, effort = STOPS[2]
    with sqlite3.connect(home / "state/state.db") as db:
        db.execute("UPDATE threads SET provider=? WHERE id=?", [provider, project.tid])
        db.execute("INSERT INTO panes(position,thread) VALUES(0,?)", [project.tid])
        db.execute("INSERT INTO thread_models(thread,model) VALUES(?,?)", [project.tid, model])
        db.execute("INSERT INTO thread_effort(thread,level) VALUES(?,?)", [project.tid, effort])
        db.execute("INSERT OR REPLACE INTO interface(id,revision,body) VALUES(1,1,?)",
                   [json.dumps(dict(models=dict(presets=stops), chat={}, wide="Reading",
                                    compact=False, recent=False))])
    db.close()
    return project


def selected(db, tid):
    return db.execute("""SELECT t.provider,m.model,e.level FROM threads t
                      JOIN thread_models m ON t.id=m.thread
                      JOIN thread_effort e ON t.id=e.thread WHERE t.id=?""", [tid]).fetchone()


def open_picker(desk, dest):
    workspace("mouse", desk, "click", "left", 680, 538)
    workspace("type", desk, DRAFT)
    time.sleep(.7)
    workspace("shot", desk, dest/"composer.png")
    # The enabled Send button anchors the adjacent picker even if a suggestion appears.
    with Image.open(dest/"composer.png") as img:
        rgb = img.convert("RGB")
        rows = [y for y in range(495, 967) if rgb.getpixel((1299, y))[0] > 200
                and rgb.getpixel((1299, y))[1] < 100 and rgb.getpixel((1299, y))[2] > 75]
    assert 15 <= len(rows) <= 34, rows
    workspace("mouse", desk, "click", "left", 1230, rows[len(rows)//2])
    time.sleep(.6)
    workspace("shot", desk, dest/"opened.png")


def check(desk, home, cli, app, dest):
    project = prepare(home, cli)
    start(desk, project, app)
    open_picker(desk, dest)
    results = []
    with sqlite3.connect(home/"state/state.db") as db:
        assert selected(db, project.tid) == STOPS[2]
        for i, (key, index) in enumerate(KEYS):
            workspace("key", desk, key)
            time.sleep(.45)
            actual = selected(db, project.tid)
            workspace("shot", desk, dest/f"{i:02}-{key}.png")
            assert actual in STOPS, (i, key, actual)
            results.append(dict(key=key, expected=index, actual=STOPS.index(actual)))
    db.close()
    workspace("key", desk, "Escape")
    time.sleep(.4)
    workspace("key", desk, "ctrl+q")
    wait_for(lambda: "size 1580x980" not in workspace("windows", desk))
    session = json.loads((home/"state/desktop-1.json").read_bytes())
    pane = session["open"][0]
    calls = project.root/"calls"
    return dict(desktop_sha256=hashlib.sha256(app.read_bytes()).hexdigest(),
                steps=results, preserved=pane["draft"] == DRAFT and not pane.get("queue"),
                messages=len(json.loads(project.cli("messages", project.tid))),
                provider_calls=len(calls.read_text().splitlines()) if calls.exists() else 0)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ("cli", "desktop", "output"):
        parser.add_argument(name, type=Path)
    args = parser.parse_args()
    dest = args.output.resolve()
    dest.mkdir(parents=True, exist_ok=False)
    with tempfile.TemporaryDirectory() as tmp:
        desk = workspace("new", "effort-"+str(os.getpid()))
        try:
            result = check(desk, Path(tmp), args.cli.resolve(strict=True),
                           args.desktop.resolve(strict=True), dest)
        finally:
            workspace("close", desk)
    (dest/"result.json").write_text(json.dumps(result, indent=2)+"\n")
    print(result)
    assert result["messages"] == result["provider_calls"] == 0 and result["preserved"]
    assert all(s["actual"] == s["expected"] for s in result["steps"])


if __name__ == "__main__":
    main()
