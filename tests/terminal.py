"""Exercise a real terminal session without a display or a provider account.

The program draws only what changed, so its bytes go through a small terminal
here and the checks read the words that a person would see."""
import base64
import errno
import fcntl
import hashlib
import json
import os
from pathlib import Path
import pty
import re
import select
import signal
import sqlite3
import struct
import subprocess
import sys
import tempfile
import termios
import time
import unicodedata

# Other checks use the screen and the session below without these two.
binary = Path(sys.argv[1]).resolve(strict=True) if __name__ == '__main__' else None
COMMAND = [binary, 'tui']
ENTER, ESC, TAB, BACK = b'\r', b'\x1b', b'\t', b'\x7f'
MODES = ('?1049', '?1000', '?1002', '?1003', '?1006', '?2004', '?1004')


def ctrl(letter):
    return bytes([ord(letter) & 31])


def alt(letter):
    return ESC + letter.encode()


class Screen:
    """What the bytes of the program put on a terminal."""
    SEQUENCE = re.compile(
        rb'\x1b\[([?><=]?)([0-9;]*) ?([A-Za-z~])|\x1b\](.*?)(?:\x07|\x1b\\)|\x1b[=>78]', re.S)

    def __init__(self, rows, columns):
        self.rows, self.columns = rows, columns
        self.cells = [[' ']*columns for _ in range(rows)]
        self.x = self.y = 0
        self.rest = b''
        self.modes = {}
        self.seen = set()
        self.copied = []
        # What it is asked, and grounds that hide the terminal's own.
        self.answers = []
        self.grounds = set()
        # Output before this was thrown away, perhaps in the middle of a character.
        self.cut = False

    def feed(self, data):
        if self.cut and data:
            data = data.lstrip(bytes(range(0x80, 0xc0)))
            self.cut = False
        data = self.rest + data
        at = 0
        while at < len(data):
            if data[at] == 27:
                found = self.SEQUENCE.match(data, at)
                if not found:
                    if len(data)-at > 65536:
                        raise RuntimeError(f'Unknown sequence {data[at:at+40]!r}')
                    break
                self.sequence(found)
                at = found.end()
                continue
            end = data.find(b'\x1b', at)
            end = len(data) if end < 0 else end
            piece = data[at:end]
            try:
                words = piece.decode()
            except UnicodeDecodeError as error:
                if end < len(data) or len(piece)-error.start > 3:
                    raise
                words = piece[:error.start].decode()
                self.write(words)
                at += error.start
                break
            self.write(words)
            at = end
        self.rest = data[at:]

    def sequence(self, found):
        private, numbers, name, command = found.groups()
        if command is not None:
            if command.startswith(b'52;c;'):
                self.copied.append(command[5:])
            elif command == b'11;?':
                self.answers.append(b'\x1b]11;rgb:1a1a/1b1b/2626\x1b\\')
        elif name == b'c':
            self.answers.append(b'\x1b[?62;22c')
        elif name == b'm':
            self.grounds.update(re.findall(rb'48;2;[0-9]+;[0-9]+;[0-9]+|48;5;[0-9]+', numbers))
        elif name in (b'h', b'l'):
            for mode in numbers.split(b';'):
                key = (private+mode).decode()
                self.modes[key] = name == b'h'
                if name == b'h':
                    self.seen.add(key)
        elif name == b'H':
            y, x = ([int(n or 1) for n in numbers.split(b';')] + [1, 1])[:2]
            self.y, self.x = y-1, x-1
        elif name == b'J':
            self.cells = [[' ']*self.columns for _ in range(self.rows)]
        elif name not in (b'u', b'q'):
            raise RuntimeError(f'Unexpected sequence {found.group()!r}')

    def write(self, words):
        for letter in words:
            if letter == '\x07' or unicodedata.combining(letter):
                continue
            if not (0 <= self.y < self.rows and 0 <= self.x < self.columns):
                raise RuntimeError(f'{letter!r} is written outside the screen')
            self.cells[self.y][self.x] = letter
            wide = unicodedata.east_asian_width(letter) in 'WF'
            if wide and self.x+1 < self.columns:
                self.cells[self.y][self.x+1] = ''
            self.x += 2 if wide else 1

    def text(self):
        return '\n'.join(''.join(row).rstrip() for row in self.cells)

    def cursor(self):
        """The row up to the cursor and what is under it, or None when hidden."""
        if not self.modes.get('?25'):
            return None
        row = self.cells[self.y]
        return ''.join(row[:self.x]), row[self.x]

    def holds(self, marker):
        return marker(self) if callable(marker) else marker in self.text()


class Session:
    """The program in a terminal of its own."""

    def __init__(self, folder, rows=40, columns=132, args=(), environment=None, cwd=None, command=None):
        self.master, slave = pty.openpty()
        self.screen = Screen(rows, columns)
        fcntl.ioctl(slave, termios.TIOCSWINSZ, struct.pack('HHHH', rows, columns, 0, 0))
        self.before = termios.tcgetattr(slave)
        env = dict(environ(folder), TERM='xterm-256color')
        env.update(environment or {})
        self.job = subprocess.Popen([*(command or COMMAND), *map(str, args)], stdin=slave,
                                    stdout=slave, stderr=slave, env=env, cwd=cwd)
        self.slave = slave

    def resize(self, rows, columns):
        before, self.screen = self.screen, Screen(rows, columns)
        # A new size leaves the modes of the terminal as they are.
        self.screen.modes, self.screen.seen = before.modes, before.seen
        fcntl.ioctl(self.master, termios.TIOCSWINSZ, struct.pack('HHHH', rows, columns, 0, 0))
        self.job.send_signal(signal.SIGWINCH)

    def read(self, wait):
        """True when it wrote something."""
        if not select.select([self.master], [], [], wait)[0]:
            return False
        try:
            data = os.read(self.master, 65536)
        except OSError as error:
            if error.errno != errno.EIO:
                raise
            return False
        self.screen.feed(data)
        while self.screen.answers:
            self.send(self.screen.answers.pop(0))
        return bool(data)

    def send(self, data):
        os.write(self.master, data)

    def sees(self, marker, wait=8):
        deadline = time.monotonic()+wait
        while not self.screen.holds(marker):
            if time.monotonic() > deadline:
                raise RuntimeError(f'Expected {marker!r} on the screen:\n{self.screen.text()}')
            self.read(.05)

    def quit(self, wait=6):
        self.send(ctrl('q'))
        self.ended(wait)

    def ended(self, wait=6):
        deadline = time.monotonic()+wait
        while self.job.poll() is None and time.monotonic() < deadline:
            self.read(.05)
        if self.job.wait(timeout=max(.1, deadline-time.monotonic())):
            raise RuntimeError(f'terminal failed\n{self.screen.text()}')
        while self.read(0):
            pass

    def restored(self):
        for mode in MODES:
            assert mode in self.screen.seen and self.screen.modes[mode] is False, mode
        assert self.screen.modes['?25'] is True, 'the cursor is hidden'
        assert termios.tcgetattr(self.slave)[:4] == self.before[:4], 'raw mode was left on'

    def close(self):
        self.job.kill()
        self.job.wait()
        os.close(self.master)
        os.close(self.slave)


def exercise(folder, steps, rows=40, columns=132, threads=(), *, environment=None, interrupt=False, cwd=None):
    """Each step sends keys, or does something, and then waits for words."""
    session = Session(folder, rows, columns, threads, environment, cwd)
    try:
        for send, marker in steps:
            if callable(send):
                send()
            elif send:
                session.send(send)
            if marker is not None:
                session.sees(marker)
        if interrupt:
            return  # It is killed below, without being asked to save.
        session.quit()
        session.restored()
    finally:
        session.close()


def gone(words):
    return lambda screen: words not in screen.text()


def both(*words):
    return lambda screen: all(word in screen.text() for word in words)


def box(words):
    """The message box holds this, up to its end."""
    pattern = re.compile(re.escape('│ '+words)+r'\s*│')
    return lambda screen: bool(pattern.search(screen.text()))


def unsent(root, thread):
    """What the thread has unsent, where the desktop app finds it too."""
    file = Path(root)/'seats'/f'thread-{thread}.json'
    return json.loads(file.read_text()) if file.exists() else dict(draft='', files=[], queue=[])


def environ(root):
    """Everything is in this folder. With the person's own HOME, the panel would
    read how much of their accounts is used."""
    root = str(root)
    return dict(os.environ, HOME=root, TASTO_HOME=root, PBRAINCODE_HOME=root, OMARCHYCODE_HOME=root)


def asked(root):
    file = Path(root)/'calls'
    return [json.loads(line) for line in file.read_text().splitlines()] if file.exists() else []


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


def queued(words, count=1, state='Queued'):
    """The first waiting message and how many there are."""
    return lambda screen: bool(re.search(
        rf'{state}\s+{re.escape(words)}', screen.text())) and screen.text().count(state) >= count


READY = 'Ask anything'
EDIT_FIRST = alt('q')


def write_failure(root):
    queue_fixture(root)
    seat = root/'seats'/'thread-1.json'

    def block():
        seat.unlink(missing_ok=True)
        seat.mkdir()

    exercise(root, [
        (b'', READY), (b'wrong', box('wrong')), (block, None),
        (ENTER, 'Not sent. Could not save the draft'), (b'', box('wrong')),
        (seat.rmdir, None), (b'!', box('wrong!'))])
    assert not (root/'calls').exists()
    assert unsent(root, 1)['draft'] == 'wrong!'
    print('PASS terminal save failure sent nothing and kept the draft')


def send_now(root):
    queue_fixture(root)
    exercise(root, [
        (b'', READY), (b'first\r', 'holding first'),
        (b'later\r', queued('later')), (b'urgent', box('urgent')),
        (alt('g'), 'finished urgent'), (b'', 'finished later'), (lambda: time.sleep(.3), None),
        (b'idle', box('idle')), (alt('g'), 'finished idle'),
    ])
    calls = [text for text, _ in asked(root)]
    assert calls == ['first', 'urgent', 'later', 'idle'], calls
    print('PASS alt+g stopped the reply, sent the draft first and the queue after it')


PALETTE = 'Search threads and commands'


def rewind(root):
    queue_fixture(root)

    def interleave():
        subprocess.run([binary, 'send', '2', 'elsewhere'], env=environ(root), check=True,
                       timeout=5, stdout=subprocess.DEVNULL)

    def context_matches():
        text = (root/'input').read_text()
        assert 'preserve me' in text and 'fresh request' in text, text
        assert 'interrupt' not in text and 'private' not in text, text

    back = 'Take the last turn back'
    exercise(root, [
        (b'', READY), (b'preserve me\r', 'finished preserve me'), (b'', gone('Working')),
        (b'interrupt\r', 'holding interrupt'),
        (b'private\r', queued('private')), (b'keep typing', box('keep typing')),
        (ctrl('k'), PALETTE), (b'last turn back', gone('New thread')), (b'', back),
        (ENTER, 'Went back in a new thread'), (b'', gone('holding interrupt')),
        (b'fresh request\r', 'finished fresh request'), (b'', gone('Working')),
        (context_matches, None),
        (ctrl('k'), PALETTE), (b'last turn back', back), (interleave, 'finished elsewhere'),
        (b'', gone('Working')), (ENTER, 'conversation changed'),
    ])
    saved = unsent(root, 1)
    assert saved['draft'] == 'keep typing', saved
    assert [item['prompt'] for item in saved['queue']] == ['private'], saved
    calls = [text for text, _ in asked(root)]
    assert calls == ['preserve me', 'interrupt', 'fresh request', 'elsewhere'], calls
    with sqlite3.connect(root/'state.db') as db:
        assert db.execute('SELECT count(*) FROM threads').fetchone() == (2,)
    print('PASS rewind kept the draft and queue, excluded the interrupted prompt and rejected a stale selection')


def attaching(file):
    """Ctrl+T and the path of a file."""
    return [(ctrl('t'), 'Attach'), (os.fsencode(file), None), (ENTER, f'Attached {file.name}')]


def followups(root):
    queue_fixture(root)
    file = root/'sample.txt'
    file.write_text('before')
    exercise(root, [
        (b'', READY), (b'first\r', 'holding first'),
        (b'accident\r', queued('accident')),
        # An empty box takes the waiting message back.
        (alt('q'), 'accident'), (ENTER, box('accident')), (b'', gone('Queued')),
        (b'!', box('accident!')), (ctrl('u'), 'it waits for this turn'),
        (b'/brain help', None), (ENTER, box('/brain help')), (ENTER, 'Local commands cannot be queued'),
        (ctrl('u'), 'it waits for this turn'), *attaching(file),
        (b'late\r', queued('late (1 file)')),
        (lambda: file.write_text('after'), None),
        (b'soon\r', queued('soon')),
        # It goes one place up in the list, and back, and up again.
        (alt('q'), 'soon'), (b'\x1b[B', None),
        (b'\x1b[1;5A', lambda s: order(s, 'soon', 'late')),
        (b'\x1b[1;5B', lambda s: order(s, 'late', 'soon')),
        (b'\x1b[1;5A', lambda s: order(s, 'soon', 'late')), (ESC, gone('enter edit')),
        (ctrl('\\'), 'West'), (b'west\r', READY), (b'other pane', box('other pane')),
        (alt('1'), None), (b'keep writing', box('keep writing')),
        (lambda: (root/'first').touch(), None), (b'', 'finished soon'),
        (b'', 'finished late'), (b'!', box('keep writing!')),
    ], columns=190)
    assert unsent(root, 1)['draft'] == 'keep writing!' and not unsent(root, 1)['queue']
    assert unsent(root, 2)['draft'] == 'other pane'
    assert asked(root) == [['first', []], ['soon', []], ['late', ['before']]], asked(root)
    with sqlite3.connect(root/'state.db') as db:
        rows = db.execute("select thread,body from messages where role='user' order by id").fetchall()
        assert rows == [(1, 'first'), (1, 'soon'), (1, 'late')]
    print('PASS queued follow-ups, withdrawal, reordering, attachment snapshots and independent typing')


def order(screen, first, second):
    """Both are in the open list of waiting messages, in this order."""
    lines = [line for line in screen.text().splitlines() if re.search(r'│.*\s\d\s+│', line)]
    found = [next((n for n, line in enumerate(lines) if word in line), None)
             for word in (first, second)]
    return None not in found and found[0] < found[1]


def finish_first(root):
    (root/'first').touch()
    with sqlite3.connect(root/'state.db') as db:
        for _ in range(200):
            if db.execute('SELECT status FROM threads WHERE id=1').fetchone() == ('idle',):
                return
            time.sleep(.025)
    raise RuntimeError('The first turn did not finish')


def edit_followup(root):
    queue_fixture(root)
    file = root/'before.md'
    file.write_text('saved text')
    paused = queued('later (1 file)', state='Paused')
    exercise(root, [
        (b'', READY), (b'first\r', 'holding first'),
        *attaching(file), (b'later\r', queued('later (1 file)')),
        # A box with words in it stays, and the message is changed in its place.
        (b'my draft', box('my draft')), (alt('q'), 'enter edit'), (ENTER, box('later')),
        (b' cancel', box('later cancel')), (ESC, box('my draft')), (b'', paused),
        (alt('q'), 'enter edit'), (ENTER, box('later')),
        (ctrl('u')+b'/brain help', None), (ENTER, box('/brain help')),
        (ENTER, 'Local commands cannot be queued'),
        (ctrl('u')+b'changed', box('changed')), (lambda: finish_first(root), None),
        (b' prompt\r', 'Saved. Queue paused'), (b'!', box('my draft!')),
    ])
    saved = unsent(root, 1)
    assert saved['draft'] == 'my draft!' and len(saved['queue']) == 1
    assert saved['queue'][0]['prompt'] == 'changed prompt'
    file.unlink()
    exercise(root, [
        (b'', queued('changed prompt (1 file)', state='Paused')),
        (alt('h'), 'finished changed prompt'), (b'!', box('my draft!!')),
    ])
    assert asked(root) == [['first', []], ['changed prompt', ['saved text']]], asked(root)
    print('PASS queue edit, cancel, invalid command, persisted draft and original file on resume')


def paused_followups(root):
    queue_fixture(root)
    sample = root/'note.md'
    sample.write_text('staged')
    exercise(root, [
        (b'', READY), (b'reject\r', 'holding reject'), *attaching(sample),
        (b'pending\r', queued('pending (1 file)')),
        (lambda: (root/'reject').touch(), queued('pending (1 file)', state='Paused')),
        (alt('q'), 'enter edit'), (ENTER, box('pending')),
        (b'!', box('pending!')), (ENTER, 'finished pending!'), (b'', gone('Working')),
        (b'interrupt\r', 'holding interrupt'),
        (b'survives\r', queued('survives')), (ctrl('c'), queued('survives', state='Paused')),
    ])
    exercise(root, [
        (b'', queued('survives', state='Paused')), (b'new draft', box('new draft')),
        (lambda: time.sleep(.5), queued('survives', state='Paused')),
        (alt('h'), 'finished survives'), (b'!', box('new draft!')),
    ])
    assert asked(root) == [['reject', []], ['pending!', ['staged']], ['interrupt', []],
                           ['survives', []]], asked(root)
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
        (b'', READY), (b'first\r', 'holding first'),
        (b'private\r', queued('private')), (change, None),
        (b'', 'Queue paused. Destination changed'), (alt('q'), 'enter edit'),
        (ENTER, box('private')), (b'!', box('private!')),
    ])
    assert asked(root) == [['first', []]], asked(root)
    print('PASS changed provider held for review before queued dispatch')


def competing_client(root, *, edit=False):
    queue_fixture(root)

    def interleave():
        command = ['edit', '2', 'corrected'] if edit else ['send', '1', 'elsewhere']
        subprocess.run([binary, *command], env=environ(root), check=True, timeout=5,
                       stdout=subprocess.DEVNULL)

    reason = 'Queue paused. Destination changed' if edit else 'Queue paused. Another turn was sent.'
    exercise(root, [
        (b'', READY), (b'first\r', 'holding first'),
        (b'private\r', queued('private')),
        (alt('h'), queued('private', state='Paused')), (lambda: finish_first(root), None),
        (b'', gone('Working')),
        (interleave, 'corrected' if edit else 'finished elsewhere'), (alt('h'), reason),
        (alt('q'), 'enter edit'), (ENTER, box('private')), (b'!', box('private!')),
    ])
    if edit:
        assert asked(root) == [['first', []]], asked(root)
        print('PASS another client edited the reply and no follow-up was sent')
    else:
        assert asked(root) == [['first', []], ['elsewhere', []]], asked(root)
        print('PASS a second client changed the thread before a follow-up was resumed')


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

    exercise(root, [
        (b'', READY), (b'first\r', 'holding first'),
        (ctrl('t'), 'Attach'), (os.fsencode(path), None), (ENTER, 'Files can be up to 50 MiB'),
        (trim, None), *attaching(path), (b'large\r', queued('large (1 file)')),
        (path.unlink, None), (ctrl('c'), queued('large (1 file)', state='Paused')),
    ])
    exercise(root, [
        (b'', queued('large (1 file)', state='Paused')), (alt('h'), 'finished large'),
    ])
    assert asked(root) == [['first', []], ['large', [digest.hexdigest()]]], asked(root)
    print('PASS queued 50 MiB file matched after deleting its source and restarting, limit + 1 rejected')


def interrupted_grok(root):
    stub = root/'grok'
    stub.write_bytes(Path(__file__).with_name('provider-fixture.py').read_bytes())
    stub.chmod(0o700)
    env = dict(OMARCHYCODE_KEEP='off', HOME=str(root), PATH=str(root)+os.pathsep+os.environ['PATH'])
    flags = ['--prompt-file', '/dev/stdin', '--model', 'test-id', '--reasoning-effort', 'low']
    (root/'providers.json').write_text(json.dumps([dict(name='TestGrok', command='grok', args=flags)]))
    # A folder of its own, since the one this runs in can have MCP servers.
    work = root/'work'
    work.mkdir()
    everything = dict(environ(root), **env)
    subprocess.run([binary, 'harness', 'access', 'project'], check=True, timeout=10,
                   capture_output=True, env=everything, cwd=work)
    waits = queued('Grok case complete', state='Paused')
    exercise(root, [
        (b'', READY),
        (b'Grok case hold\r', 'Waiting for the sample'),
        (b'Grok case complete\r', queued('Grok case complete')),
        (lambda: (root/'release').touch(), waits),
    ], environment=env, cwd=work)
    exercise(root, [(b'', waits), (alt('h'), 'exact reply')], environment=env, cwd=work)
    messages = json.loads(subprocess.check_output([binary, 'messages', '1'], env=everything, timeout=10))
    assert [m['role'] for m in messages] == ['user', 'error', 'user', 'assistant'], messages
    assert 'without a final reply' in messages[1]['body'] and messages[-1]['body'] == 'exact reply'
    print('PASS incomplete Grok turn paused the queue across restart until explicit resume')


def searching(root):
    (root/'providers.json').write_text('[{"name":"Echo","command":"cat"}]')
    exercise(root, [
        (b'', READY), (ctrl('k'), PALETTE), (b'new', 'New thread beside this one'),
        (b' ', gone('Hand work to')), (b'wrong', 'Nothing matches new wrong'),
        ('λ'.encode(), 'Nothing matches new wrongλ'), (BACK, 'Nothing matches new wrong '),
        (ctrl('u'), both(PALETTE, 'Hand work to another agent')), (b'new', gone('Hand work to')),
        (ctrl('u'), 'Hand work to another agent'), (ESC, gone(PALETTE)), (b'', READY)])
    print('PASS command search redraw, Unicode backspace and restored results')


def bracketed(words):
    return b'\x1b[200~'+words.encode()+b'\x1b[201~'


def command(words, marker):
    """A slash opens the box with the commands. A space after words that name
    none of them puts them in the message."""
    def written(screen):
        shown = re.sub(r'[\s│]+', '', screen.text())
        return re.sub(r'\s+', '', words) in shown and 'Commands' not in screen.text()
    return [(words.encode()+b' ', written), (ENTER, marker)]


def click(column, row):
    at = f'{column};{row}'.encode()
    return b'\x1b[<0;'+at+b'M\x1b[<0;'+at+b'm'


ZOOM, WIDER, REPAINT = alt('z'), b'\x1b[1;7C', b'\x1b[15~'


def panes(root):
    config = [{'name': name, 'command': 'cat'} for name in ('Aster', 'Birch', 'Cedar', 'Dune')]
    (root/'providers.json').write_text(json.dumps(config))
    exercise(root, [
        (b'', 'Aster'),
        *command('/github help', '/github pr 123'), *command('/github pr 0', 'Invalid GitHub number'),
        *command('/brain help', 'Local project only'),
        *command('/brain run private', 'Nothing was sent'),
        (b'hello\r', lambda s: s.text().count('hello') > 2),
        (ctrl('\\'), 'New thread with'), (b'Birch\r', 'B Birch'),
        (ctrl('\\'), 'New thread with'), (b'Cedar\r', 'C Cedar'),
        (alt('t'), 'Get help from'), (b'Dune\r', 'D Dune'),
        (click(120, 4), None), (ZOOM, lambda s: 'B Birch' in s.text() and 'D Dune' not in s.text()),
        (bracketed('paste\nsecond'), 'second'), (ENTER, lambda s: s.text().count('second') > 1),
        (b'', gone('Working')),
    ], columns=180)
    session = root/'terminal-1.json'
    saved = json.loads(session.read_text())
    assert saved['focus'] == 2 and saved['zoom'], saved
    exercise(root, [
        (b'', 'B Birch'), (ZOOM, 'D Dune'), (WIDER, None), (b'unsent', box('unsent'))], columns=180)
    saved = json.loads(session.read_text())
    assert saved['focus'] == 2 and saved['columns'] == 55 and not saved['zoom'], saved
    print('PASS local commands, four panes, delegation, click, zoom, sizes and pasted lines')


def find(words, marker):
    """The box with the messages of the thread, and what is typed in it."""
    return [(ctrl('f'), 'Search this thread'), (words.encode(), marker)]


def insert(root, thread, role, bodies):
    with sqlite3.connect(root/'state.db') as db:
        db.create_function('reusable', 1, lambda body: 1)
        db.executemany('insert into messages(thread,role,body) values(?,?,?)',
                       ((thread, role, body) for body in bodies))


def one(root, query):
    with sqlite3.connect(root/'state.db') as db:
        return db.execute(query).fetchone()


class Blocked:
    """A folder where a file has to be written, so saving fails."""
    def __init__(self, file):
        self.file, self.previous = file, file.with_suffix('.previous')

    def block(self):
        self.file.rename(self.previous)
        self.file.mkdir()

    def clear(self):
        self.file.rmdir()
        self.previous.rename(self.file)


EDITING = 'Enter save'


def edits(root):
    panes(root)
    session = root/'terminal-1.json'
    exercise(root, [
        (b'', box('unsent')), (alt('1'), None), *find('', 'Agent'), (ENTER, both(EDITING, 'ctrl+b branch')),
        (b'', box('hello')), (ctrl('u')+b'revised\r', both('Changed. Nothing was sent.', 'revised')),
        *find('', 'edited'), (ENTER, box('revised')), (ctrl('u')+b'private draft', box('private draft')),
        (ctrl('r'), both('1 back')), (b'', box('hello')), (ctrl('r'), box('private draft')),
        (ESC, gone('private draft')), (b'', 'revised'),
        *find('', 'edited'), (alt('u'), both('Change undone')), (b'', gone('revised')),
        *find('You', 'You'), (ENTER, box('hello')),
        (ctrl('u')+b'amended\r', both('Changed. Nothing was sent.', 'amended')),
        (alt('r'), 'Search what you wrote before'), (b'hel\r', box('hello')),
        (ctrl('k'), PALETTE), (b'zoom', 'Zoom the pane'), (ENTER, gone('Zoom the pane')),
        (b'!', box('hello!')), (BACK, box('hello')),
    ], columns=180)
    saved = json.loads(session.read_text())
    assert saved['focus'] == 1 and saved['zoom'], saved
    assert unsent(root, 1)['draft'] == 'hello' and unsent(root, 2)['draft'] == 'unsent'
    print('PASS message edit, versions, undo and a prompt used again')

    layout, seat = Blocked(session), Blocked(root/'seats'/'thread-2.json')
    exercise(root, [
        (b'', box('hello')), (ZOOM, None), (b'\x1b[17~', box('unsent')), (b' retry', box('unsent retry')),
        (lambda: time.sleep(.6), None), (ZOOM, None),
        (layout.block, None), (ctrl('q'), 'Session not saved'), (layout.clear, None),
        (b' once', box('unsent retry once')), (seat.block, None), (ctrl('q'), 'Session not saved'),
        (seat.clear, None), (BACK*5, box('unsent retry')),
    ], rows=14, columns=80)
    assert json.loads(session.read_text())['focus'] == 2
    assert unsent(root, 2)['draft'] == 'unsent retry'
    layout = Blocked(session)
    exercise(root, [
        (b'', box('unsent retry')), (ZOOM, None), (alt('4'), None), (b'discard', box('discard')),
        (layout.block, None), (ctrl('q'), 'Session not saved'), (layout.clear, None),
        (ctrl('c'), gone('discard')), (alt('w'), None), (alt('2'), box('unsent retry')),
    ], columns=180)
    saved = json.loads(session.read_text())
    assert saved['order'] == [1, 2, 3], saved
    assert not unsent(root, 4)['draft']
    with sqlite3.connect(root/'state.db') as db:
        said = db.execute('select thread,body from messages where role="user" order by id').fetchall()
        assert said == [(1, 'amended'), (2, 'paste\nsecond')], said
    print('PASS a session that cannot be saved stays open, and a cleared pane closes')


def long_history(root):
    edits(root)
    insert(root, 1, 'user', (f'recent topic {i}' for i in range(4200)))
    exercise(root, [
        (b'', box('unsent retry')), (alt('1'), box('hello')),
        *find('amended', 'amended  You'), (ENTER, box('amended')),
        (ctrl('u')+b'older revision\r', box('hello')),
        (alt('r'), 'Search what you wrote before'), (b'amended\r', box('helloamended')),
    ], columns=180)
    assert one(root, 'select body from messages where id=1') == ('older revision',)
    assert one(root, 'select count(*) from messages') == (4204,)
    insert(root, 1, 'assistant', (f'shared {i:03d}' for i in range(501)))
    END = b'\x1b[F'
    exercise(root, [
        (b'', box('helloamended')), *find('shared', '500  Agent'), (END, '251  Agent'),
        (END, '001  Agent'), (END, '000  Agent'), (b' 500', '500  Agent'), (b'', gone('499  Agent')),
        (BACK*4, '499  Agent'), (END+END+END, '000  Agent'), (b'\x1b[B\x1b[F\r', EDITING),
        (b'', box('shared 000')), (b' update\r', box('helloamended')),
    ], columns=180)
    assert one(root, 'select id from messages where body="shared 000 update"') == (4205,)
    exercise(root, [
        (b'', box('helloamended')), *find('shared 000 update', 'edited'), (alt('u'), 'Change undone'),
        (b'', box('helloamended')),
    ], columns=180)
    assert one(root, 'select body from messages where id=4205') == ('shared 000',)
    assert one(root, 'select count(*) from messages') == (4705,)
    body = 'λ' * 1048576
    subprocess.run([binary, 'edit', '4205', '-'], input=body, text=True, check=True, env=environ(root),
                   stdout=subprocess.DEVNULL)
    assert one(root, 'select body from messages where id=4205') == (body,)
    print('PASS the oldest of 4700 messages was found and edited, and lists load page by page')


def cat(root, name='Echo'):
    (root/'providers.json').write_text(json.dumps([dict(name=name, command='cat')]))


def invoke(root, *args):
    return subprocess.check_output([binary, *map(str, args)], env=environ(root), timeout=8)


def folders(root):
    cat(root)
    other = root/'secondary-checkout'
    other.mkdir()
    invoke(root, 'root', 1, other)
    opened = [(b'', READY), (alt('c'), 'Search folders')]
    exercise(root, [*opened[:1], (b'draft', box('draft')), *opened[1:],
                    (b'secondary-checkout\r', 'secondary-checkout'), (b'', gone('All project folders')),
                    (b'', box('draft'))])
    assert json.loads(invoke(root, 'folder', '1')) == str(other)
    exercise(root, [(b'', box('draft')), *opened[1:], (b'All project', 'All project folders'),
                    (ENTER, box('draft')), (b'', gone('Search folders'))])
    assert json.loads(invoke(root, 'folder', '1')) is None
    print('PASS the working folder is chosen and let go of')


def reading_place(root):
    """Long conversations load as they are read, and are opened where they were."""
    cat(root)
    invoke(root, 'new', 1, 'Echo')
    insert(root, 1, 'assistant', (f'entry {i:03d}' for i in range(1, 301)))
    UP = b'\x1b[5~'

    def shown(screen):
        return [int(n) for n in re.findall(r'entry (\d{3})', screen.text())]

    seen = []

    def up_to(line):
        def there(screen):
            found = shown(screen)
            seen.extend(found)
            return bool(found) and min(found) <= line
        return there

    session = Session(root, 14, 80)
    try:
        session.sees('entry 300')
        session.send(b'private')
        session.sees(box('private'))
        for _ in range(400):
            session.send(UP)
            session.read(.05)
            if up_to(120)(session.screen):
                break
        session.sees(up_to(120))
        place = min(shown(session.screen))
        session.quit()
        session.restored()
    finally:
        session.close()
    exercise(root, [(b'', up_to(place)), (b'!', box('private!')), (b'\x1b[1;5F', 'entry 300')],
             rows=14, columns=78)
    saved = json.loads((root/'terminal-1.json').read_text())
    assert not saved['drafts'] and unsent(root, 1)['draft'] == 'private!', saved
    print('PASS older messages load while reading, and the place comes back')


def limits(root):
    report = root/'limits.json'
    (root/'providers.json').write_text(json.dumps([
        {'name': 'Office', 'command': 'cat', 'usage_file': str(report), 'usage_account': 'work'},
        {'name': 'Local', 'command': '/bin/cat'}]))

    def publish():
        report.write_text(json.dumps({'accounts': [{
            'id': 'work', 'resetCredits': {'available': 7},
            'limits': [{'label': 'Window '+str(i), 'percent': .6, 'resetsAt': '2099-03-01T12:30:00Z'}
                       for i in range(8)]}]}))

    publish()
    exercise(root, [
        (b'', READY), (b'draft', box('draft')), (alt('s'), 'Window 0'), (b'', '60%'),
        (lambda: report.write_text('{"accounts":[{"id":"work","offline":true}]}'), None),
        (b'', both('Office', 'Offline')), (publish, None), (b'', 'Window 0'),
        (b'\x1b[6~', '7 reset credits banked'),
        (ESC, box('draft'))], columns=47, rows=12)
    print('PASS limits, offline and recovery')


def heavy_page(root):
    """A message of more than two megabytes opens, and leaves again."""
    cat(root)
    session = root/'terminal-1.json'
    exercise(root, [(b'', READY), (b'kept', box('kept')), (ctrl('\\'), 'New thread with'), (b'\r', None),
                    (b'', lambda s: s.text().count('E Echo') == 2), (b'parked', box('parked'))], columns=180)
    insert(root, 2, 'assistant', ['x' * (2 * 1024 * 1024 + 1)])
    with sqlite3.connect(root/'state.db') as db:
        db.execute("update threads set title=case id when 2 then 'Heavy one' else 'Light one' end")
    exercise(root, [
        (b'', box('kept')), (ctrl('k'), PALETTE), (b'Heavy one', '1 of '),
        (ENTER, both('x' * 50, '│ parked')), (ctrl('k'), PALETTE), (b'Light one', '1 of '),
        (ENTER, box('kept')), (b'!', box('kept!'))], threads=(1,))
    with sqlite3.connect(root/'state.db') as db:
        db.execute('delete from messages where thread=2')
    print('PASS a message of two megabytes opens and leaves again')
    return session


def small(root):
    session = heavy_page(root)
    # What was typed while nothing could be shown is not in the draft.
    exercise(root, [(b'', 'Make this window'), (b'hidden', None), (lambda: time.sleep(.2), 'Make this window')],
             threads=(2,), rows=3, columns=40)
    assert unsent(root, 2)['draft'] == 'parked'
    exercise(root, [(b'', box('parked')), (ctrl('k'), 'Search threads'), (b'usage\r', 'Nothing was used'),
                    (ESC, box('parked')), (alt('m'), 'Archive'), (ESC, box('parked'))],
             threads=(2,), rows=12, columns=40)
    failed = subprocess.run([*COMMAND, '1'], env=environ(root), stdin=subprocess.DEVNULL,
                            capture_output=True, start_new_session=True, timeout=4)
    assert failed.returncode != 0 and b'\x1b[?1049h' not in failed.stdout, failed
    print('PASS 40x12, a smaller window and one that is no terminal')
    return session


def lost_thread(root):
    session = small(root)
    with sqlite3.connect(root/'state.db') as db:
        shown = db.execute('select thread from panes').fetchall()
        assert shown == [(2,)], shown
        db.executemany("insert into threads(project,provider,title) values(1,'Echo',?)",
                       ((f'newer {i}',) for i in range(4096)))
        db.execute('update panes set thread=1')
    saved = json.loads(session.read_text())
    saved['order'].insert(0, 999999)
    saved['drafts']['999999'] = {'draft': 'unavailable'}
    session.write_text(json.dumps(saved))
    exercise(root, [
        (b'', 'Cannot restore thread 999999'), (b'!', box('parked!')),
        (lambda: insert(root, 2, 'assistant', ['refreshed']), 'refreshed')])
    saved = json.loads(session.read_text())
    assert saved['drafts']['999999']['draft'] == 'unavailable'
    with sqlite3.connect(root/'state.db') as db:
        assert db.execute('select thread from panes').fetchall() == [(1,)]
    recovered = 'a' * (128 * 1024) + '\nsecond prompt'
    seat = root/'seats'/'thread-2.json'
    kept = json.loads(seat.read_text())
    seat.write_text(json.dumps(dict(kept, draft=recovered)))
    exercise(root, [(b'', 'second prompt'), (ENTER, 'Shorten the recovered draft')])
    assert unsent(root, 2)['draft'] == recovered
    assert one(root, "select count(*) from messages where role='user'") == (0,)
    print('PASS a missing thread, an older one that changed and an oversized draft are kept')


def branches(root):
    cat(root)
    exercise(root, [
        (b'', READY), (b'initial\r', lambda s: s.text().count('initial') > 2), (b'', gone('Working')),
        *find('', 'Agent'), (ENTER, box('initial')), (ctrl('u')+b'alternative', box('alternative')),
        (ctrl('b'), gone(EDITING)), (b'', 'alternative'),
        *find('', 'edited'), (alt('u'), 'Change undone'), (b'', gone('alternative')),
        *find('', 'Agent'), (alt('y'), 'Changed again'), (b'', 'alternative'),
        *find('You', 'You'), (ENTER, box('initial')), (ctrl('u')+b'replay', box('replay')),
        (ctrl('s'), lambda s: s.text().count('replay') > 2), (b'', gone('Working')),
        (alt('l'), 'Branches'), (b'', 'The original'), (b'initial', None), (ENTER, 'initial'),
        # The list keeps the branch, the conversation has let go of it.
        (b'', lambda s: all('replay' not in line[38:] for line in s.text().split('\n'))),
    ])
    assert json.loads((root/'terminal-1.json').read_text())['focus'] == 1
    with sqlite3.connect(root/'state.db') as db:
        replies = db.execute("SELECT thread,body FROM messages WHERE role='assistant' ORDER BY id").fetchall()
        assert replies == [(1, 'initial'), (2, 'alternative'), (3, 'replay')], replies
    print('PASS branch, undo, redo, retry and the way back to the original')


def file_history(root):
    folder, work = root/'state', root/'app'
    folder.mkdir(mode=0o700)
    work.mkdir()
    target = work/'canvas.txt'
    target.write_text('before turn\n')
    (folder/'providers.json').write_text(json.dumps([dict(name='Writer', command='sh', args=[
        '-c', "cat >/dev/null; echo 'after turn' >canvas.txt; echo done"])]))
    project = json.loads(invoke(folder, 'project', 'Canvas', work))
    thread = json.loads(invoke(folder, 'new', project, 'Writer'))
    exercise(folder, [
        (b'', READY), (alt('v'), 'Save versions from now on'), (b'Save versions', None),
        (ENTER, 'Versions of changed files are saved from now on'),
        (alt('v'), 'Stop saving versions'), (ESC, READY)], threads=[thread])
    invoke(folder, 'send', thread, 'revise')

    def undone():
        assert target.read_text() == 'before turn\n'

    def interleave():
        assert target.read_text() == 'after turn\n'
        target.write_text('unrelated edit')

    exercise(folder, [
        (b'', 'done'), (b'draft', box('draft')), (alt('v'), 'canvas.txt'),
        (b'All threads', 'All threads of the project'), (ENTER, 'Only this thread'),
        (b'', 'canvas.txt'), (ENTER, both('after turn', 'ctrl+u')),
        (ctrl('u'), 'File change undone'), (undone, None), (ctrl('y'), 'File change made again'),
        (interleave, None), (ctrl('u'), 'This file changed again'), (ESC, box('draft')),
    ], columns=84, rows=17, threads=[thread])
    assert target.read_text() == 'unrelated edit'
    print('PASS file review, undo, redo, later edit and parked draft')


def github(root):
    work, state = root/'repository', root/'state'
    work.mkdir()
    state.mkdir(mode=0o700)
    subprocess.run(['git', 'init', '-q', '-b', 'master'], cwd=work, check=True)
    subprocess.run(['git', 'remote', 'add', 'origin', 'git@github.com:demo/repo.git'], cwd=work, check=True)
    cat(state, 'Local')
    project = json.loads(invoke(state, 'project', 'Review', work))
    thread = json.loads(invoke(state, 'new', project, 'Local'))
    invoke(state, 'github', project, 'save', 'My reviews', 'pulls', '--sort', 'updated',
           '--search', 'review-requested:@me')
    stub = root/'gh'
    stub.write_text(f'#!{sys.executable}\n' + """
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
    exercise(state, [
        (b'', READY), *command('/github views', 'My reviews'),
        *command('/github view 1', 'Review changes'),
        *command('/github issues --search repo:wrong/repo', 'Unsupported GitHub filter'),
    ], threads=[thread], columns=115, rows=27,
        environment=dict(PATH=str(root)+os.pathsep+os.environ['PATH']))
    assert json.loads(invoke(state, 'messages', thread)) == []
    print('PASS saved views and invalid scopes stay out of the agent conversation')


def typed_ahead(root):
    """Enter right after the words, before the box has its rows."""
    cat(root)
    exercise(root, [
        (b'', READY), (b'kept', box('kept')), (ctrl('\\'), 'New thread with'), (ENTER, None),
        (b'', lambda s: s.text().count('E Echo') == 2), (b'parked', box('parked'))], columns=180)
    with sqlite3.connect(root/'state.db') as db:
        db.execute("update threads set title=case id when 2 then 'Second one' else 'First one' end")
    exercise(root, [(b'', box('kept')), (ctrl('k')+b'Second one\r', box('parked')),
                    (ctrl('k')+b'First one\r', box('kept'))], threads=(1,))
    print('PASS a thread is found and opened faster than its list is read')


def cursor(root):
    cat(root)
    session = Session(root)
    try:
        def at(before, under):
            def marker(screen):
                place = screen.cursor()
                return place is not None and place[0].endswith(before) and place[1] == under
            session.sees(marker)
        at('│ ', 'A')
        session.send('aλ漢b'.encode())
        at('aλ漢b', ' ')
        session.send(b'\x1b[D\x1b[D')
        at('aλ', '漢')
        session.send(ctrl('k'))
        session.sees(PALETTE)
        session.send(b'zz')
        at('zz', ' ')
        session.send(ESC)
        at('aλ', '漢')
        session.quit()
        session.restored()
    finally:
        session.close()
    print('PASS the cursor stands where the words go, also between wide letters')


def ending(root):
    """Asked to end from outside, it saves and puts the terminal back."""
    cat(root)
    for number, words in ((signal.SIGTERM, 'one'), (signal.SIGHUP, 'two'), (signal.SIGINT, 'three')):
        session = Session(root)
        try:
            session.sees('Projects  Recent')
            session.send(ctrl('u')+words.encode())
            session.sees(box(words))
            session.job.send_signal(number)
            session.ended()
            session.restored()
        finally:
            session.close()
        assert unsent(root, 1)['draft'] == words, number
    exercise(root, [(b'', box('three')), (ctrl('c'), 'Ask anything')])
    print('PASS ended by a signal, the draft and the terminal are kept')


def files_of(root):
    return {str(f): (f.stat().st_mtime_ns, f.stat().st_size) for f in root.rglob('*') if f.is_file()}


def spent(job):
    fields = Path(f'/proc/{job.pid}/stat').read_text().rsplit(')', 1)[1].split()
    return (int(fields[11])+int(fields[12]))/os.sysconf('SC_CLK_TCK')


def quiet(root):
    """Nothing happens, so nothing is drawn, written or computed."""
    cat(root)
    exercise(root, [(b'', READY), (b'hello\r', lambda s: s.text().count('hello') > 1), (b'', gone('Working'))])
    session = Session(root)
    try:
        session.sees('hello')
        for _ in range(30):
            session.read(.1)
        before = files_of(root)
        linux = Path('/proc/self/stat').exists()
        start = spent(session.job) if linux else 0
        assert not session.read(4), 'it drew something'
        used = (spent(session.job) if linux else 0)-start
        assert used <= .03, f'{used} s of work in 4 s'
        assert files_of(root) == before
        # The pointer over words draws nothing, whatever it crosses.
        for x in range(60, 80):
            session.send(f'\x1b[<35;{x};20M'.encode())
        assert not session.read(.5), 'the pointer drew something'
        session.quit()
        session.restored()
    finally:
        session.close()
    print(f'PASS four quiet seconds took {used:.2f} s of work, no writes and no drawing')


def resizing(root):
    cat(root)
    exercise(root, [(b'', READY), (b'hello there\r', lambda s: s.text().count('hello there') > 1),
                    (b'', gone('Working')), (b'draft', box('draft'))])
    session = Session(root)
    try:
        session.sees(box('draft'))
        sizes = [(12, 40), (3, 20), (60, 220), (1, 1), (24, 80), (12, 39), (11, 40), (50, 110)]
        for turn in range(200):
            rows, columns = sizes[turn % len(sizes)]
            fcntl.ioctl(session.master, termios.TIOCSWINSZ, struct.pack('HHHH', rows, columns, 0, 0))
            session.job.send_signal(signal.SIGWINCH)
            if turn % 7 == 0 and select.select([session.master], [], [], .004)[0]:
                os.read(session.master, 1 << 20)
        while select.select([session.master], [], [], .3)[0]:
            os.read(session.master, 1 << 20)
        session.screen.cut = True
        for rows, columns in ((12, 40), (24, 80), (50, 200)):
            session.resize(rows, columns)
            session.sees(box('draft'))
        session.quit()
        assert termios.tcgetattr(session.slave)[:4] == session.before[:4]
    finally:
        session.close()
    print('PASS two hundred sizes in a row, down to one cell')


def samples(root):
    """The invented threads need no store and leave nothing behind."""
    folder = root/'never'
    for name in ('all', 'empty', 'asking', 'many', 'panes', 'usage', 'changes'):
        for rows, columns in ((40, 132), (12, 40)):
            session = Session(folder, rows, columns, ('--sample', name))
            try:
                session.sees(lambda s: len(s.text().split()) > 8)
                session.quit()
                session.restored()
            finally:
                session.close()
    assert not folder.exists()
    wrong = subprocess.run([*COMMAND, '--sample', 'nothing'], env=environ(folder), stdin=subprocess.DEVNULL,
                           capture_output=True, timeout=4)
    assert wrong.returncode != 0
    print('PASS all samples in two sizes')


def pages(root):
    work, state = root/'work', root/'state'
    work.mkdir()
    state.mkdir(mode=0o700)
    git = ['git', '-c', 'user.name=Test', '-c', 'user.email=test@example.com']
    (work/'notes.txt').write_text('before\n')
    for words in (['init', '-q', '-b', 'master'], ['add', '.'], ['commit', '-qm', 'first']):
        subprocess.run([*git, *words], cwd=work, check=True)
    (work/'notes.txt').write_text('after\n')
    cat(state)
    project = json.loads(invoke(state, 'project', 'Pages', work))
    thread = json.loads(invoke(state, 'new', project, 'Echo'))
    exercise(state, [(b'', both('notes.txt', 'before', 'after')), (ESC, READY)],
             threads=('--from-desktop', '--page', 'changes', thread))
    exercise(state, [(b'', 'Nothing was used'), (ESC, READY)], threads=('--page', 'usage'))
    print('PASS it opens on the page it was asked for')


def following(root):
    """Two processes and one thread: only one of them ever has the turn."""
    (root/'providers.json').write_text(json.dumps([dict(name='Slow', command='sh', args=[
        '-c', "cat >>asked; echo started; while [ ! -e go ]; do sleep .05; done; rm go; echo finished"])]))
    work = root/'work'
    work.mkdir()
    project = json.loads(invoke(root, 'project', 'Slow', work))
    thread = json.loads(invoke(root, 'new', project, 'Slow'))
    other = subprocess.Popen([binary, 'send', str(thread), 'from outside'], env=environ(root),
                             stdout=subprocess.DEVNULL)
    session = Session(root, args=(thread,))
    try:
        session.sees(both('from outside', 'Working'))
        session.send(b'from here\r')
        session.sees('Queued')
        refused = subprocess.run([binary, 'send', str(thread), 'a third'], env=environ(root),
                                 capture_output=True, timeout=8)
        assert refused.returncode != 0
        assert 'from here' not in (work/'asked').read_text()
        (work/'go').touch()
        assert other.wait(timeout=8) == 0
        session.sees(lambda s: 'finished' in s.text() and 'Queued' not in s.text())
        deadline = time.monotonic()+8
        while 'from here' not in (work/'asked').read_text() and time.monotonic() < deadline:
            session.read(.05)
        (work/'go').touch()
        session.sees(gone('Working'))
        session.quit()
        session.restored()
    finally:
        session.close()
        other.kill()
        other.wait()
    said = one(root, "select group_concat(body,'|') from (select body from messages where role='user' order by id)")
    assert said == ('from outside|from here',), said
    print('PASS a turn of another process is followed, and a message waits for it')


def links(root):
    cat(root)
    session = Session(root)
    try:
        session.sees(READY)
        session.send(alt('m'))
        session.sees('Archive')
        session.send(b'Copy link')
        session.sees('1 of 1')
        session.send(ENTER)
        session.sees(lambda s: bool(s.copied))
        session.quit()
        session.restored()
    finally:
        session.close()
    link = base64.b64decode(session.screen.copied[-1]).decode()
    exercise(root, [(b'', READY)], threads=(link,))
    print('PASS a copied link opens its thread')


def boxes(root):
    """Escape leaves a box of words without doing what it was for."""
    cat(root)
    exercise(root, [
        (b'', READY), (b'draft', box('draft')), (b'\x1bOQ', 'Rename'), (b' other', 'New thread other'),
        (ESC, gone('New thread other')), (ctrl('t'), 'Attach'), (b'/nowhere', '/nowhere'),
        (ESC, gone('/nowhere')), (ctrl('t'), 'Attach'), (b'/nowhere', '/nowhere'), (ENTER, box('draft')),
        (b'\x1bOQ', 'Rename'), (ctrl('u')+b'Plan\r', lambda s: 'Plan' in s.text() and box('draft')(s))])
    assert one(root, 'select title from threads') == ('Plan',)
    assert unsent(root, 1)['files'] == []
    print('PASS boxes for a title and a file are left without a change')


def run(*checks):
    for check in checks:
        with tempfile.TemporaryDirectory() as folder:
            check(Path(folder).resolve())


QUEUE = (write_failure, send_now, followups, edit_followup, paused_followups, changed_destination,
         competing_client, lambda root: competing_client(root, edit=True))
REST = (edits, long_history, folders, reading_place, limits, lost_thread, branches, file_history, github,
        typed_ahead, cursor, boxes, ending, quiet, resizing, samples, pages, following, links)


def main(flags):
    alone = {'--send-only': (write_failure, send_now), '--grok-only': (interrupted_grok,),
             '--queue-files': (large_followup,)}
    for flag, checks in alone.items():
        if flag in flags:
            return run(*checks)
    # Each of these also stops after its part.
    for flag, checks in (('--paint-only', (searching,)), ('--rewind-only', (rewind,)), ('--queue-only', QUEUE)):
        run(*checks)
        if flag in flags:
            return None
    return run(*REST)


if __name__ == '__main__':
    main(sys.argv[2:])
