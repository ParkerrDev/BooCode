"""Compare Rune history searches with and without a local inference workload."""
import argparse
import json
import math
from pathlib import Path
import runpy
import statistics
import subprocess
import sys
import threading
import time

from rewind_load import ROOT, generate, request

HISTORY = runpy.run_path(str(ROOT/'bin/bench-history'))
digest = HISTORY['digest']
ORDER = (False, True, True, False)
SOURCES = [*HISTORY['FILES'], 'tests/history_load.py', 'tests/rewind_load.py', 'tests/naming_model.py']


def check(condition, message):
    if not condition:
        raise ValueError(message)


def inspect(row, loaded):
    span, requests = row['duration_ns'], row['requests']
    check(row['loaded'] is loaded and type(span) is int and span > 0, 'Wrong group or timing')
    check(len(requests) <= 64 and bool(requests) == loaded, 'Wrong inference workload')
    covered, previous = 0, None
    for sample in requests:
        start, end, tokens = (sample[k] for k in ('start', 'end', 'tokens'))
        check(all(type(n) is int for n in (start, end, tokens)) and end > start and
              64 <= tokens <= 192 and (end <= 0 if previous is None else start >= previous),
              'Invalid inference interval')
        previous = end
        covered += max(0, min(span, end)-max(0, start))
    check(not loaded or covered*100 >= span*95, 'Less than 95% inference coverage')
    group = row['group']
    check(abs(span/1e9-group['harness_seconds']) < .1, 'Different search interval')
    values = HISTORY['numbers'](group)
    return (statistics.median(values), sorted(values)[math.ceil(.95*len(values))-1], covered/span)


def measure(cli, model):
    stop, ready, started = threading.Event(), threading.Event(), threading.Event()
    entries, errors = [], []
    if model:
        worker = threading.Thread(target=generate, args=(model,stop,ready,entries,started,errors))
        worker.start()
    try:
        if model:
            check(ready.wait(20) and not errors, 'Local inference did not start')
        start = time.monotonic_ns()
        started.set()
        group = HISTORY['group'](cli)
        end = time.monotonic_ns()
    finally:
        started.set()
        stop.set()
        if model:
            worker.join(timeout=20)
            check(not worker.is_alive() and not errors, 'Local inference failed')
    for record in entries:
        record.update(start=record['start']-start, end=record['end']-start)
    return dict(loaded=bool(model), group=group, duration_ns=end-start, requests=entries)


def sources():
    return {k:digest(ROOT/k) for k in SOURCES}


def report(data):
    build = json.loads((ROOT/'docs/installed-history.json').read_bytes())
    check(data['sources'] == sources() and data['model'], 'Different history workload')
    for field in ('cli_sha256', 'test_sha256', 'codex'):
        check(data[field] == build[field], 'Different history binary')
    check(len(data['groups']) == len(ORDER), 'Incomplete groups')
    print('Added local inference    Median ms     p95 ms    Overlap')
    for row, mode in zip(data['groups'], ORDER, strict=True):
        median, tail, share = inspect(row, mode)
        print(f'{"Yes" if mode else "No":22} {median:10.2f} {tail:10.2f} {share:9.2%}')


def run(output):
    cli = (Path.home()/'.local/bin/p3code').resolve(strict=True)
    paths = json.loads(subprocess.check_output([sys.executable,ROOT/'bin/rune-mounts','--release']))
    exe = Path(paths[paths.index('/desktop-test')-1])
    model = request('models')['data'][0]['id']
    data = dict(model=model, sources=sources(), cli_sha256=digest(cli), test_sha256=digest(exe),
                codex=subprocess.check_output(['/usr/bin/codex','--version'],text=True).strip(), groups=[])
    for mode in ORDER:
        row = measure(cli, model if mode else None)
        check(digest(cli) == data['cli_sha256'] and digest(exe) == data['test_sha256'], 'Changed build')
        print('Completed', 'loaded' if mode else 'control', inspect(row, mode), flush=True)
        data['groups'].append(row)
    report(data)
    with output.open('x') as stream:
        print(json.dumps(data, indent=2), file=stream)


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--measure', type=Path)
    args = parser.parse_args()
    if args.measure:
        if args.measure.exists() or not __debug__:
            parser.error('Use a new path with assertions enabled')
        run(args.measure)
    else:
        path = ROOT/'docs/skill-output-load.json'
        record = json.loads((ROOT/'docs/skill-output-checks.json').read_bytes())
        check(digest(path) == record['inputs']['docs/'+path.name], 'Changed search timings')
        report(json.loads(path.read_bytes()))
