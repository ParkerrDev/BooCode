"""Interrupt only our own desktop fixture during Undo, then check a cold start."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import runpy
import signal
import sqlite3
import tempfile
import time

from action_learning_desktop import wait_for, workspace

Project = runpy.run_path(Path(__file__).resolve().parents[1] / 'bin/check-knowledge')['Project']
PROMPT = 'count lines in a.txt'


def start(desk, project, app):
    home = Path(project.env['HOME'])
    pidfile = home / 'child'
    pidfile.unlink(missing_ok=True)
    workspace('run', '--desk', desk, 'env', *[f'{k}={v}' for k, v in project.env.items()],
              '/bin/sh', '-c', 'echo $$ > "$HOME/child"; exec "$1"', 'countdown', app)
    wait_for(lambda: pidfile.exists() and 'size 1580x980' in workspace('windows', desk))
    time.sleep(1.4)
    return int(pidfile.read_text())


def interrupt(pid, app, home, started):
    fd = os.pidfd_open(pid)
    try:
        proc = Path('/proc') / str(pid)
        if not (proc / 'exe').samefile(app):
            raise RuntimeError('Wrong desktop process')
        if os.fsencode(f'HOME={home}') not in (proc / 'environ').read_bytes().split(b'\0'):
            raise RuntimeError('Wrong desktop home')
        elapsed = time.monotonic() - started
        if elapsed >= 2.8:
            raise RuntimeError('Missed the countdown')
        signal.pidfd_send_signal(fd, signal.SIGKILL)
        return round(1000 * elapsed)
    finally:
        os.close(fd)


def saved(session):
    if not session.is_file():
        return False
    pane = json.loads(session.read_bytes())['open'][0]
    return pane['draft'] == PROMPT and not pane.get('queue')


def run(desk, home, cli, app, dest):
    project = Project(home, cli)
    project.cli('settings', 'black')
    with sqlite3.connect(home / 'state/state.db') as db:
        db.execute('INSERT INTO panes(position,thread) VALUES(0,?)', [project.tid])
    db.close()
    session = home / 'state/desktop-1.json'
    pid = start(desk, project, app)
    workspace('mouse', desk, 'click', 'left', 680, 878)
    workspace('type', desk, PROMPT)
    time.sleep(.5)
    started = time.monotonic()
    workspace('key', desk, 'Return')
    time.sleep(.8)
    workspace('shot', desk, dest / 'pending.png')
    elapsed = interrupt(pid, app, home, started)
    wait_for(lambda: 'size 1580x980' not in workspace('windows', desk))
    before = saved(session)
    start(desk, project, app)
    time.sleep(3.5)
    workspace('shot', desk, dest / 'reopened.png')
    workspace('key', desk, 'ctrl+q')
    wait_for(lambda: 'size 1580x980' not in workspace('windows', desk))
    calls = project.root / 'calls'
    return dict(desktop_sha256=hashlib.sha256(app.read_bytes()).hexdigest(),
                interrupt_ms=elapsed, saved=before, recovered=saved(session),
                messages=len(json.loads(project.cli('messages', project.tid))),
                provider_calls=len(calls.read_text().splitlines()) if calls.exists() else 0)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('cli', type=Path)
    parser.add_argument('desktop', type=Path)
    parser.add_argument('output', type=Path)
    parser.add_argument('--measure-only', action='store_true')
    args = parser.parse_args()
    dest = args.output.resolve()
    dest.mkdir(parents=True, exist_ok=False)
    with tempfile.TemporaryDirectory() as tmp:
        desk = workspace('new', 'countdown-' + str(os.getpid()))
        try:
            result = run(desk, Path(tmp), args.cli.resolve(strict=True),
                         args.desktop.resolve(strict=True), dest)
        finally:
            workspace('close', desk)
    report = json.dumps(result, indent=2)
    (dest / 'result.json').write_text(report + '\n')
    print(report)
    assert result['messages'] == result['provider_calls'] == 0
    if not args.measure_only:
        assert result['saved'] and result['recovered']


if __name__ == '__main__':
    main()
