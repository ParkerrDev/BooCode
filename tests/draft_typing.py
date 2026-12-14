"""Exercise continuous Rune input and a second draft during a held send."""
import hashlib
import json
import os
from pathlib import Path
import sqlite3
import stat
import sys
import tempfile
import time

from countdown_desktop import Project, interrupt, start, wait_for, workspace

SECOND = 'This belongs in the editor'


def exercise(desk, project, home, output):
    app = project.app.with_name('omarchycode-desktop')
    session = home/'state/desktop-1.json'

    def pane():
        assert stat.S_IMODE(session.stat().st_mode) == 0o600
        return json.loads(session.read_bytes())['open'][0]

    def closed():
        return 'size 1580x980' not in workspace('windows', desk)

    def both():
        data = pane()
        return (data['draft'] == SECOND and
                [q['prompt'] for q in data.get('queue', [])] == [typed])

    with sqlite3.connect(home/'state/state.db') as db:
        db.execute('INSERT INTO panes(position,thread) VALUES(0,?)', [project.tid])
    db.close()
    pid = start(desk, project, app)
    workspace('mouse', desk, 'click', 'left', 680, 878)
    typed = 'count' * 6
    checkpoints = []
    last = 0
    for key in typed:
        workspace('key', desk, key)
        time.sleep(.085)
        if session.is_file() and session.stat().st_mtime_ns != last:
            last = session.stat().st_mtime_ns
            text = pane()['draft']
            if text:
                assert typed.startswith(text)
                checkpoints.append(len(text))
    wait_for(lambda: session.is_file() and pane()['draft'] == typed)
    if not checkpoints or checkpoints[-1] != len(typed):
        checkpoints.append(len(typed))
    assert 2 <= len(checkpoints) <= 4 and checkpoints[0] < len(typed), checkpoints
    unchanged = session.stat().st_mtime_ns
    time.sleep(.8)
    assert session.stat().st_mtime_ns == unchanged
    began = time.monotonic()
    workspace('key', desk, 'Return')
    time.sleep(.25)
    workspace('type', desk, SECOND)
    time.sleep(.85)
    elapsed = interrupt(pid, app, home, began)
    wait_for(closed)
    assert both(), pane()
    start(desk, project, app)
    time.sleep(3.5)
    workspace('shot', desk, output/'restored.png')
    workspace('key', desk, 'ctrl+q')
    wait_for(closed)
    assert both(), pane()
    assert not (project.root/'calls').exists()
    with sqlite3.connect(home/'state/state.db') as db:
        assert db.execute('SELECT count(*) FROM prompts').fetchone() == (0,)
        assert db.execute('SELECT count(*) FROM messages').fetchone() == (0,)
    db.close()
    return dict(binary=hashlib.sha256(app.read_bytes()).hexdigest(), keys=len(typed),
                checkpoints=checkpoints, idle_writes=0, interrupt_ms=elapsed, held=1,
                editable=1, provider_calls=0, messages=0, prompts=0)


if __name__ == '__main__':
    out = Path(sys.argv[2]).resolve()
    out.mkdir(parents=True, exist_ok=False)
    with tempfile.TemporaryDirectory() as temp:
        project = Project(Path(temp), Path(sys.argv[1]).resolve(strict=True))
        project.cli('settings', 'black')
        desk = workspace('new', 'draft-typing-'+str(os.getpid()))
        try:
            result = exercise(desk, project, Path(temp), out)
        finally:
            workspace('close', desk)
    (out/'result.json').write_text(json.dumps(result, indent=2)+'\n')
    print(result)
