"""Exercise a real terminal session without a display or a provider account."""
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

binary = Path(sys.argv[1]).resolve(strict=True)


def exercise(folder, keys, rows=40, columns=132, threads=(), *, environment=None, interrupt=False):
    master, slave = pty.openpty()
    fcntl.ioctl(slave, termios.TIOCSWINSZ, struct.pack('HHHH', rows, columns, 0, 0))
    env = dict(os.environ, TASTO_HOME=folder, PBRAINCODE_HOME=folder, OMARCHYCODE_HOME=folder, TERM='xterm-256color')
    env.update(environment or {})
    job = subprocess.Popen([binary, 'tui', *map(str, threads)], stdin=slave, stdout=slave,
                           stderr=slave, env=env)
    os.close(slave)
    try:
        for send, marker, *unexpected in keys:
            if callable(send):
                send()
                continue
            if send:
                os.write(master, send)
            deadline = time.monotonic() + 6
            output = bytearray()
            while marker not in output and time.monotonic() < deadline:
                if select.select([master], [], [], 0.25)[0]:
                    output.extend(os.read(master, 8192))
            if any(value in output for value in unexpected):
                raise RuntimeError(f'Unexpected redraw for {send!r} in {output[-480:]!r}')
            if marker not in output:
                raise RuntimeError(f'Expected {marker!r} in {output[-480:]!r}')
        if interrupt:
            return  # The finally block kills our fixture without requesting a session save.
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


def queue_fixture(root):
    tool = root/'answer.py'
    tool.write_text(r"""
import hashlib
import json
import os
from pathlib import Path
import sys
import time

root = Path(__file__).parent
context = sys.stdin.read()
(root/'input').write_text(context)
text = context.rsplit('Current request:\n', 1)[-1].split('\n\nAttached files for this turn', 1)[0].strip()
files = json.loads(os.environ.get('OMARCHYCODE_ATTACHMENTS', '[]'))
def contents(file):
    path = Path(file['path'])
    if path.stat().st_size < 1024:
        return path.read_text()
    digest = hashlib.sha256()
    with path.open('rb') as source:
        for block in iter(lambda: source.read(1024*1024), b''):
            digest.update(block)
    return digest.hexdigest()

with (root/'calls').open('a') as output:
    print(json.dumps([text, [contents(f) for f in files]]), file=output)
if text in ('first', 'interrupt', 'reject'):
    print('holding '+text, flush=True)
    for _ in range(800):
        if (root/text).exists():
            break
        time.sleep(.025)
    else:
        sys.exit(4)
if text == 'reject':
    sys.exit(3)
print('finished '+text)
""")
    (root/'providers.json').write_text(json.dumps([
        dict(name=name, command=sys.executable, args=[str(tool)]) for name in ('East', 'West')
    ]))


def countdown(root):
    queue_fixture(root)
    session = root/'terminal-1.json'
    file = root/'sample.txt'
    file.write_text('private')
    attach = b'\x14'+os.fsencode(file)+b'\r'
    exercise(root, [(b'', b'East  /  1'), (attach, b'Attached sample.txt'),
                    (b'mistake\r', b'Esc undo send')], interrupt=True)
    file.unlink()
    assert session.is_file(), 'The first send was not saved during the countdown'
    draft = json.loads(session.read_bytes())['drafts']['1']
    assert draft['draft'] == 'mistake' and len(draft['files']) == 1
    exercise(root, [(b'', b'> mistake'), (lambda: time.sleep(3.2), None),
                    (b'!', b'> mistake!')])
    assert not (root/'calls').exists()
    assert json.loads(session.read_bytes())['drafts']['1']['draft'] == 'mistake!'
    print('PASS terminal interruption restored the draft and file without restarting the countdown')


def countdown_write_failure(root):
    queue_fixture(root)
    session = root/'terminal-1.json'

    def block():
        if session.exists():
            session.rename(session.with_suffix('.previous'))
        session.mkdir()

    def unblock():
        session.rmdir()
        prior = session.with_suffix('.previous')
        if prior.exists():
            prior.rename(session)

    exercise(root, [
        (b'', b'East  /  1'), (b'wrong', b'> wrong'), (block, None),
        (b'\r', b'Could not save the draft'), (unblock, None),
        (b'\r', b'Esc undo send'), (block, None),
        (b'\r', b'Could not update the session'), (unblock, None),
        (b'\r', b'Esc undo send'), (block, None),
        (b'', b'Could not update the session'), (unblock, None),
        (b'!', b'> wrong!')])
    assert not (root/'calls').exists()
    assert json.loads(session.read_bytes())['drafts']['1']['draft'] == 'wrong!'
    print('PASS terminal save failure before countdown, explicit submit and timed release kept the draft')


def rewind(root):
    queue_fixture(root)
    env = dict(os.environ, TASTO_HOME=root, PBRAINCODE_HOME=root, OMARCHYCODE_HOME=root)

    def interleave():
        subprocess.run([binary, 'send', '2', 'elsewhere'], env=env, check=True,
                       timeout=5, stdout=subprocess.DEVNULL)

    def context_matches():
        text = (root/'input').read_text()
        assert 'preserve me' in text and 'fresh request' in text, text
        assert 'interrupt' not in text and 'private' not in text, text

    exercise(root, [
        (b'', b'East  /  1'), (b'preserve me\r\r', b'assistant   finished preserve me'),
        (b'interrupt\r\r', b'holding interrupt'),
        (b'private\r', b'Queued 1/1  private'), (b'keep typing', b'> keep typing'),
        (b'\x0b', b'Stop and rewind'), (b'rewind', b'> rewind'), (b'\r', b'Rewound.'),
        (b'fresh request\r\r', b'assistant   finished fresh request'), (context_matches, None),
        (b'\x0b', b'Rewind last turn'), (b'rewind', b'> rewind'), (interleave, None),
        (b'\r', b'conversation changed'), (b'\x1b', b'East  /  2'),
    ])
    saved = json.loads((root/'terminal-1.json').read_text())['drafts']['1']
    assert saved['draft'] == 'keep typing' and 'private' in json.dumps(saved['outbox']), saved
    calls = [json.loads(line)[0] for line in (root/'calls').read_text().splitlines()]
    assert calls == ['preserve me', 'interrupt', 'fresh request', 'elsewhere'], calls
    with sqlite3.connect(root/'state.db') as db:
        assert db.execute('SELECT count(*) FROM threads').fetchone() == (2,)
    print('PASS rewind kept the draft and queue, excluded the interrupted prompt and rejected a stale selection')


def followups(root):
    queue_fixture(root)
    saved = root/'terminal-1.json'
    file = root/'sample.txt'
    file.write_text('before')
    attach = b'\x14'+os.fsencode(file)+b'\r'
    exercise(root, [
        (b'', b'East  /  1'), (b'first\r\r', b'holding first'),
        (b'accident\r', b'Queued 1/1  accident'), (b'\x1b', b'Follow-up withdrawn'),
        (b'!', b'> accident!'), (b'\x15', b'Enter queue follow-up'),
        (b'/brain help\r', b'Local commands cannot be queued'),
        (b'\x15'+attach, b'Attached sample.txt'), (b'late\r', b'Queued 1/1  +1 file  late'),
        (lambda: file.write_text('after'), None),
        (b'soon\r', b'Queued 2/2  soon'), (b'\x1b[1;5A', b'Queued 1/2  soon'),
        (b'\x1b[B', b'Queued 2/2  +1 file  late'), (b'\x1b[A', b'Queued 1/2  soon'),
        (b'\x0e', b'West  /  2'), (b'other pane', b'> other pane'),
        (lambda: (root/'first').touch(), None), (b'', b'Sending soon 1/2  soon'),
        (b'\tkeep writing', b'> keep writing'), (b'', b'finished soon'),
        (b'', b'finished late'), (b'!', b'> keep writing!'),
    ])
    state = json.loads(saved.read_text())['drafts']
    assert state['1']['draft'] == 'keep writing!' and 'outbox' not in state['1']
    assert state['2']['draft'] == 'other pane'
    calls = [json.loads(line) for line in (root/'calls').read_text().splitlines()]
    assert calls == [['first', []], ['soon', []], ['late', ['before']]], calls
    with sqlite3.connect(root/'state.db') as db:
        rows = db.execute("select thread,body from messages where role='user' order by id").fetchall()
        assert rows == [(1, 'first'), (1, 'soon'), (1, 'late')]
    print('PASS queued follow-ups, withdrawal, reordering, attachment snapshots and independent typing')


def edit_followup(root):
    queue_fixture(root)
    def finish_original():
        (root/'first').touch()
        with sqlite3.connect(root/'state.db') as db:
            for _ in range(200):
                if db.execute('SELECT status FROM threads WHERE id=1').fetchone() == ('idle',):
                    return
                time.sleep(.025)
        raise RuntimeError('The original turn did not finish with the editor open')

    file = root/'before.md'
    file.write_text('saved text')
    attach = b'\x14' + str(file).encode() + b'\r'
    exercise(root, [
        (b'', b'East  /  1'), (b'first\r\r', b'holding first'),
        (attach, b'Attached before.md'), (b'later\r', b'Queued 1/1  +1 file  later'),
        (b'my draft', b'> my draft'), (b'\x0f', b'Edit queued message'),
        (b' cancel', b'later cancel'), (b'\x1b', b'Paused 1/1  +1 file  later'),
        (b'\x0f', b'Edit queued message'), (b'\x15/brain help\r', b'Local commands cannot be queued'),
        (b'\x15changed', b'changed'), (finish_original, None),
        (b' prompt\r', b'Saved. Queue paused'), (b'!', b'> my draft!'),
    ])
    queued = json.loads((root/'terminal-1.json').read_text())['drafts']['1']
    assert queued['draft'] == 'my draft!' and len(queued['outbox']) == 1
    assert queued['outbox'][0]['prompt'] == 'changed prompt'
    file.unlink()
    exercise(root, [
        (b'', b'Paused 1/1  +1 file  changed prompt'),
        (b'\x07', b'Sending soon'), (b'', b'finished changed prompt'),
        (b'!', b'> my draft!!'),
    ])
    calls = [json.loads(line) for line in (root/'calls').read_text().splitlines()]
    assert calls == [['first', []], ['changed prompt', ['saved text']]], calls
    print('PASS queue edit, cancel, invalid command, persisted draft and original file on resume')


def paused_followups(root):
    queue_fixture(root)
    sample = root/'note.md'
    sample.write_text('staged')
    exercise(root, [
        (b'', b'East  /  1'), (b'reject\r\r', b'holding reject'),
        (b'\x14'+os.fsencode(sample)+b'\r', b'Attached note.md'),
        (b'pending\r', b'Queued 1/1  +1 file  pending'),
        (lambda: (root/'reject').touch(), None), (b'', b'Paused 1/1  +1 file  pending'),
        (b'\x07', b'Sending soon 1/1'), (b'\x1b', b'Follow-up withdrawn'),
        (b'!', b'> pending!'), (b'\r\r', b'finished pending!'),
        (b'interrupt\r\r', b'holding interrupt'),
        (b'survives\r', b'Queued 1/1  survives'), (b'\x03', b'Paused 1/1  survives'),
        (b'\x17', b'Stop or clear the pane first'),
    ])
    exercise(root, [
        (b'', b'Paused 1/1  survives'), (b'new draft', b'> new draft'),
        (b'\x1b', b'Queue paused.'), (b'\x07', b'Sending soon 1/1'),
        (b'', b'finished survives'), (b'!', b'> new draft!'),
    ])
    calls = [json.loads(line) for line in (root/'calls').read_text().splitlines()]
    assert calls == [['reject', []], ['pending!', ['staged']], ['interrupt', []], ['survives', []]], calls
    print('PASS queue paused on failure, cancel and restart, edit before dispatch, explicit resume')


def changed_destination(root):
    queue_fixture(root)
    config = root/'providers.json'

    def change():
        profiles = json.loads(config.read_text())
        profiles[0]['args'].append('changed')
        config.write_text(json.dumps(profiles))
        (root/'first').touch()

    exercise(root, [
        (b'', b'East  /  1'), (b'first\r\r', b'holding first'),
        (b'private\r', b'Queued 1/1  private'), (change, None),
        (b'', b'Queue paused. Destination changed'), (b'\x1b', b'Follow-up withdrawn'),
        (b'!', b'> private!'),
    ])
    calls = [json.loads(line) for line in (root/'calls').read_text().splitlines()]
    assert calls == [['first', []]], calls
    print('PASS changed provider held for review before queued dispatch')


def competing_client(root, *, edit=False):
    queue_fixture(root)
    env = dict(os.environ, TASTO_HOME=root, PBRAINCODE_HOME=root, OMARCHYCODE_HOME=root)

    def interleave():
        command = ['edit', '2', 'corrected'] if edit else ['send', '1', 'elsewhere']
        subprocess.run([binary, *command], env=env, check=True, timeout=5,
                       stdout=subprocess.DEVNULL)

    reason = b'Queue paused. Destination changed' if edit else b'Queue paused. Another turn was sent.'
    exercise(root, [
        (b'', b'East  /  1'), (b'first\r\r', b'holding first'),
        (b'private\r', b'Queued 1/1  private'),
        (lambda: (root/'first').touch(), None), (b'', b'Sending soon 1/1  private'),
        (interleave, None), (b'', reason),
        (b'\x1b', b'Follow-up withdrawn'), (b'!', b'> private!'),
    ])
    calls = [json.loads(line) for line in (root/'calls').read_text().splitlines()]
    if edit:
        assert calls == [['first', []]], calls
        print('PASS another client edited the reply during the countdown and no follow-up was sent')
    else:
        assert calls == [['first', []], ['elsewhere', []]], calls
        print('PASS a second client changed the thread while a follow-up was counting down')


def large_followup(root):
    queue_fixture(root)
    path = root/'snapshot.bin'
    digest = hashlib.sha256()
    with path.open('wb') as output:
        for index in range(50):
            block = bytes([index]) * (1024 * 1024)
            output.write(block)
            digest.update(block)
        output.write(b'!')

    def trim():
        with path.open('r+b') as output:
            output.truncate(50*1024*1024)

    attach = b'\x14' + os.fsencode(path) + b'\r'
    exercise(root, [
        (b'', b'East  /  1'), (b'first\r\r', b'holding first'),
        (attach, b'Files can be up to 50 MiB'), (trim, None),
        (b'\x1b', b'Enter queue follow-up'),
        (attach, b'Attached snapshot.bin'), (b'large\r', b'Queued 1/1  +1 file  large'),
        (path.unlink, None), (b'\x03', b'Paused 1/1  +1 file  large'),
    ])
    exercise(root, [
        (b'', b'Paused 1/1  +1 file  large'), (b'\x07', b'Sending soon'),
        (b'', b'finished large'),
    ])
    calls = [json.loads(line) for line in (root/'calls').read_text().splitlines()]
    assert calls == [['first', []], ['large', [digest.hexdigest()]]], calls
    print('PASS queued 50 MiB file matched after deleting its source and restarting, limit + 1 rejected')


def interrupted_grok(root):
    stub = root/'grok'
    stub.write_bytes(Path(__file__).with_name('provider-fixture.py').read_bytes())
    stub.chmod(0o700)
    env = dict(OMARCHYCODE_KEEP='off', HOME=str(root), PATH=str(root)+os.pathsep+os.environ['PATH'])
    flags = ['--prompt-file', '/dev/stdin', '--model', 'test-id', '--reasoning-effort', 'low']
    (root/'providers.json').write_text(json.dumps([dict(name='TestGrok', command='grok', args=flags)]))
    subprocess.run([binary, 'harness', 'access', 'project'], check=True, timeout=10, capture_output=True,
                   env=dict(env, OMARCHYCODE_HOME=str(root), PBRAINCODE_HOME=str(root), TASTO_HOME=str(root)))
    exercise(root, [
        (b'', b'TestGrok  /  1'),
        (b'Grok case hold\r\r', b'Waiting for the sample'),
        (b'Grok case complete\r', b'Queued 1/1  Grok case complete'),
        (lambda: (root/'release').touch(), None),
        (b'', b'Paused 1/1  Grok case complete'),
    ], environment=env)
    exercise(root, [
        (b'', b'Paused 1/1  Grok case complete'),
        (b'\x07', b'Sending soon 1/1'), (b'', b'assistant   exact reply'),
    ], environment=env)
    env.update(TASTO_HOME=root, PBRAINCODE_HOME=root, OMARCHYCODE_HOME=root)
    messages = json.loads(subprocess.check_output([binary, 'messages', '1'], env=env, timeout=10))
    assert [m['role'] for m in messages] == ['user', 'error', 'user', 'assistant'], messages
    assert 'without a final reply' in messages[1]['body'] and messages[-1]['body'] == 'exact reply'
    print('PASS incomplete Grok turn paused the queue across restart until explicit resume')


if '--countdown-only' in sys.argv[2:]:
    with tempfile.TemporaryDirectory() as folder:
        countdown(Path(folder))
    with tempfile.TemporaryDirectory() as folder:
        countdown_write_failure(Path(folder))
    sys.exit(0)


if '--grok-only' in sys.argv[2:]:
    with tempfile.TemporaryDirectory() as folder:
        interrupted_grok(Path(folder))
    sys.exit(0)


if '--queue-files' in sys.argv[2:]:
    with tempfile.TemporaryDirectory() as folder:
        large_followup(Path(folder))
    sys.exit(0)


with tempfile.TemporaryDirectory() as folder:
    Path(folder, 'providers.json').write_text('[{"name":"Echo","command":"cat"}]')
    exercise(folder, [(b'', b'Echo  /  1'), (b'\x0b', b'New agent pane'),
                      (b'new', b'> new'), (b' ', b'> new ', b'\x1b[2J', b'Commands'),
                      (b'wrong', b'No matches'), ('λ'.encode(), '> new wrongλ'.encode(), b'\x1b[2J'),
                      (b'\x7f', '> new wrong▏'.encode(), b'\x1b[2J'),
                      (b'\x15', b'New agent pane'), (b'new', b'> new'),
                      (b'\x15', b'Reuse a saved prompt'), (b'\x1b', b'Echo  /  1')])
    print('PASS command search redraw, Unicode backspace and restored results')
if '--paint-only' in sys.argv[2:]:
    sys.exit(0)

with tempfile.TemporaryDirectory() as folder:
    rewind(Path(folder))
if '--rewind-only' in sys.argv[2:]:
    sys.exit(0)


for check in (countdown, countdown_write_failure, followups, edit_followup, paused_followups, changed_destination, competing_client,
              lambda root: competing_client(root, edit=True)):
    with tempfile.TemporaryDirectory() as folder:
        check(Path(folder))
if '--queue-only' in sys.argv[2:]:
    sys.exit(0)


with tempfile.TemporaryDirectory() as folder:
    Path(folder, 'providers.json').write_text(json.dumps([{"name": "Echo", "command": "cat"}]))
    exercise(folder, [(b'', b'Echo  /  1'), (b'wrong thread\r', b'Esc undo send'),
                      (b'\x1b', b'Send undone'), (b'!', b'> wrong thread!'),
                      (b'\r', b'sending soon')])
    with sqlite3.connect(Path(folder, 'state.db')) as db:
        assert db.execute('select count(*) from messages').fetchone() == (0,)
    exercise(folder, [(b'', b'> wrong thread!'), (b'\r', b'Esc undo send'),
                      (b'!', b'> wrong thread!!'), (b'\r\r', b'assistant   wrong thread!!')])
    with sqlite3.connect(Path(folder, 'state.db')) as db:
        assert db.execute("select body from messages where role='user'").fetchall() == [('wrong thread!!',)]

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
    env = dict(os.environ, TASTO_HOME=folder, PBRAINCODE_HOME=folder, OMARCHYCODE_HOME=folder)
    subprocess.run([binary, 'edit', '4205', '-'], input=body, text=True, check=True, env=env, stdout=subprocess.DEVNULL)
    with sqlite3.connect(Path(folder, 'state.db')) as db:
        assert db.execute('select body from messages where id=4205').fetchone() == (body,)


with tempfile.TemporaryDirectory() as folder:
    root = Path(folder).resolve()
    (root / 'providers.json').write_text(json.dumps([{'name':'Echo', 'command':'cat'}]))
    env = dict(os.environ, TASTO_HOME=folder, PBRAINCODE_HOME=folder, OMARCHYCODE_HOME=folder)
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
    env = dict(os.environ, TASTO_HOME=folder, PBRAINCODE_HOME=folder, OMARCHYCODE_HOME=folder)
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

    env = dict(os.environ, TASTO_HOME=folder, PBRAINCODE_HOME=folder, OMARCHYCODE_HOME=folder)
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

with tempfile.TemporaryDirectory() as root:
    folder = Path(root, "state")
    folder.mkdir(mode=0o700)
    work = Path(root, "app")
    work.mkdir()
    target = work / "canvas.txt"
    target.write_text("before turn\n")
    Path(folder,"providers.json").write_text(json.dumps([dict(name="Writer",command="sh",
        args=["-c","cat >/dev/null; echo 'after turn' >canvas.txt; echo done"])]))
    env = dict(os.environ, TASTO_HOME=folder, PBRAINCODE_HOME=folder, OMARCHYCODE_HOME=folder)

    def invoke(*args):
        return subprocess.check_output([binary, *map(str,args)],env=env,timeout=8)

    project = json.loads(invoke("project", "Canvas", work))
    thread = json.loads(invoke("new",project,"Writer"))
    history = b'\x0bfile history\r'
    exercise(folder,[(b'',b'Writer  /  '),(history,b'Capture Off'),(b'c',b'Turn on local file history'),
                     (b'\r',b'Capture On'),(b'\x1b',b'Writer  /  ')],threads=[thread])
    invoke("send",thread,"revise")
    def verify_undo():
        assert target.read_text() == "before turn\n"
    def interleave():
        assert target.read_text() == "after turn\n"
        target.write_text("unrelated edit")
    exercise(folder,[(b'',b'Writer  /  '),(b'draft',b'> draft'),(history,b'canvas.txt'),
                     (b'a',b'All conversations'),(b'\r',b'Ctrl+U  Undo file change'),
                     (b'\x15',b'File change undone'),(verify_undo,b''),(b'\x19',b'File change redone'),
                     (interleave,b''),(b'\x15',b'This file changed again'),(b'\x1b',b'canvas.txt'),
                     (b'\x1b',b'> draft')],columns=84,rows=17,threads=[thread])
    assert target.read_text()=="unrelated edit"
    print("PASS file review, undo, redo, later edit and parked draft")

with tempfile.TemporaryDirectory() as root:
    work = Path(root, "repository")
    state = Path(root, "state")
    work.mkdir()
    state.mkdir(mode=0o700)
    subprocess.run(["git","init","-q","-b","master"],cwd=work,check=True)
    subprocess.run(["git","remote","add","origin","git@github.com:demo/repo.git"],cwd=work,check=True)
    (state / "providers.json").write_text('[{"name":"Local","command":"cat"}]')
    env = dict(os.environ, TASTO_HOME=state, PBRAINCODE_HOME=state, OMARCHYCODE_HOME=state)
    def invoke_local(*args):
        return subprocess.check_output([binary,*map(str,args)],env=env,timeout=8)
    project = json.loads(invoke_local("project","Review",work))
    thread = json.loads(invoke_local("new",project,"Local"))
    invoke_local("github",project,"save","My reviews","pulls","--sort","updated","--search","review-requested:@me")
    stub = Path(root,"gh")
    stub.write_text(f"#!{sys.executable}\n" + """
from urllib.parse import parse_qs,urlsplit
import json, sys
assert sys.argv[5]=='GET'
q=parse_qs(urlsplit(sys.argv[6]).query)
assert q['q']==['repo:demo/repo is:pr is:open review-requested:@me']
assert q['sort']==['updated']
print(json.dumps(dict(total_count=1,incomplete_results=False,items=[
    dict(repo='https://api.github.com/repos/demo/repo',pr=True,entry=dict(number=41,title='Review changes',detail='Open'))
])))
""")
    stub.chmod(0o700)
    original = os.environ["PATH"]
    try:
        os.environ["PATH"] = root + os.pathsep + original
        exercise(state,[(b'',b'Local  /  '),(b'/github views\r',b'My reviews'),
                        (b'/github view 1\r',b'Review changes'),
                        (b'/github issues --search repo:wrong/repo\r',b'Unsupported GitHub filter')],
                 threads=[thread],columns=115,rows=27)
    finally:
        os.environ["PATH"] = original
    assert json.loads(invoke_local("messages",thread))==[]
    print("PASS saved views and invalid scopes stay out of the agent conversation")
