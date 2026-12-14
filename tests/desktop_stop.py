"""Check the explicit desktop Stop control with unsent text and Escape without a draft."""
import json
import os
from pathlib import Path
import sqlite3
import sys
import tempfile
import time

from active_turn_desktop import FIRST, PROVIDER, WITHDRAWN
from countdown_desktop import Project, start, wait_for, workspace
from escape_draft import probe


def check(desk, home, binary, draft):
    project = Project(home, binary)
    (home/'counter').write_text(f'#!{sys.executable}\n'+PROVIDER)
    project.cli('settings', 'black')
    with sqlite3.connect(home/'state/state.db') as db:
        db.execute('INSERT INTO panes(position,thread) VALUES(0,?)', [project.tid])
    db.close()
    start(desk, project, binary.with_name('omarchycode-desktop'))
    session = home/'state/desktop-1.json'

    def saved():
        return json.loads(session.read_bytes())['open'][0]['draft']

    workspace('mouse', desk, 'click', 'left', 680, 878)
    workspace('type', desk, FIRST)
    workspace('key', desk, 'Return')
    wait_for(lambda: (project.root/'ticks').is_file() and not saved())
    if draft:
        workspace('mouse', desk, 'click', 'left', 680, 878)
        workspace('type', desk, draft)
        assert probe(project.root, lambda: workspace('key', desk, 'Escape'))
        workspace('mouse', desk, 'click', 'left', 1244, 936)
    else:
        workspace('key', desk, 'Escape')
    wait_for(lambda: json.loads(project.cli('inspect', project.tid))['status'] == 'stopped')
    old = (project.root/'ticks').read_bytes()
    time.sleep(.3)
    assert (project.root/'ticks').read_bytes() == old
    workspace('key', desk, 'ctrl+q')
    wait_for(lambda: 'size 1580x980' not in workspace('windows', desk))
    assert saved() == draft
    assert not (project.root/'finished').exists()
    assert (project.root/'calls').read_text().count('\n') == 1
    assert WITHDRAWN not in (project.root/'context').read_text()


if __name__ == '__main__':
    for draft in ('', WITHDRAWN):
        with tempfile.TemporaryDirectory() as tmp:
            desk = workspace('new', 'explicit-stop-'+str(os.getpid()))
            try:
                check(desk, Path(tmp), Path(sys.argv[1]).resolve(strict=True), draft)
            finally:
                workspace('close', desk)
    print('PASS desktop empty Escape stopped, draft Escape preserved the turn, Stop kept private text')
