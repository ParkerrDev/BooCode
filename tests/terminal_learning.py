"""Confirm that local teaching commands in the TUI never reach the provider."""
from pathlib import Path
import fcntl
import json
import os
import pty
import select
import struct
import subprocess
import sys
import tempfile
import termios
import time

from action_learning import ASK, Project


def wait_for(master, marker):
    seen = bytearray()
    end = time.monotonic()+8
    while time.monotonic()<end:
        if select.select([master], [], [], .1)[0]:
            seen.extend(os.read(master, 16384))
            if marker in seen:
                return
    raise RuntimeError(f'Expected {marker!r} in {seen[-420:]!r}')


def terminal(project, commands, marker=b'Demo  /  1'):
    master, slave = pty.openpty()
    fcntl.ioctl(slave, termios.TIOCSWINSZ, struct.pack('HHHH', 45, 160, 0, 0))
    job = subprocess.Popen([project.binary, 'tui', project.thread], cwd=project.project,
                           env=dict(project.env, TERM='xterm-256color'),
                           stdin=slave, stdout=slave, stderr=slave)
    os.close(slave)
    try:
        wait_for(master, marker)
        for command, response in commands:
            os.write(master, f'/brain {command}\r'.encode())
            wait_for(master, response.encode())
        os.write(master,b'\x11')
        assert job.wait(timeout=5)==0
    finally:
        if job.poll() is None:
            job.terminate()
            job.wait(timeout=5)
        os.close(master)


def check(project):
    message = project.review(ASK, 3)
    terminal(project, [('teach ' + command, response) for command, response in [
            ('status --consent', f'/brain teach once {message} --consent'),
            (f'until-ready {message}', 'Nothing was sent'),
            (f'until-ready {message} --consent', '8 checks left'),
            ('stop --consent', 'Learning is off'),
            (f'once {message} --consent', 'Review the latest unedited reply'),
        ]])
    assert not project.teach()['learning']
    assert len(json.loads(project.cli('messages',project.thread)))==2
    assert (project.root/'calls').read_text().splitlines()==['call']
    sample = project.review("filename: Red Car", "red_car.md")
    terminal(project, [
        ("teach status --consent", "new_project.md"),
        (f"teach until-ready {sample} --consent", "8 checks left"),
    ])
    project.send("filename: Blue Train", "blue_train.md")
    terminal(project, [
        ("suggest filename: Pink Bird --consent", "pink_bird.md"),
        ("run filename: Yellow Bird --consent", "yellow_bird.md"),
    ])
    assert (project.root/'calls').read_text().splitlines()==['call']*3
    assert len(json.loads(project.cli("messages",project.thread)))==6
    sample = project.review('Branch name: CORE-45 Fix Cache', '**fix/CORE-45-fix-cache**')
    terminal(project, [
        ('teach status --consent', 'fix/APP-42-new-project'),
        (f'teach until-ready {sample} --consent', '8 checks left'),
    ])
    project.send('Branch name: API-52 Add Tests', 'fix/API-52-add-tests')
    terminal(project, [
        ('suggest Branch name: P3-007 Retry API --consent', 'fix/P3-007-retry-api'),
        ('run Branch name: IOS-149 Restore Tab --consent', 'fix/IOS-149-restore-tab'),
    ])
    assert (project.root/'calls').read_text().splitlines()==['call']*5
    assert len(json.loads(project.cli('messages',project.thread)))==10
    rule = 'Read the release notes before editing the changelog.'
    saved = json.loads(project.cli('brain','learn',project.thread,'skill','review',rule,'--consent'))
    terminal(project, [(f"skill use review {saved['revision']} --consent", "Skill loaded.")])
    layout = json.loads((project.root/'state/terminal-1.json').read_text())
    assert layout['drafts'][project.thread]['draft']==f'Project skill · review\n{rule}\n\n'
    assert (project.root/'calls').read_text().splitlines()==['call']*5
    assert len(json.loads(project.cli('messages',project.thread)))==10
    terminal(project, [], b'Read the release notes')
    assert json.loads((project.root/'state/terminal-1.json').read_text())['drafts']==layout['drafts']
    assert (project.root/'calls').read_text().splitlines()==['call']*5
    print('PASS project skill saved and restored as an unsent terminal draft')
    print('PASS terminal issue keys and bold reply review')
    print('PASS terminal naming review, preview and local replay')
    print('PASS terminal preview, missing consent, start, stop and stale approval with no new agent turn')


if __name__=='__main__':
    with tempfile.TemporaryDirectory() as tmp:
        check(Project(tmp, Path(sys.argv[1]).resolve(strict=True),
                      Path(sys.argv[2]).resolve(strict=True) if len(sys.argv)>2 else None))
