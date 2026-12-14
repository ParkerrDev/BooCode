"""Exercise the installed compact selector with an isolated project and real menu tickets."""
import argparse
from concurrent.futures import ThreadPoolExecutor
import hashlib
from pathlib import Path
import runpy
import sqlite3
import tempfile

ROOT = Path(__file__).resolve().parents[1]
Project = runpy.run_path(str(ROOT/'bin/check-knowledge'))['Project']
ASK = 'How many lines are in c.txt?'


def suggestion(project, prompt=ASK):
    row = project.brain('suggest', prompt)
    assert row['inference'] == row['input_tokens'] == row['output_tokens'] == 0
    assert row['selected'] == 1 and row['menu'], row
    return row


def decide(project, row, accept):
    reply = project.brain('pick', row['menu'], int(accept))
    assert reply['inference'] == reply['tokens'] == 0
    if accept:
        assert reply['text'] == '4'
    else:
        assert reply['skipped']


def preview(project, picks, skips):
    row = suggestion(project)
    total = picks + skips
    prediction = (200 * (picks + 1) + total + 2) // (2 * (total + 2))
    assert row['history'] == dict(picked=picks, skipped=skips,
                                  estimated_pick_percent=prediction if total >= 5 else None), row
    return row


def exclusions(p, db):
    expired = suggestion(p)
    db.execute('UPDATE brain_menus SET created=1')
    db.commit()
    p.brain('pick', expired['menu'], 1, fail=True)
    old = preview(p, 0, 0)
    new = preview(p, 0, 0)
    p.brain('pick', old['menu'], 0, fail=True)
    p.brain('pick', new['menu'], 2, fail=True)
    p.brain('pick', new['menu'], 1, fail=True)
    unsupported = p.brain('suggest', 'Count only the short lines in c.txt')
    assert not unsupported['selected'] and 'history' not in unsupported
    menu = p.brain('menu', 'c.txt')
    decide(p, menu, False)
    decide(p, p.brain('menu', 'c.txt'), True)
    p.replay()
    assert db.execute('SELECT count(*) FROM brain_choices').fetchone() == (0,)


def concurrent(p, ticket):
    def claim(_):
        try:
            p.brain('pick', ticket, 0)
            return True
        except AssertionError as error:
            assert any(reason in str(error) for reason in (
                'Menu expired', 'Thread already has a running agent'
            )), error
            return False
    with ThreadPoolExecutor(max_workers=2) as pool:
        assert sorted(pool.map(claim, (1, 2))) == [False, True]


def history(p, db):
    decisions = [False, True, True, True, True]
    picks = skips = 0
    for selected in decisions:
        row = preview(p, picks, skips)
        decide(p, row, selected)
        picks += selected
        skips += not selected
    row = preview(p, 4, 1)
    assert row['history']['estimated_pick_percent'] == 71
    concurrent(p, row['menu'])
    p.brain('pick', row['menu'], 0, fail=True)
    preview(p, 4, 2)
    distinct = suggestion(p, 'Count lines in another-file.txt')
    assert distinct['history'] == preview(p, 4, 2)['history']
    original = p.tid
    p.tid = p.cli('new', '1', 'Count')
    decide(p, preview(p, 0, 0), False)
    preview(p, 0, 1)
    p.tid = original
    assert preview(p, 4, 2)['history']['estimated_pick_percent'] == 63
    for _ in range(64):
        decide(p, suggestion(p), False)
    assert preview(p, 0, 64)['history']['estimated_pick_percent'] == 2
    assert db.execute('SELECT count(*) FROM brain_choices').fetchone() == (65,)
    fields = [r[1] for r in db.execute('PRAGMA table_info(brain_choices)')]
    assert fields == ['id', 'thread', 'bucket', 'picked']
    assert db.execute('SELECT DISTINCT length(bucket) FROM brain_choices').fetchall() == [(32,)]
    assert (p.root/'calls').read_text().splitlines() == ['call', 'call']


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('binary', type=Path)
    args = parser.parse_args()
    if not __debug__:
        parser.error('Run with assertions enabled')
    binary = args.binary.resolve(strict=True)
    with tempfile.TemporaryDirectory() as folder:
        home = Path(folder)
        project = Project(home, binary)
        project.train()
        with sqlite3.connect(home/'state/state.db') as db:
            exclusions(project, db)
            history(project, db)
    print('PASS picks, skips, expiry, single use, two threads, 64-decision limit and zero inference')
    print(hashlib.sha256(binary.read_bytes()).hexdigest())


if __name__ == '__main__':
    main()
