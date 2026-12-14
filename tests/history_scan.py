"""Compare two Rune executables in reverse orders on the four-pane workload."""
import argparse
import json
from pathlib import Path
import runpy
import threading
import time

from history_load import ROOT, check, digest, generate, inspect, request

PAIR = runpy.run_path(str(ROOT/'bin/paired-history'))
ORDER = (('before', 'candidate'), ('candidate', 'before'))
FILES = ('docs/history-scan.json', 'docs/history-scan-load.json')


def loaded_trial(cli, executable, model):
    stop, ready, started = threading.Event(), threading.Event(), threading.Event()
    entries, errors = [], []
    worker = threading.Thread(target=generate, args=(model,stop,ready,entries,started,errors))
    worker.start()
    try:
        check(ready.wait(20) and not errors, 'Local inference unavailable')
        start = time.monotonic_ns()
        started.set()
        group = PAIR['trial'](cli, executable)
        end = time.monotonic_ns()
    finally:
        stop.set()
        started.set()
        worker.join(timeout=20)
        check(not worker.is_alive() and not errors, 'Incomplete workload')
    for entry in entries:
        entry.update(start=entry['start']-start, end=entry['end']-start)
    record = dict(group=group, duration_ns=end-start, loaded=True, requests=entries)
    inspect(record, True)
    return record


def run(before, candidate, path, load):
    check(not path.exists() and __debug__, 'Enable assertions and choose a new file')
    tests = dict(before=before, candidate=candidate)
    cli = (Path.home()/'.local/bin/p3code').resolve(strict=True)
    hashes = {k:digest(f) for k,f in tests.items()}
    check(hashes['before'] != hashes['candidate'], 'Use two different builds')
    data = dict(cli_sha256=digest(cli), binaries=hashes, groups=[])
    if load:
        data['model'] = request('models')['data'][0]['id']
    for order in ORDER:
        rows = {}
        for name in order:
            binary = tests[name]
            check(digest(binary)==hashes[name] and digest(cli)==data['cli_sha256'], 'Changed build')
            rows[name] = loaded_trial(cli, binary, data['model']) if load else PAIR['trial'](cli, binary)
            print('Finished', name, flush=True)
        data['groups'].append(rows)
    report(data, load)
    with path.open('x') as out:
        print(json.dumps(data, indent=2), file=out)


def report(data, load):
    check(tuple(map(tuple, data['groups'])) == ORDER, 'Wrong group or run order')
    check(bool(data.get('model')) == load, 'Different model workload')
    print('Local inference' if load else 'No added inference')
    print('Build          Median ms    p95 ms   Faster targets')
    for group in data['groups']:
        values = {}
        for name,row in group.items():
            if load:
                inspect(row, True)
                row = row['group']
            values[name] = PAIR['numbers'](row)
        for name,times in values.items():
            other = 'before' if name=='candidate' else 'candidate'
            faster = sum(x<y for x,y in zip(times,values[other],strict=True))
            print(f'{name:12} {PAIR["statistics"].median(times):10.2f} {sorted(times)[18]:10.2f} {faster:5}/20')


def verify():
    reference = json.loads((ROOT/'docs/installed-history.json').read_bytes())
    manifest = json.loads((ROOT/'docs/skill-output-checks.json').read_bytes())
    candidate = None
    for source in (*FILES, 'tests/history_scan.py', 'docs/history-scan.patch'):
        check(digest(ROOT/source) == manifest['inputs'][source], 'Changed input '+source)
    for i, path in enumerate(FILES):
        data = json.loads((ROOT/path).read_bytes())
        candidate = candidate or data['binaries']['candidate']
        check(data['cli_sha256'] == reference['cli_sha256'] and
              data['binaries'] == dict(before=reference['test_sha256'], candidate=candidate)
              and candidate != reference['test_sha256'], 'Wrong search builds')
        report(data, bool(i))


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--measure', nargs=3, type=Path, metavar=('BEFORE','CANDIDATE','NEW_JSON'))
    parser.add_argument('--load', action='store_true')
    args = parser.parse_args()
    if args.measure:
        run(*args.measure, args.load)
    else:
        verify()
