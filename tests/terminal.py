"""Exercise a real terminal session without a display or a provider account."""
import fcntl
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

binary = Path(sys.argv[1]).resolve(strict=True)


def exercise(folder, keys):
    master, slave = pty.openpty()
    fcntl.ioctl(slave, termios.TIOCSWINSZ, struct.pack('HHHH', 40, 132, 0, 0))
    env = dict(os.environ, OMARCHYCODE_HOME=folder, TERM='xterm-256color')
    job = subprocess.Popen([binary, 'tui'], stdin=slave, stdout=slave, stderr=slave, env=env)
    os.close(slave)
    try:
        for send, marker in keys:
            if send:
                os.write(master, send)
            deadline = time.monotonic() + 4
            output = bytearray()
            while marker not in output and time.monotonic() < deadline:
                if select.select([master], [], [], 0.25)[0]:
                    output.extend(os.read(master, 8192))
            if marker not in output:
                raise RuntimeError(f'Expected {marker!r} in {output[-480:]!r}')
        os.write(master, b'\x11')
        if job.wait(timeout=3):
            raise RuntimeError("terminal failed")
    finally:
        job.kill()
        job.wait()
        os.close(master)


with tempfile.TemporaryDirectory() as folder:
    config = [{"name":name,"command":"cat"} for name in ('Aster','Birch','Cedar','Dune')]
    Path(folder,'providers.json').write_text(json.dumps(config))
    exercise(folder, [(b'',b'Aster  /  1'), (b'hello\r',b'assistant   hello'),
                      (b'\x0e',b'Birch  /  2'), (b'\x02%',b'Cedar  /  3'), (b'\x04',b'Dune  /  4'),
                      (b'\x1b[<0;78;4m', b'^B panes'), (b'\x1a',b'Birch  /  2'),
                      (b'\x1b[200~paste\nsecond\x1b[201~\r',b'assistant   paste')])
    exercise(folder, [(b'',b'Dune  /  4'),(b'\x02' + b'2\x1a',b'assistant   paste')])
    db=sqlite3.connect(Path(folder,'state.db'))
    assert db.execute('select thread,body from messages where role="user" order by id').fetchall()==[(1,'hello'),(2,'paste\nsecond')]
    db.close()
