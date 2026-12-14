"""Recover two private editors after a forced exit. Each test owns its own disposable home."""
import argparse
import fcntl
import hashlib
import json
import os
from pathlib import Path
import pty
import sqlite3
import struct
import subprocess
import tempfile
import termios
import time

from countdown_desktop import Project, interrupt, start, wait_for, workspace
from escape_draft import quit_terminal
from first_send import expect

OLD = 'Old text that I deleted'
NEW = 'Do this later'
SUFFIX = ' after restart'


def make_unwritable(path):
    path.rename(path.with_suffix('.prior'))
    path.mkdir()


def allow_writes(path):
    path.rmdir()
    path.with_suffix('.prior').rename(path)


def desktop(desk, project, home, output, retry):
    binary = project.app.with_name('omarchycode-desktop')
    state = home/'state/desktop-1.json'
    with sqlite3.connect(home/'state/state.db') as db:
        db.executemany('INSERT INTO panes(position,thread) VALUES(?,?)', [(0,1),(1,2)])
    db.close()

    def read():
        data = json.loads(state.read_bytes())
        return {pane['target']['thread']: pane['draft'] for pane in data['open']}

    def key(name):
        workspace('key', desk, name)

    def close():
        key('ctrl+q')
        wait_for(lambda: 'size 1580x980' not in workspace('windows', desk))

    start(desk, project, binary)
    key('ctrl+1')
    workspace('type', desk, OLD)
    close()
    assert read() == {1: OLD, 2: ''}, read()
    pid = start(desk, project, binary)
    if retry:
        make_unwritable(state)
    key('ctrl+2')
    workspace('type', desk, NEW)
    key('ctrl+1')
    key('ctrl+a')
    key('BackSpace')
    time.sleep(1.25)
    workspace('shot', desk, output/'editing.png')
    if retry:
        allow_writes(state)
        wait_for(lambda: read() == {1: '', 2: NEW})
    interrupt(pid, binary, home, time.monotonic())
    wait_for(lambda: 'size 1580x980' not in workspace('windows', desk))
    disk = read()
    start(desk, project, binary)
    workspace('shot', desk, output/'reopened.png')
    key('ctrl+2')
    key('End')
    workspace('type', desk, SUFFIX)
    close()
    return binary, disk, read()


def terminal(project, home, retry):
    state = home/'state/terminal-1.json'

    def read():
        data = json.loads(state.read_bytes())
        return {i: data['drafts'].get(str(i), {}).get('draft','') for i in [1,2]}

    def run(phase):
        master, slave = pty.openpty()
        fcntl.ioctl(slave, termios.TIOCSWINSZ, struct.pack('HHHH', 36, 130, 0, 0))
        args = ['1', '2'] if phase == 0 else []
        job = subprocess.Popen([project.app, 'tui', *args], cwd=project.root,
                               env=dict(project.env, TERM='xterm-256color'),
                               stdin=slave, stdout=slave, stderr=slave)
        os.close(slave)
        try:
            expect(master, b'Count  /  1')
            if phase == 0:
                os.write(master, b'\x021'+OLD.encode())
                expect(master, b'> '+OLD.encode())
            if phase == 1:
                if retry:
                    make_unwritable(state)
                os.write(master, b'\t\x1b[200~'+NEW.encode()+b'\x1b[201~')
                expect(master, b'> '+NEW.encode())
                os.write(master, b'\t\x15')
                if retry:
                    expect(master, b'only in this terminal')
                    allow_writes(state)
                    wait_for(lambda: read() == {1: '', 2: NEW})
                else:
                    time.sleep(1.25)
                assert job.poll() is None
                return
            if phase == 2:
                os.write(master, b'\t'+SUFFIX.encode())
                expect(master, SUFFIX.encode())
            quit_terminal(job, master)
        finally:
            job.kill()
            job.wait()
            os.close(master)

    run(0)
    assert read() == {1: OLD, 2: ''}, read()
    run(1)
    disk = read()
    run(2)
    return project.app, disk, read()


def measure(args, home):
    project = Project(home, args.cli.resolve(strict=True))
    project.cli('settings','black')
    assert int(project.tid) == 1 and int(project.cli('new', '1', 'Count')) == 2
    if args.desktop:
        desk = workspace('new', 'private-edit-'+str(os.getpid()))
        try:
            binary, disk, reopened = desktop(desk, project, home, args.output, args.retry)
        finally:
            workspace('close', desk)
    else:
        binary, disk, reopened = terminal(project, home, args.retry)
    with sqlite3.connect(home/'state/state.db') as db:
        assert db.execute('SELECT count(*) FROM messages').fetchone() == (0,)
        assert db.execute('SELECT count(*) FROM prompts').fetchone() == (0,)
    db.close()
    assert not (project.root/'calls').exists()
    return dict(binary=hashlib.sha256(binary.read_bytes()).hexdigest(),
                cleared=disk.get(1) == reopened.get(1) == '',
                saved=disk.get(2) == NEW, editable=reopened.get(2) == NEW+SUFFIX,
                messages=0, prompts=0, provider_calls=0)


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('cli',type=Path)
    parser.add_argument('output',type=Path)
    parser.add_argument('--desktop',action='store_true')
    parser.add_argument('--retry',action='store_true')
    args = parser.parse_args()
    args.output.mkdir(parents=True, exist_ok=False)
    with tempfile.TemporaryDirectory() as temp:
        result = measure(args, Path(temp))
    (args.output/'result.json').write_text(json.dumps(result,indent=2)+'\n')
    print(result)
    assert result['saved'] and result['cleared'] and result['editable']
