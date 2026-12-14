"""An empty composer can stop a turn. An attachment alone protects one."""
import fcntl
import json
import os
from pathlib import Path
import pty
import struct
import subprocess
import sys
import tempfile
import termios
import time

from active_turn_desktop import FIRST, PROVIDER
from countdown_desktop import Project, wait_for
from escape_draft import probe, quit_terminal
from first_send import expect


def check(binary, home, attachment):
    project = Project(home, binary)
    (home/'counter').write_text(f'#!{sys.executable}\n'+PROVIDER)
    master, slave = pty.openpty()
    fcntl.ioctl(slave, termios.TIOCSWINSZ, struct.pack('HHHH', 36, 130, 0, 0))
    job = subprocess.Popen([binary, 'tui', project.tid], cwd=project.root,
                           env=dict(project.env, TERM='xterm-256color'),
                           stdin=slave, stdout=slave, stderr=slave)
    os.close(slave)
    try:
        expect(master, b'Count  /  1')
        os.write(master, FIRST.encode()+b'\r\r')
        wait_for(lambda: (project.root/'ticks').exists())
        if attachment:
            source = home/'pending.txt'
            source.write_text('Here is a local file')
            os.write(master, b'\x14'+os.fsencode(source)+b'\r')
            expect(master, b'Attached pending.txt')
            assert probe(project.root, lambda: os.write(master, b'\x1b'))
        os.write(master, b'\x03' if attachment else b'\x1b')
        wait_for(lambda: json.loads(project.cli('inspect', project.tid))['status'] == 'stopped')
        old = (project.root/'ticks').read_bytes()
        time.sleep(.3)
        assert (project.root/'ticks').read_bytes() == old
        quit_terminal(job, master)
        data = json.loads((home/'state/terminal-1.json').read_bytes())
        draft = data['drafts'].get('1', {})
        assert len(draft.get('files', [])) == int(attachment)
        assert not (project.root/'finished').exists()
        assert (project.root/'calls').read_text().count('\n') == 1
        assert 'pending.txt' not in (project.root/'context').read_text()
    finally:
        job.kill()
        job.wait()
        os.close(master)


if __name__ == '__main__':
    for attachment in (False, True):
        with tempfile.TemporaryDirectory() as folder:
            check(Path(sys.argv[1]).resolve(strict=True), Path(folder), attachment)
    print('PASS empty Escape stopped one turn, attachment-only Escape preserved it and Ctrl+C stopped it with the file saved')
