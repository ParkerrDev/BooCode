"""Fail a real file read and correct its inputs on an isolated 1600 x 1000 Rune desk."""
import json
import os
from pathlib import Path
import sqlite3
import sys
import tempfile
import time

from action_learning_desktop import Project, wait_for, workspace


def exercise(desk, p, out):
    def click(x, y):
        workspace('mouse', desk, 'click', 'left', x, y)
        time.sleep(.3)

    def shot(name):
        time.sleep(.7)
        workspace('shot', desk, out/f'{name}.png')

    for name, answer in [('a.txt', 3), ('b.txt', 2)]:
        message = p.review('How many lines are in '+name+'?', answer)
        p.teach('once', message)
    p.cli('settings', 'black')
    with sqlite3.connect(p.root/'state/state.db') as db:
        db.execute('INSERT INTO panes(position,thread) VALUES(0,?)', [p.thread])
    db.close()
    launch = {**p.env, 'PATH': os.environ['PATH']}
    app = p.binary.with_name('omarchycode-desktop')
    workspace('run', '--desk', desk, 'env', *[f'{k}={v}' for k,v in launch.items()], app)
    wait_for(lambda: 'size 1580x980' in workspace('windows', desk))
    time.sleep(1.5)
    click(660, 876)
    workspace('type', desk, 'How many lines are in lost.txt?')
    time.sleep(.5)
    click(1258, 832)
    shot('ready')
    click(307, 704)
    wait_for(lambda: p.db('SELECT count(*) FROM brain_failures') == 1)
    shot('restored')
    click(1258, 832)
    shot('retry')
    click(368, 694)
    workspace('key', desk, 'ctrl+a')
    workspace('type', desk, 'c.txt')
    shot('correct')
    click(342, 766)
    shot('updated')
    corrected = 'count lines in c.txt'
    assert corrected not in json.loads(p.cli('prompts'))
    click(647, 542)
    click(694, 883)
    workspace('key', desk, 'ctrl+z')
    shot('undo')
    workspace('key', desk, 'ctrl+shift+z')
    shot('redo')
    click(1258, 832)
    shot('review')
    assert corrected not in json.loads(p.cli('prompts'))
    click(307, 740)
    wait_for(lambda: corrected in json.loads(p.cli('prompts')))
    shot('result')
    assert len(json.loads(p.cli('messages', p.thread))) == 4
    assert p.db('SELECT count(*) FROM brain_failures') == 1
    assert (p.root/'calls').read_text().splitlines() == ['call','call']
    print('PASS Rune failed count, editable correction, separate run and no extra provider calls')


if __name__ == '__main__':
    destination = Path(sys.argv[2]).resolve()
    destination.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory() as home:
        project = Project(home, Path(sys.argv[1]).resolve(strict=True), None)
        screen = workspace('new', 'action-repair-'+str(os.getpid()))
        try:
            exercise(screen, project, destination)
        finally:
            workspace('close', screen)
