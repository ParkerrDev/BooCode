"""Review two synthetic reports that reuse a PID on one isolated agent desk."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import sqlite3
import subprocess
import tempfile
import time

from countdown_desktop import Project, wait_for, workspace

NAME = 'omarchy-notification-send'


def notification(home, project, source):
    # Replace the notification display only. Exercise the installed CLI and Rune.
    capture = home/'capture'
    capture.write_text('#!/bin/sh\nprintf "%s\\0" "$@"\n')
    capture.chmod(0o700)
    route = home/'route'
    code = source.read_text()
    assert code.count('/usr/bin/'+NAME) == 2
    route.write_text(code.replace('/usr/bin/'+NAME, str(capture)))
    route.chmod(0o700)
    app = home/'.local/bin/omarchycode'
    app.parent.mkdir(parents=True)
    app.symlink_to(project.app)

    def alert(component):
        result = subprocess.check_output([route, 'Crash report', 'Diagnose', '--exec',
                                          'omarchy-agent-crash', '843', component,
                                          '/example/'+component, '11'],
                                         env=project.env, cwd=project.root, timeout=6)
        return result.decode().rstrip('\0').split('\0')[3:]

    first, second = alert('FirstEditor'), alert('SecondBrowser')
    assert first == [str(app), 'diagnose', '843', 'FirstEditor', '/example/FirstEditor', '11']
    assert second == [str(app), 'diagnose', '843', 'SecondBrowser', '/example/SecondBrowser', '11']
    return [first, second]


def draft(home):
    session = home/'state/desktop-1.json'
    return [p['draft'] for p in json.loads(session.read_bytes())['open'] if p.get('draft')]


def exercise(home, desk, args):
    project = Project(home, args.cli)
    actions = notification(home, project, args.adapter)
    all_drafts = []
    for number, command in enumerate(actions, 1):
        workspace('run', '--desk', desk, 'env', *[f'{k}={v}' for k, v in project.env.items()], *command)
        wait_for(lambda: 'size 1580x980' in workspace('windows', desk))
        time.sleep(1.5)
        # No window in between: the click lands in the composer.
        workspace('shot', desk, args.output/f'draft-{number}.png')
        workspace('key', desk, 'ctrl+q')
        wait_for(lambda: 'size 1580x980' not in workspace('windows', desk))
        saved = [d for d in draft(home) if d.startswith('A process crashed on this Omarchy machine')]
        assert len(saved) == number, draft(home)
        all_drafts = saved
        assert not (project.root/'calls').exists()
        with sqlite3.connect(home/'state/state.db') as db:
            assert db.execute('select count(*) from messages').fetchone() == (0,)
            assert db.execute('select count(*) from live_turns').fetchone() == (0,)
    assert 'FirstEditor' in all_drafts[0] and 'SecondBrowser' in all_drafts[1]
    binaries = [args.adapter, args.cli.resolve(), args.cli.resolve().with_name('omarchycode-desktop')]
    record = {p.name:hashlib.sha256(p.read_bytes()).hexdigest() for p in binaries}
    result = dict(installed=record, reports=len(actions), saved_drafts=len(all_drafts),
                  messages=0, live_turns=0, fixture_calls=0)
    (args.output/'result.json').write_text(json.dumps(result, indent=2)+'\n')
    print('PASS each click opened Omarchy\'s crash prompt as a draft, no messages or live turns')


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('output', type=Path)
    parser.add_argument('--cli', type=Path, default=Path.home()/'.local/bin/p3code')
    parser.add_argument('--adapter', type=Path, default=Path.home()/'.local/share/omarchycode/crash'/NAME)
    args = parser.parse_args()
    args.cli, args.output = args.cli.absolute(), args.output.absolute()
    args.output.mkdir(parents=True, exist_ok=False, mode=0o700)
    with tempfile.TemporaryDirectory() as directory:
        desk = workspace('new', 'p3-crash-'+str(os.getpid()))
        try:
            exercise(Path(directory), desk, args)
        finally:
            workspace('close', desk)


if __name__ == '__main__':
    main()
