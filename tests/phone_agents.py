"""Check the iOS agent tree against the installed gateway in a disposable workspace."""
from contextlib import closing
import json
import os
from pathlib import Path
import re
import secrets
import sqlite3
import subprocess
import tempfile
import time

from paired_recovery import APP, Workspace, stop, versions
from phone_trio import connect, see, simulator, start, tap, type_message


def capture(name):
    if directory := os.environ.get('P3_PHONE_SHOTS'):
        simulator('screenshot', '--out', str(Path(directory)/f'{name}.png'))


def long_family(server):
    with closing(sqlite3.connect(server.db)) as db, db:
        db.executemany('INSERT INTO threads(project, provider, parent, title) VALUES(1, ?, 1, ?)',
                       [('Echo', f'Review module {i}') for i in range(1, 33)])
    tap('refresh')
    see('Review module 32.*id=thread-37 ')
    tap('fold-1')
    see('35 agents.*id=thread-1 ')
    tap('fold-1')
    _, first = see('Review module 32.*id=thread-37 ')
    assert 'id=thread-4 ' not in first
    for swipe in range(1, 13):
        simulator('swipe', 'up')
        time.sleep(.8)
        screen = simulator('snapshot', '--text')
        if 'id=thread-2 ' in screen and 'id=thread-4 ' in screen:
            break
    else:
        raise RuntimeError('Oldest child never appeared')
    capture('agent-scrolled')
    tap('thread-4')
    see('value="Keep with logs" id=draft')
    return swipe


def connected_agents(server):
    build = versions()
    cli, state = server.cli, server.root
    cli('send', '1', 'Check the workspace')
    options = json.loads(server.providers)
    options[1].update(command='sh', args=['-c',
        'cat; i=0; while [ ! -f "$1" ] && [ "$i" -lt 1800 ]; do sleep .1; i=$((i+1)); done; test -f "$1"',
        'phone-agents', str(state/'finish')])
    (state/'providers.json').write_text(json.dumps(options))

    def inspect(thread):
        return json.loads(cli('inspect', thread))

    with closing(sqlite3.connect(server.db)) as db, db:
        db.executemany('INSERT INTO threads(project, provider, parent, title) VALUES(1, ?, ?, ?)',
                       [('Second', 1, 'Review the tests'), ('Second', 1, 'Check the build'),
                        ('Echo', 3, 'Read the logs'), ('Echo', None, 'Separate chat')])
    key = state / 'key'
    key.write_text(secrets.token_hex(32))
    job, port = start(server, key, 0, '--stop-local')
    processes = []
    try:
        for thread, text in [('2', 'Review the tests'), ('3', 'Check the build')]:
            processes.append(subprocess.Popen([APP, 'send', thread, text], cwd=state, env=server.env,
                                              stdout=subprocess.DEVNULL, stderr=subprocess.PIPE))
            for _ in range(80):
                if inspect(thread)['turn']:
                    break
                time.sleep(.05)
        turns = {t:inspect(t)['turn'] for t in ('2', '3')}
        assert all(turns.values())
        connect(server, key, port, thread=None)
        see('id=thread-5 ')
        capture('agent-projects')
        tap('thread-1')
        type_message('Keep with parent')
        tap('agents')
        see('child of thread 3.*id=thread-4 ')
        assert 'id=thread-5 ' not in simulator('snapshot', '--text')
        capture('agent-family')
        tap('fold-1')
        see('3 agents · 2 running')
        assert not re.search('id=thread-[234] ', simulator('snapshot', '--text'))
        tap('refresh')
        see('3 agents · 2 running')
        capture('agent-folded')
        tap('fold-1')
        tap('fold-3')
        see('1 agent.*id=thread-3 ')
        assert 'id=thread-4 ' not in simulator('snapshot', '--text')
        tap('fold-3')
        tap('thread-4')
        see('No messages yet')
        type_message('Keep with logs')
        tap('agents')
        tap('thread-3')
        see('id=stop ')
        tap('stop')
        assert processes[1].wait(timeout=10) and inspect('3')['status'] == 'stopped'
        assert inspect('2')['turn'] == turns['2'] and processes[0].poll() is None
        tap('agents')
        see('stopped.*id=thread-3 ')
        capture('agent-stopped')
        tap('thread-4')
        see('value="Keep with logs" id=draft')
        tap('agents')
        tap('thread-1')
        see('value="Keep with parent" id=draft')
        assert len(json.loads(cli('messages', '1'))) == 2 and not json.loads(cli('messages', '4'))
        assert not json.loads(cli('prompts', 'Keep with'))
        tap('agents')
        see('running.*id=thread-2 ')
        tap('fold-1')
        see('3 agents · 1 running')
        (state/'finish').touch()
        assert processes[0].wait(timeout=10) == 0
        _, tree = see(r'3 agents" id=thread-1 ')
        assert 'id=thread-2 ' not in tree
        tap('fold-1')
        see('idle.*id=thread-2 ')
        swipes = long_family(server)
        tap('back')
        see('id=thread-5 ')
        tap('back')
        tap('disconnect')
        see('Open the pairing QR on your computer')
        assert versions() == build
        return dict(linux=build, swipes=swipes, agents=35, stopped=3, uninterrupted=2,
                    running_counts=[2, 1, 0], unsent_threads=[1, 4], separate_hidden=True)
    finally:
        stop(job)
        (state/'finish').touch(exist_ok=True)
        for process in processes:
            stop(process)


if __name__ == '__main__':
    if not __debug__:
        raise SystemExit('Assertions required')
    os.umask(0o077)
    with tempfile.TemporaryDirectory() as folder:
        print(json.dumps(connected_agents(Workspace(Path(folder), 'Second')), indent=2))
