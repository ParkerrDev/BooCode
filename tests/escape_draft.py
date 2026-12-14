"""Check Escape during a live turn in a temporary home. No provider account is used."""
import argparse
import errno
import fcntl
import hashlib
import json
import os
from pathlib import Path
import pty
import select
import sqlite3
import struct
import subprocess
import sys
import tempfile
import termios
import time

from active_turn_desktop import FIRST, PROVIDER, WITHDRAWN
from countdown_desktop import Project, start, wait_for, workspace
from first_send import expect


def probe(root, action):
    ticks = root/'ticks'
    count = len(ticks.read_text().splitlines())
    action()
    time.sleep(.7)
    after = ticks.read_text().splitlines()
    assert set(after) == set((root/'calls').read_text().splitlines()) and len(set(after)) == 1
    return len(after) - count >= 6


def desk_case(desk, app, project, home, output):
    with sqlite3.connect(home/'state/state.db') as db:
        db.execute('INSERT INTO panes(position,thread) VALUES(0,?)', [project.tid])
    db.close()
    start(desk, project, app)
    session = home/'state/desktop-1.json'

    def pane():
        return json.loads(session.read_bytes())['open'][0]

    def key(name):
        workspace('key', desk, name)

    def focus():
        workspace('mouse', desk, 'click', 'left', 680, 878)

    focus()
    workspace('type', desk, FIRST)
    key('Return')
    wait_for(lambda: (project.root/'ticks').exists())
    workspace('type', desk, WITHDRAWN)
    key('Return')
    wait_for(lambda: len(pane().get('queue', [])) == 1)
    results = {'undo': probe(project.root, lambda: key('Escape'))}
    wait_for(lambda: pane()['draft'] == WITHDRAWN and not pane().get('queue'))
    for label, command in [('find', 'ctrl+f'), ('models', 'ctrl+l'), ('help', 'F1')]:
        focus()
        key(command)
        time.sleep(.4)
        workspace('shot', desk, output/(label+'.png'))
        results[label] = probe(project.root, lambda: key('Escape'))
        workspace('shot', desk, output/(label+'-closed.png'))
        if not results[label]:
            break
    if all(results.values()):
        focus()
        results['draft'] = probe(project.root, lambda: key('Escape'))
    finish(project.root, results)
    workspace('shot', desk, output/'final.png')
    key('ctrl+q')
    wait_for(lambda: 'size 1580x980' not in workspace('windows', desk))
    assert pane()['draft'] == WITHDRAWN and not pane().get('queue')
    return results


def finish(root, results):
    (root/'continue').touch()
    if all(results.values()):
        wait_for(lambda: (root/'finished').exists())
    time.sleep(.6)


def quit_terminal(job, master):
    # A final repaint can fill the Mac PTY buffer before the child exits.
    os.write(master, b'\x11')
    end = time.monotonic() + 5
    while job.poll() is None and time.monotonic() < end:
        if select.select([master], [], [], .1)[0]:
            try:
                if not os.read(master, 8192):
                    break
            except OSError as error:
                if error.errno != errno.EIO:
                    raise
                break
    assert job.wait(timeout=2) == 0


def terminal_case(project, home):
    master, slave = pty.openpty()
    fcntl.ioctl(slave, termios.TIOCSWINSZ, struct.pack('HHHH', 36, 130, 0, 0))
    job = subprocess.Popen([project.app, 'tui', project.tid], cwd=project.root,
                           env=dict(project.env, TERM='xterm-256color'),
                           stdin=slave, stdout=slave, stderr=slave)
    os.close(slave)
    try:
        expect(master, b'Count  /  1')
        os.write(master, FIRST.encode()+b'\r\r')
        wait_for(lambda: (project.root/'ticks').exists())
        os.write(master, WITHDRAWN.encode()+b'\r')
        expect(master, b'Queued 1/1')
        results = {'undo': probe(project.root, lambda: os.write(master, b'\x1b'))}
        expect(master, b'Follow-up withdrawn')
        results['draft'] = probe(project.root, lambda: os.write(master, b'\x1b'))
        finish(project.root, results)
        quit_terminal(job, master)
        pane = json.loads((home/'state/terminal-1.json').read_bytes())['drafts']['1']
        assert pane['draft'] == WITHDRAWN and not pane.get('outbox')
        return results
    finally:
        job.kill()
        job.wait()
        os.close(master)


def check(home, binary, output, desktop):
    project = Project(home, binary)
    (home/'counter').write_text(f'#!{sys.executable}\n'+PROVIDER)
    project.cli('settings', 'black')
    if desktop:
        desk = workspace('new', 'escape-draft-'+str(os.getpid()))
        try:
            binary = binary.with_name('omarchycode-desktop')
            results = desk_case(desk, binary, project, home, output)
        finally:
            workspace('close', desk)
    else:
        results = terminal_case(project, home)
    messages = json.loads(project.cli('messages', project.tid))
    assert (project.root/'calls').read_text().count('\n') == 1
    assert WITHDRAWN not in (project.root/'context').read_text() and WITHDRAWN not in str(messages)
    finished = (project.root/'finished').exists()
    if finished:
        assert len(messages) == 2 and 'Original request complete' in str(messages)
    return dict(binary=hashlib.sha256(binary.read_bytes()).hexdigest(), provider_calls=1,
                stayed_active=results, finished=finished, draft_preserved=True)


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('binary', type=Path)
    parser.add_argument('output', type=Path)
    parser.add_argument('--desktop', action='store_true')
    args = parser.parse_args()
    args.output.mkdir(parents=True, exist_ok=False)
    with tempfile.TemporaryDirectory() as folder:
        result = check(Path(folder), args.binary.resolve(strict=True), args.output, args.desktop)
    (args.output/'result.json').write_text(json.dumps(result, indent=2)+'\n')
    print(result)
    assert result['finished'] and all(result['stayed_active'].values())
