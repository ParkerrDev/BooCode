"""Replay failures in fresh workspaces. Each CLI call starts a separate process."""
import argparse
import hashlib
import json
from pathlib import Path
import runpy
import sqlite3
import tempfile

ROOT = Path(__file__).resolve().parents[1]
bench = runpy.run_path(str(ROOT/'bin/bench-actions'))
MISSING = 'count lines in moved.txt'
QUESTION = 'How many lines are in moved.txt?'


def preview(p, request, count, command='suggest'):
    result = p.brain(command, request)
    assert result['inference'] == result['input_tokens'] == result['output_tokens'] == 0
    assert result['menu'] and result['revision'] > 0
    assert result.get('failed_attempts', 0) == count, result
    if count:
        assert result['selected'] == 0 and result['retry'] > 0, result
    else:
        assert result['selected'] > 0 and 'retry' not in result, result
    return result


def choose(p, row, answer):
    number = row.get('retry', row['selected'])
    result = p.brain('pick', row['menu'], number, fail=answer is None)
    if answer is None:
        assert 'Check the inputs' in result, result
    else:
        assert result['text'] == str(answer) and result['inference'] == result['tokens'] == 0
        assert result['revision'] == row['revision']
    return result


def repair(p, db):
    old = preview(p, QUESTION, 0)
    p.brain('run', MISSING, fail=True)
    assert 'Menu expired' in p.brain('pick', old['menu'], old['selected'], fail=True)
    check = preview(p, QUESTION, 1, 'consult')
    assert check['history']['picked'] == 0
    choose(p, check, None)
    assert 'Menu expired' in p.brain('pick', check['menu'], check['retry'], fail=True)
    row = preview(p, MISSING, 2)
    assert row['request'] == MISSING
    assert p.brain('pick', row['menu'], 0)['skipped']
    preview(p, QUESTION, 2)
    all_choices = p.brain('menu', 'moved.txt')
    assert all_choices['retry'] == {'1': 2}
    assert all_choices['selector'] == '0 skip\n2 words\n3 bytes', all_choices
    assert len(all_choices['choices']) == 3
    preview(p, 'count words in moved.txt', 0)
    choose(p, preview(p, 'How many lines are in c.txt?', 0), 4)
    thread = p.tid
    p.tid = p.cli('new', '1', 'Count')
    preview(p, MISSING, 0)
    p.tid = thread
    assert db.execute('SELECT length(request),attempts FROM brain_failures').fetchall() == [(32, 2)]
    assert [v[1] for v in db.execute('PRAGMA table_info(brain_failures)')] == ['id','thread','request','attempts']
    (p.root/'moved.txt').write_text('a\né\nlast')
    retry = preview(p, MISSING, 2)
    choose(p, retry, 3)
    preview(p, QUESTION, 0)
    assert db.execute('SELECT count(*) FROM brain_failures').fetchone() == (0,)


def privacy_and_bound(p, db):
    p.env['PBRAIN_LEARN'] = 'off'
    p.brain('run', 'count lines in absent.txt', fail=True)
    p.env.pop('PBRAIN_LEARN')
    preview(p, 'count lines in absent.txt', 0)
    for index in range(65):
        p.brain('run', f'count lines in absent{index}.txt', fail=True)
    assert db.execute('SELECT count(*) FROM brain_failures').fetchone() == (64,)
    preview(p, 'count lines in absent0.txt', 0)
    preview(p, 'count lines in absent1.txt', 1)
    row = preview(p, 'count lines in absent64.txt', 1)
    db.execute('UPDATE brain_failures SET attempts=255')
    db.commit()
    p.brain('pick', row['menu'], row['retry'], fail=True)
    p.brain('run','count lines in absent64.txt',fail=True)
    preview(p,'count lines in absent64.txt',255)


def cross_inputs(p, index):
    a, b = f'notes{index}.txt', f'archive{index}.txt'
    first = 'RED RED\ncafé\nblank\n' * (index + 1)
    other = 'new line\n'
    def answer(kind, source):
        if kind == 'words':
            return len(source.split())
        if kind == 'lines':
            return len(source.splitlines())
        return len(source.encode())
    for kind in bench['KINDS']:
        yield f'count {kind} in {a}', answer(kind, first)
        yield f'total {kind} in {a} and {b}', answer(kind, first) + answer(kind, other)
    yield f'count lines containing RED in {a}', index + 1
    (p.root/a).write_text(first)
    (p.root/b).write_text(other)


def trial(p, index):
    times = {}
    measure = bench['measure']
    cases = cross_inputs(p, index)
    # Finish creating the files only after all seven missing-input runs.
    for request, answer in cases:
        initial = preview(p, request, 0)
        choose(p, initial, None)
        check, delay = measure(preview, p, request, 1, 'consult')
        times[request] = dict(failed_review_us=delay, answer=answer, revision=check['revision'])
    for request, sample in times.items():
        retry = preview(p, request, 1)
        _, sample['retry_us'] = measure(choose, p, retry, sample['answer'])
        ready, sample['review_us'] = measure(preview, p, request, 0)
        _, sample['pick_us'] = measure(choose, p, ready, sample['answer'])
    return times


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('binary', type=Path)
    parser.add_argument('--output', type=Path)
    args = parser.parse_args()
    if not __debug__:
        parser.error('Run with assertions enabled')
    binary = args.binary.resolve(strict=True)
    digest = hashlib.sha256(binary.read_bytes()).hexdigest()
    samples = []
    for index in range(5 if args.output else 1):
        with tempfile.TemporaryDirectory() as tmp:
            home = Path(tmp)
            project = bench['Project'](home, binary)
            bench['teach'](project)
            with sqlite3.connect(home/'state/state.db') as db:
                if index == 0:
                    repair(project, db)
                    privacy_and_bound(project, db)
                samples.append(trial(project, index))
                assert (project.root/'calls').read_text().splitlines() == ['call'] * 14
            db.close()
    assert hashlib.sha256(binary.read_bytes()).hexdigest() == digest
    if args.output:
        with args.output.open('x') as dest:
            json.dump(dict(binary=digest, trials=samples), dest, indent=2)
            dest.write('\n')
    print(f'PASS {7*len(samples)} failed inputs, explicit retries, verified replay, stale menus, isolation, limits and no additional provider calls')


if __name__ == '__main__':
    main()
