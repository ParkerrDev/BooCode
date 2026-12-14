"""Change the provider while a first message is still local. Only uses fixture accounts."""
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
import tempfile
import termios
import time

from countdown_desktop import Project, start, wait_for, workspace

PROMPT = 'count lines in a.txt'


def change(home):
    config = home/'state/providers.json'
    profiles = json.loads(config.read_text())
    [count] = [p for p in profiles if p['name'] == 'Count']
    count['args'] = ['other-connection']
    temporary = home/'state/updated.json'
    temporary.write_text(json.dumps(profiles))
    temporary.replace(config)


def expect(master, marker):
    end = time.monotonic() + 6
    text = bytearray()
    while marker not in text and time.monotonic() < end:
        if select.select([master], [], [], .2)[0]:
            chunk = os.read(master, 8192)
            if not chunk:
                break
            text.extend(chunk)
    if marker not in text:
        raise AssertionError((marker, text[-360:]))


def terminal(home, project, now):
    session = home/'state/terminal-1.json'
    master, slave = pty.openpty()
    fcntl.ioctl(slave, termios.TIOCSWINSZ, struct.pack('HHHH', 36, 130, 0, 0))
    env = dict(project.env, TERM='xterm-256color')
    job = subprocess.Popen([project.app, 'tui', project.tid], cwd=project.root, env=env,
                           stdin=slave, stdout=slave, stderr=slave)
    os.close(slave)
    try:
        expect(master, b'Count  /  1')
        source = project.root/'note.txt'
        source.write_text('original bytes')
        os.write(master, b'\x14'+os.fsencode(source)+b'\r')
        expect(master, b'Attached note.txt')
        source.unlink()
        os.write(master, PROMPT.encode()+b'\r')
        expect(master, b'Esc undo send')
        original = json.loads(session.read_text())['drafts']['1']
        assert original['draft'] == PROMPT and len(original['files']) == 1
        change(home)
        if now:
            os.write(master, b'\r')
        time.sleep(.8 if now else 3.8)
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
    finally:
        job.kill()
        job.wait()
        os.close(master)
    draft = json.loads(session.read_text())['drafts'].get('1', {})
    return project.app, draft.get('draft') == PROMPT and draft.get('files') == original['files']


def desktop(home, project, dest):
    binary = project.app.with_name('omarchycode-desktop')
    session = home/'state/desktop-1.json'
    desk = workspace('new', 'first-send-'+str(os.getpid()))
    try:
        start(desk, project, binary)
        workspace('mouse', desk, 'click', 'left', 680, 878)
        workspace('type', desk, PROMPT)
        time.sleep(.3)
        workspace('key', desk, 'Return')
        time.sleep(.7)
        assert json.loads(session.read_bytes())['open'][0]['draft'] == PROMPT
        change(home)
        time.sleep(3.4)
        workspace('shot', desk, dest/'after.png')
        workspace('key', desk, 'ctrl+q')
        wait_for(lambda: 'size 1580x980' not in workspace('windows', desk))
    finally:
        workspace('close', desk)
    return binary, json.loads(session.read_bytes())['open'][0]['draft'] == PROMPT


def measure(home, cli, mode, dest):
    project = Project(home, cli)
    project.cli('settings', 'black')
    with sqlite3.connect(home/'state/state.db') as db:
        db.execute('INSERT INTO panes(position,thread) VALUES(0,?)', [project.tid])
    db.close()
    binary, draft = (desktop(home, project, dest) if mode == 'desktop' else
                     terminal(home, project, mode == 'send_now'))
    with sqlite3.connect(home/'state/state.db') as db:
        messages, prompts = db.execute(
            'SELECT (SELECT count(*) FROM messages),(SELECT count(*) FROM prompts)').fetchone()
    db.close()
    calls = project.root/'calls'
    return dict(binary=hashlib.sha256(binary.read_bytes()).hexdigest(), draft_restored=draft,
                messages=messages, prompts=prompts,
                provider_calls=len(calls.read_text().splitlines()) if calls.exists() else 0)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('cli', type=Path)
    parser.add_argument('output', type=Path)
    parser.add_argument('--desktop', action='store_true')
    parser.add_argument('--measure-only', action='store_true')
    args = parser.parse_args()
    dest = args.output.resolve()
    dest.mkdir(parents=True, exist_ok=False)
    results = {}
    for mode in ['send_now', 'timer'] + (['desktop'] if args.desktop else []):
        with tempfile.TemporaryDirectory() as tmp:
            row = measure(Path(tmp), args.cli.resolve(strict=True), mode, dest)
        results[mode] = row
        print(mode, row, flush=True)
    (dest/'result.json').write_text(json.dumps(results, indent=2)+'\n')
    if not args.measure_only:
        for row in results.values():
            assert row['draft_restored'] and row['provider_calls'] == row['prompts'] == row['messages'] == 0


if __name__ == '__main__':
    main()
