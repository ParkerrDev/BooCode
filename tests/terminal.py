"""Exercise a real terminal session without a display or a provider account."""
import errno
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


def exercise(folder, keys, rows=40, columns=132, threads=()):
    master, slave = pty.openpty()
    fcntl.ioctl(slave, termios.TIOCSWINSZ, struct.pack('HHHH', rows, columns, 0, 0))
    env = dict(os.environ, PBRAINCODE_HOME=folder, OMARCHYCODE_HOME=folder, TERM='xterm-256color')
    job = subprocess.Popen([binary, 'tui', *map(str, threads)], stdin=slave, stdout=slave,
                           stderr=slave, env=env)
    os.close(slave)
    try:
        for send, marker in keys:
            if callable(send):
                send()
                continue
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
        deadline = time.monotonic() + 3
        while job.poll() is None and time.monotonic() < deadline:
            if select.select([master], [], [], 0.1)[0]:
                try:
                    if not os.read(master, 8192):
                        break
                except OSError as error:
                    if error.errno != errno.EIO:
                        raise
                    break
        if job.wait(timeout=max(0, deadline - time.monotonic())):
            raise RuntimeError("terminal failed")
    finally:
        job.kill()
        job.wait()
        os.close(master)


with tempfile.TemporaryDirectory() as folder:
    config = [{"name":name,"command":"cat"} for name in ('Aster','Birch','Cedar','Dune')]
    Path(folder,'providers.json').write_text(json.dumps(config))
    exercise(folder, [(b'',b'Aster  /  1'), (b'/github help\r', b'/github pr 123'), (b'/github pr 0\r',b'Invalid GitHub number'),
                      (b'/brain help\r',b'Local project only'),
                      (b'/brain run private\r',b'Nothing was sent'), (b'hello\r',b'assistant   hello'),
                      (b'\x0e',b'Birch  /  2'), (b'\x02%',b'Cedar  /  3'), (b'\x04',b'Dune  /  4'),
                      (b'\x1b[<0;78;4m\x1a', b'Birch  /  2'),
                      (b'\x1b[200~paste\nsecond\x1b[201~\r',b'assistant   paste')])
    session = Path(folder, 'terminal-1.json')
    saved = json.loads(session.read_text())
    assert saved['focus'] == 2 and saved['zoom']
    exercise(folder, [(b'',b'Birch  /  2'), (b'\x1a',b'Dune  /  4'),
                      (b'\x02\x1b[C',b'Columns 55%'),(b'unsent',b'> unsent')])
    saved = json.loads(session.read_text())
    assert saved['focus'] == 2 and saved['columns'] == 55 and not saved['zoom']
    exercise(folder, [(b'',b'> unsent'),(b'\x02' + b'1',b'Aster  /  1'),
                      (b'\x05',b'Edit message'), (b'\r',b'Edit assistant message'),
                      (b'\x15revised\r',b'assistant   revised'),
                      (b'\x05\r',b'Edit assistant message'),
                      (b'\x15private draft',b'private draft'),
                      (b'\x12',b'Version 1 of 1 in history'),
                      (b'\x1b',b'private draft'), (b'\x1b',b'assistant   revised'),
                      (b'\x05',b'Edit message'), (b'\x15',b'assistant   hello'),
                      (b'\x05You\r',b'Edit user message'),
                      (b'\x15amended\r',b'user   amended'),
                      (b'\x10hel\r',b'> hello'),
                      (b'\x0bzoom\r!',b'> hello!'), (b'\x7f','> hello▏'.encode())])
    saved = json.loads(session.read_text())
    assert saved['focus'] == 1 and saved['zoom']
    assert saved['drafts']['1']['draft'] == 'hello'
    assert saved['drafts']['2']['draft'] == 'unsent'

    def block_save():
        session.rename(session.with_suffix('.previous'))
        session.mkdir()

    def restore_file():
        session.rmdir()
        session.with_suffix('.previous').rename(session)

    exercise(folder, [(b'',b'> hello'),(b'\x1a',b'> hello'),(b'\t',b'> unsent'),
                      (b' retry',b'> unsent retry'), (block_save,None),
                      (b'\x11',b'Session not saved'), (restore_file,None)], rows=10, columns=80)
    saved = json.loads(session.read_text())
    assert saved['focus'] == 2 and not saved['zoom']
    assert saved['drafts']['2']['draft'] == 'unsent retry'
    exercise(folder, [(b'', b'> unsent retry'), (b'\x024discard', b'> discard'),
                      (block_save, None), (b'\x11', b'Session not saved'), (restore_file, None),
                      (b'\x03\x17\x022', '> unsent retry▏'.encode())])
    saved = json.loads(session.read_text())
    assert saved['order'] == [1, 2, 3] and '4' not in saved['drafts']
    db=sqlite3.connect(Path(folder,'state.db'))
    assert db.execute('select thread,body from messages where role="user" order by id').fetchall()==[(1,'amended'),(2,'paste\nsecond')]
    db.close()
    with sqlite3.connect(Path(folder, 'state.db')) as db:
        db.create_function('reusable', 1, lambda body: 1)
        db.executemany("insert into messages(thread,role,body) values(1,'user',?)",
                       ((f'recent topic {i}',) for i in range(4200)))
    exercise(folder, [(b'',b'> unsent retry'), (b'\x02' + b'1',b'> hello'),
                      (b'\x05amended\r', b'Edit user message'),
                      (b'\x15older revision\r', b'> hello'),
                      (b'\x10amended\r', b'> helloamended')])
    with sqlite3.connect(Path(folder, 'state.db')) as db:
        assert db.execute('select body from messages where id=1').fetchone() == ('older revision',)
        assert db.execute("select count(*) from messages").fetchone() == (4204,)

        db.create_function('reusable', 1, lambda body: 1)
        db.executemany("insert into messages(thread,role,body) values(1,'assistant',?)",
                       ((f'shared {i:03d}',) for i in range(501)))
    exercise(folder, [(b'', b'> helloamended'), (b'\x05shared', b'shared 500'),
                      (b'\x1b[6~', b'shared 250'), (b'\x1b[6~', b'shared 000'),
                      (b'\x1b[5~', b'shared 250'), (b' 500', b'shared 500'),
                      (b'\x7f\x7f\x7f\x7f\x1b[6~\x1b[6~\r', b'Edit assistant message'),
                      (b' update\r', b'> helloamended')])
    with sqlite3.connect(Path(folder, 'state.db')) as db:
        assert db.execute('select id from messages where body="shared 000 update"').fetchall() == [(4205,)]
    exercise(folder, [(b'', b'> helloamended'), (b'\x05shared\x1b[6~\x1b[6~', b'shared 000 update'),
                      (b'\x15', b'> helloamended')])
    with sqlite3.connect(Path(folder, 'state.db')) as db:
        assert db.execute('select body from messages where id=4205').fetchone() == ('shared 000',)
        assert db.execute("select count(*) from messages").fetchone() == (4705,)
    body = 'λ' * 1048576
    env = dict(os.environ, PBRAINCODE_HOME=folder, OMARCHYCODE_HOME=folder)
    subprocess.run([binary, 'edit', '4205', '-'], input=body, text=True, check=True, env=env, stdout=subprocess.DEVNULL)
    with sqlite3.connect(Path(folder, 'state.db')) as db:
        assert db.execute('select body from messages where id=4205').fetchone() == (body,)


with tempfile.TemporaryDirectory() as folder:
    root = Path(folder).resolve()
    (root / 'providers.json').write_text(json.dumps([{'name':'Echo', 'command':'cat'}]))
    env = dict(os.environ, PBRAINCODE_HOME=folder, OMARCHYCODE_HOME=folder)
    other = root / 'secondary-checkout'
    other.mkdir()
    subprocess.run([binary, 'root', '1', other], check=True, env=env, stdout=subprocess.DEVNULL)
    exercise(folder, [(b'',b'Echo  /  1'), (b'draft', b'> draft'),
                      (b'\x0bfolder\r',b'Working folder'),
                      (b'secondary-checkout\r',b'> draft')])
    assert json.loads(subprocess.check_output([binary, 'folder', '1'], env=env)) == str(other)
    exercise(folder, [(b'',b'> draft'), (b'\x0bfolder\r', b'Working folder'),
                      (b'All project\r', b'> draft')])
    assert json.loads(subprocess.check_output([binary, 'folder', '1'], env=env)) is None

with tempfile.TemporaryDirectory() as folder:
    env = dict(os.environ, PBRAINCODE_HOME=folder, OMARCHYCODE_HOME=folder)
    subprocess.run([binary, 'new', '1', 'Codex'], check=True, env=env, stdout=subprocess.DEVNULL)
    with sqlite3.connect(Path(folder, 'state.db')) as db:
        db.create_function('reusable', 1, lambda body: 1)
        db.executemany("insert into messages(thread,role,body) values(1,'assistant',?)",
                       ((f'entry {i:03d}',) for i in range(1, 301)))
    older, newer = b'\x02\x1b[5~', b'\x02\x1b[6~'
    exercise(folder, [(b'', b'entry 300'), (b'private', b'> private'),
                      (older, b'entry 172'), (b'\x1b[H', b'entry 045'),
                      (older, b'entry 044'), (newer, b'entry 045')], rows=12)
    exercise(folder, [(b'', b'entry 045'), (b'!', b'> private!'), (newer, b'entry 173'),
                      (b'\x1b[F', b'entry 300')], rows=12, columns=78)
    saved = json.loads(Path(folder,'terminal-1.json').read_text())
    assert saved['drafts']['1']['before'] is None
    assert saved['drafts']['1']['draft'] == 'private!'

with tempfile.TemporaryDirectory() as folder:
    report = Path(folder, 'limits.json')
    Path(folder, 'providers.json').write_text(json.dumps([
        {'name':'Office','command':'cat','usage_file':str(report),'usage_account':'work'},
        {'name':'Local','command':'/bin/cat'}
    ]))

    def publish_limit():
        report.write_text(json.dumps({'accounts':[{'id':'work', 'resetCredits':{'available':7},
            'limits':[{'label':'Window '+str(i),'percent':.6,'resetsAt':'2099-03-01T12:30:00Z'}
                      for i in range(8)]}]}))

    publish_limit()
    exercise(folder, [(b'',b'Office  /  1'), (b'draft',b'> draft'),(b'\x0c',b'Window 0 60% used, 40% left'),
        (b'\x1b[6~',b'Free resets: 7'), (b'\x1b[F',b'Window 7 2099-03-01T12:30:00Z'),
        (lambda: report.write_text('{"accounts":[{"id":"work","offline":true}]}'),None),
        (b'',b'Offline'), (publish_limit,None),(b'r',b'Window 0 60% used'),
        (b'\x1b', b'> draft'),(b'\x0blimits\r',b'Provider limits'),(b'\x1b',b'> draft')],
        columns=47,rows=10)


with tempfile.TemporaryDirectory() as folder:
    root = Path(folder)
    session = root / 'terminal-1.json'
    (root / 'providers.json').write_text(json.dumps([{'name': 'Echo', 'command': 'cat'}]))
    exercise(folder, [(b'', b'Echo  /  1'), (b'\x0eparked', b'> parked')])
    with sqlite3.connect(root / 'state.db') as db:
        db.create_function('reusable', 1, lambda body: 1)
        db.execute("insert into messages(thread,role,body) values(2,'assistant',?)",
                   ('x' * (2 * 1024 * 1024 + 1),))
    exercise(folder, [(b'', b'Echo  /  1'), (b'\x0bconversation\r', b'Echo  /  2'),
                      (b'\r', b'Single message exceeds the page limit'),
                      (b'\x1b', b'Echo  /  1')], threads=(1,))
    with sqlite3.connect(root / 'state.db') as db:
        db.execute('delete from messages where thread=2')
    exercise(folder, [(b'', b'> parked'), (b'\x0b', b'Resize to 10x5'),
                      (b'new\r\r\x1b', b'> parked')], threads=(2,), rows=4, columns=40)
    exercise(folder, [(b'', b'Resize to 8x4'), (b'\x03hidden', b'Resize to 8x4')],
             rows=3, columns=40)
    assert json.loads(session.read_text())['drafts']['2']['draft'] == 'parked'

    env = dict(os.environ, PBRAINCODE_HOME=folder, OMARCHYCODE_HOME=folder)
    failed = subprocess.run([binary, 'tui', '1'], env=env, stdin=subprocess.DEVNULL,
                            capture_output=True, start_new_session=True, timeout=4)
    assert failed.returncode != 0
    with sqlite3.connect(root / 'state.db') as db:
        assert db.execute('select thread from panes').fetchall() == [(2,)]
        db.executemany("insert into threads(project,provider,title) values(1,'Echo',?)",
                       ((f'newer {i}',) for i in range(4096)))
        db.execute('update panes set thread=1')

    def update_older_thread():
        with sqlite3.connect(root / 'state.db') as db:
            db.create_function('reusable', 1, lambda body: 1)
            db.execute("insert into messages(thread,role,body) values(2,'assistant','refreshed')")

    saved = json.loads(session.read_text())
    saved['order'].insert(0, 999999)
    saved['drafts']['999999'] = {'draft': 'unavailable'}
    session.write_text(json.dumps(saved))
    exercise(folder, [(b'', b'Cannot restore thread 999999'), (b'!', b'> parked!'),
                      (update_older_thread, None), (b'\x12', b'assistant   refreshed')])
    saved = json.loads(session.read_text())
    assert saved['drafts']['999999']['draft'] == 'unavailable'
    with sqlite3.connect(root / 'state.db') as db:
        assert db.execute('select thread from panes').fetchall() == [(1,)]

    recovered = 'a' * (128 * 1024) + '\nsecond prompt'
    saved['drafts']['2']['draft'] = recovered
    session.write_text(json.dumps(saved))
    exercise(folder, [(b'', b'> second prompt'), (b'\r', b'Shorten the recovered draft')])
    assert json.loads(session.read_text())['drafts']['2']['draft'] == recovered
    with sqlite3.connect(root / 'state.db') as db:
        assert db.execute("select count(*) from messages where role='user'").fetchone() == (0,)

with tempfile.TemporaryDirectory() as folder:
    Path(folder, 'providers.json').write_text('[{"name":"Echo","command":"cat"}]')
    exercise(folder, [(b'', b'Echo  /  1'), (b'initial\r', b'assistant   initial'),
                      (b'\x05\r', b'Edit assistant message'),
                      (b'\x15alternative\x02', b'assistant   alternative'),
                      (b'\x05\x15', b'Echo  /  2'), (b'\x05\x19', b'assistant   alternative'),
                      (b'\x05You\r', b'Edit user message'),
                      (b'\x15replay\x13', b'assistant   replay'),
                      (b'\x0bbranches\r', b'resend from #2'),
                      (b'\r', b'Echo  /  1')])
    assert json.loads(Path(folder, 'terminal-1.json').read_text())['focus'] == 1
    with sqlite3.connect(Path(folder,'state.db')) as db:
        replies = db.execute("SELECT thread,body FROM messages WHERE role='assistant' ORDER BY id").fetchall()
        assert replies == [(1,'initial'),(2,'alternative'),(3,'replay')], replies
