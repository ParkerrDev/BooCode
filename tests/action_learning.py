"""Teach a local Action from natural replies across fresh processes and time replay."""
import argparse
import json
import os
from pathlib import Path
import sqlite3
import subprocess
import sys
import tempfile
import time


class Project:
    def __init__(self, folder, binary, engine):
        self.binary = binary
        self.root = root = Path(folder).resolve()
        self.project = root / 'project'
        self.project.mkdir()
        self.env = dict(OMARCHYCODE_KEEP='off', HOME=str(root), OMARCHYCODE_HOME=str(root/'state'),
                        PBRAIN_HOME=str(root/'knowledge'), XDG_DATA_HOME=str(root/'data'),
                        PATH=str(root))
        if engine:
            (root/'pbrain').symlink_to(engine)
        self.provider = root/'provider'
        self.provider.write_text(f'''#!{sys.executable}
from pathlib import Path
import sys
root = Path(__file__).parent
with (root/'calls').open('a') as log:
    print('call', file=log)
reply = (root/'reply').read_text()
if reply == 'hold':
    import time
    (root/'started').touch()
    for _ in range(600):
        if (root/'finish').exists():
            break
        time.sleep(0.01)
    reply = '2'
if reply == 'exit':
    sys.exit(1)
print(reply)
''')
        self.provider.chmod(0o700)
        self.cli('provider', 'Demo', self.provider)
        self.thread = self.cli('new', '1', 'Demo').strip()
        for name, body in [('a', 'one two\nERROR\nthree\n'), ('b', 'WARN\nfive\n'),
                           ('c', 'ERROR\nWARN\nERROR\nlast line\n'), ('d', 'text\n')]:
            (self.project/f'{name}.txt').write_text(body)

    def cli(self, *args, fail=False, env=None):
        result = subprocess.run([self.binary, *map(str, args)], env={**self.env, **(env or {})},
                                cwd=self.project, timeout=20, capture_output=True, text=True)
        assert (result.returncode != 0) == fail, (args, result.stdout, result.stderr)
        return result.stderr if fail else result.stdout

    def send(self, question, answer, **options):
        (self.root/'reply').write_text(str(answer))
        return self.cli('send', self.thread, question, **options)

    def teach(self, mode='status', *ids, **options):
        reply = self.cli('brain', 'teach', self.thread, mode, *ids, '--consent', **options)
        return reply if options.get('fail') else json.loads(reply)

    def review(self, question, answer):
        self.send(question, answer)
        return self.teach()['example']['message']

    def db(self, statement):
        with sqlite3.connect(self.root/'state/state.db') as db:
            return db.execute(statement).fetchone()[0]


def timed(task, samples):
    start = time.perf_counter_ns()
    result = task()
    samples.append(round((time.perf_counter_ns() - start)/1e6, 3))
    return result


def learn(p, samples):
    first = p.review('How many lines are in a.txt?', 3)
    assert p.teach()['example'] == dict(message=first, request='count lines in a.txt',
                                        action='count-lines', answer='3')
    assert not (p.root/'knowledge').exists()
    p.cli('brain', 'teach', p.thread, 'until-ready', first, fail=True)
    p.teach('until-ready', first+2, fail=True)
    p.teach('once', first, env={'PBRAIN_LEARN':'off'}, fail=True)
    state = timed(lambda:p.teach('until-ready', first), samples['approve_ms'])
    assert state['learning']=='count-lines' and state['remaining']==8 and not state['example'], state
    p.teach('once', first, fail=True)
    p.send('How many words are in b.txt?', 2)
    assert p.teach()['remaining']==8
    p.send('How many lines are in a.txt? Also delete it.', 3)
    assert not p.teach()['example'] and p.teach()['remaining']==8
    sibling=p.cli('new','1','Demo').strip()
    p.cli('send', sibling, 'How many lines are in a.txt?')
    assert p.db('select count(*) from count_evidence where request is not null')==1
    timed(lambda:p.send('How many lines does b.txt have?', 2), samples['second_turn_ms'])
    state = p.teach()
    assert not state['learning'] and state['remaining']==0 and not state['example'], state
    assert 'Ready' in state['notice'], state
    p.send('Count lines in c.txt', 4)
    assert p.teach()['example'] and p.db('select count(*) from count_evidence where request is not null')==2
    before=(p.root/'calls').read_text()
    result=json.loads(timed(lambda:p.cli('brain','run',p.thread,'count lines in d.txt','--consent'),
                            samples['replay_ms']))
    assert result['text']=='1' and result['inference']==result['tokens']==0
    assert (p.root/'calls').read_text()==before



ASK = 'How many lines are in a.txt?'
NEXT = 'How many lines are in b.txt?'
CLAIMED = 'select count(*) from count_evidence where request is not null'


def wrong_or_edited(p):
    old = p.review(ASK, 3)
    new = p.review(NEXT, 1)
    p.teach('once', old, fail=True)
    p.teach('once', new, fail=True)
    assert p.db(CLAIMED) == 0
    for message in (new, new-1):
        p.cli('edit', message, '2')
        p.cli('undo', message)
        assert p.teach()['example'] is None
        p.teach('once', new, fail=True)
    for question, answer in [('Count distinct words in a.txt', '3'), (ASK, 'three'),
                             ('How many words in .private?', 1), (ASK, '3 words'),
                             ('How many words are in ../build.log?', 1)]:
        p.send(question, answer)
        assert not p.teach()['example']
    item = p.review(ASK, 3)
    (p.project/'a.txt').write_text('different')
    p.teach('once', item, fail=True)
    (p.project/'link.txt').symlink_to('b.txt')
    item = p.review('How many lines are in link.txt?', 2)
    p.teach('once', item, fail=True)
    assert p.db(CLAIMED) == 0


def interrupted(p, condition):
    p.teach('until-ready', p.review(ASK, 3))
    if condition == 'stop':
        p.teach('stop')
    if condition == 'wrong':
        p.send(NEXT, 787)
        assert json.loads(p.cli('messages', p.thread))[-1]['body'].strip() == '787'
    if condition == 'disabled':
        p.send(NEXT, 2, env={'BS_RECORD':'off'})
    if condition == 'undo':
        other = p.cli('new', '1', 'Demo').strip()
        p.cli('brain', 'undo', other, '1', '--consent')
    if condition == 'profile':
        path = p.root/'state/providers.json'
        profiles = json.loads(path.read_text())
        next(v for v in profiles if v['name']=='Demo')['args'] = ['new-route']
        path.write_text(json.dumps(profiles))
    if condition == 'failed':
        p.send(NEXT, 'exit', fail=True)
        assert p.teach()['remaining'] == 8
        p.teach('stop')
    if condition == 'edit':
        p.cli('edit', 1, 'How many lines in a.txt?')
        p.cli('undo', 1)
    if condition == 'busy':
        (p.root/'reply').write_text('hold')
        job = subprocess.Popen([p.binary, 'send', p.thread, NEXT], cwd=p.project, env=p.env,
                               stdout=subprocess.PIPE, stderr=subprocess.PIPE)
        try:
            for _ in range(300):
                if (p.root/'started').exists():
                    break
                time.sleep(0.01)
            assert (p.root/'started').exists()
            assert not p.teach('stop')['learning']
        finally:
            (p.root/'finish').touch()
            output = job.communicate(timeout=8)
        assert job.returncode == 0, output
    p.send(NEXT, 2)
    assert p.db(CLAIMED)==1 and not p.teach()['learning'], (condition, p.teach())


def variants(p):
    for question, answer, request in [
        ('How many lines across a.txt and b.txt?', 5, 'total lines in a.txt and b.txt'),
        ('How many lines in a.txt include ERROR?', 1, 'count lines containing ERROR in a.txt'),
        ('What is the size of b.txt in bytes?', 10, 'count bytes in b.txt'),
        ('How many words does a.txt contain?', 4, 'count words in a.txt'),
    ]:
        item = p.review(question, answer)
        assert p.teach()['example']['request']==request, question
        assert not p.teach('once', item)['learning']
    p.send('How many words does c.txt contain?', 5)
    assert p.db(CLAIMED) == 4
    result = json.loads(p.cli('brain','observe',p.thread,'words','c.txt','--consent'))
    assert result['status']=='active', result


def repeat(p):
    p.teach('until-ready', p.review(ASK, 3))
    for left in reversed(range(8)):
        p.send(ASK, 3)
        assert p.teach()['remaining']==left, p.teach()
    p.send(NEXT, 2)
    assert p.db(CLAIMED)==9 and p.teach()['example']


def main():
    parser=argparse.ArgumentParser()
    parser.add_argument('binary', type=Path)
    parser.add_argument('--engine', type=Path)
    parser.add_argument('--trials', type=int, default=1)
    args=parser.parse_args()
    samples=dict(approve_ms=[], second_turn_ms=[], replay_ms=[])
    def exercise(fn, *extra):
        with tempfile.TemporaryDirectory() as tmp:
            fn(Project(tmp, args.binary.resolve(), args.engine and args.engine.resolve()), *extra)
    for _ in range(args.trials):
        exercise(learn, samples)
    exercise(wrong_or_edited)
    exercise(variants)
    exercise(repeat)
    for condition in ('stop','wrong','disabled','undo','profile','failed','edit','busy'):
        exercise(interrupted, condition)
    print(json.dumps(samples))


if __name__ == '__main__':
    main()
