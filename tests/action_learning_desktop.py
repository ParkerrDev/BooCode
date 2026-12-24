"""Exercise the installed Rune review and replay on an isolated 1600 x 1000 desk."""
import json
import os
from pathlib import Path
import sqlite3
import subprocess
import sys
import tempfile
import time

from action_learning import ASK, NEXT, Project


def workspace(*args):
    return subprocess.check_output(['agent-ws', *map(str, args)], timeout=15, text=True).strip()


def wait_for(condition):
    for _ in range(60):
        if condition():
            return
        time.sleep(.2)
    raise AssertionError('Timed out waiting for the desktop')


LESSONS = {
    (): ((ASK, 3), NEXT, "2", "How many lines are in c.txt?", "count lines in c.txt"),
    ("--naming",): (("Branch name: Add Caching", "fix/add-caching"), "Branch name: Save Drafts",
                    "fix/save-drafts", "Branch name: Improve Search", "branch name for `Improve Search`"),
    ("--issue",): (("Branch name: CORE-45 Fix Cache", "**fix/CORE-45-fix-cache**"),
                   "Branch name: API-52 Add Tests", "fix/API-52-add-tests",
                   "Branch name: P3-007 Retry API", "branch name for `P3-007 Retry API`"),
    ("--title",): (("Release title: WEB-12 fix uploads", "Fix uploads (WEB-12)"),
                   "Release title: IOS-32 add notes", "Add notes (IOS-32)",
                   "Write a release title for CLI-7 display usage", "release title for `CLI-7 display usage`"),
}


def check(desk, project, capture, scenario):
    first, second, reply, question, canonical = LESSONS[scenario]
    naming = bool(scenario)
    action = "name-release" if scenario == ("--title",) else "name-branch" if naming else "count-lines"

    def click(x, y):
        workspace('mouse', desk, 'click', 'left', x, y)
        time.sleep(.25)

    def shot(name):
        time.sleep(.8)
        workspace('shot', desk, capture/f'{name}.png')

    launch = {**project.env, 'PATH': os.environ['PATH']}
    project.review(*first)
    project.cli('settings', 'black')
    with sqlite3.connect(project.root/'state/state.db') as db:
        db.execute('INSERT INTO panes(position,thread) VALUES(0,?)', [project.thread])
    db.close()
    app = project.binary.with_name('omarchycode-desktop')
    workspace('run', '--desk', desk, 'env', *[f'{k}={v}' for k,v in launch.items()], app)
    wait_for(lambda: 'size 1580x980' in workspace('windows', desk))
    time.sleep(1.3)
    click(660, 937)
    shot('review')
    assert project.teach()['remaining']==0
    click(212, 636 if naming else 614)
    wait_for(lambda: project.teach()['learning']==action)
    shot('learning')
    click(646, 510)
    (project.root/'reply').write_text(reply)
    click(660, 876)
    workspace('type', desk, second)
    time.sleep(.3)
    workspace('key', desk, 'Return')
    wait_for(lambda: 'Ready' in project.teach()['notice'])
    click(660, 876)
    workspace('type', desk, question)
    time.sleep(.5)
    click(1258, 832)
    shot('ready')
    assert question not in json.loads(project.cli('prompts'))
    click(307, 728 if naming else 704)
    wait_for(lambda: question in json.loads(project.cli('prompts')))
    shot('replay')
    assert (project.root/'calls').read_text().splitlines()==['call','call']
    assert canonical in json.loads(project.cli('prompts'))
    assert len(json.loads(project.cli('messages',project.thread)))==4
    print('PASS Rune review, matching second reply, two provider calls and local replay')


if __name__=='__main__':
    capture=Path(sys.argv[2]).resolve()
    capture.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory() as home:
        project=Project(home, Path(sys.argv[1]).resolve(strict=True), None)
        desk=workspace('new', 'count-lesson-'+str(os.getpid()))
        try:
            check(desk, project, capture, tuple(sys.argv[3:]))
        finally:
            workspace('close', desk)
