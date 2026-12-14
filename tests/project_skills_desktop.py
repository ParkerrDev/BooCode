"""Drive the project Skills panel on a private Rune desk with a local fixture."""
import json
import os
from pathlib import Path
import sqlite3
import sys
import tempfile
import time

from action_learning_desktop import wait_for, workspace
from project_skills import BEFORE, setup, teach


def run(desk, home, binary, capture):
    p = setup(home,binary)
    teach(p,'Format SYNC-24 fix offline drafts as a release title.', 'Fix offline drafts (SYNC-24)')
    p.cli('settings','black')
    with sqlite3.connect(home/'state/state.db') as db:
        db.execute('INSERT INTO panes(position,thread) VALUES(0,?)', [p.tid])
    db.close()
    launch = {**p.env, 'PATH':str(home)+os.pathsep+os.environ['PATH']}
    app=binary.with_name('omarchycode-desktop')
    workspace('run','--desk',desk,'env',*[f'{k}={v}' for k,v in launch.items()],app)
    wait_for(lambda:'size 1580x980' in workspace('windows',desk))

    def click(x,y):
        workspace('mouse',desk,'click','left',x,y)
        time.sleep(.35)

    def shot(name):
        time.sleep(.7)
        workspace('shot',desk,capture/f'{name}.png')

    def has_proposal():
        with sqlite3.connect(home/'state/state.db') as db:
            return db.execute("SELECT count(*) FROM skill_reviews").fetchone() == (1,)

    time.sleep(1.3)
    click(680,878)
    prompt = 'Draft the next release title.'
    workspace('type',desk,prompt)
    time.sleep(.7)
    click(660,936)
    time.sleep(.6)
    shot('actions')
    click(414,508)
    time.sleep(1)
    shot('skills')
    click(113,655)
    wait_for(has_proposal)
    shot('suggested')
    assert not p.brain('skill','status')['active']
    click(98,665)
    wait_for(lambda: not has_proposal())
    shot('saved')
    assert p.brain('skill','status')['active'][0]['content']==BEFORE
    click(94,802)
    shot('draft')
    click(732,875)
    workspace('key',desk,'ctrl+z')
    shot('undone')
    workspace('key',desk,'ctrl+q')
    session = home/'state/desktop-1.json'
    wait_for(lambda: session.exists() and json.loads(session.read_bytes())['open'][0]['draft']==prompt)
    assert (p.root/'calls').read_text().splitlines()==['provider']
    assert len(json.loads(p.cli('messages',p.tid))) == 2
    print('PASS Rune skill proposal, review, save, draft insertion and Undo without sending')


if __name__=='__main__':
    dest = Path(sys.argv[2]).resolve()
    dest.mkdir(parents=True,exist_ok=True)
    with tempfile.TemporaryDirectory() as tmp:
        desk = workspace('new','skill-review-'+str(os.getpid()))
        try:
            run(desk,Path(tmp),Path(sys.argv[1]).resolve(strict=True),dest)
        finally:
            workspace('close',desk)
