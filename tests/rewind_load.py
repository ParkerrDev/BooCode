"""Run the unchanged terminal Rewind benchmark alongside local inference."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import runpy
import subprocess
import threading
import time

from naming_model import request

ROOT = Path(__file__).resolve().parents[1]
BUNDLE = 'dev.parkerr.OmarchyCode.Rune'


def simulator():
    # Only the P3 bundle match is recorded.
    result = subprocess.run(['simbox','native','snapshot','iphone18max','--text'],
                            capture_output=True, text=True, timeout=30, check=True)
    if 'front '+BUNDLE not in result.stdout:
        raise SystemExit('Open P3 Code on the test simulator first.')


def generate(model, stop, ready, requests, started, failures):
    try:
        for i in range(64):
            if stop.is_set():
                return
            before = time.monotonic_ns()
            result = request('chat/completions', {
                'model':model, 'temperature':0, 'max_tokens':192, 'stream':False,
                'chat_template_kwargs':{'enable_thinking':False},
                'messages':[{'role':'user', 'content':
                    f'List the next 90 positive integers starting from {1000+i}. One per line.'}]
            })
            completed = time.monotonic_ns()
            usage = result['usage']
            assert usage['completion_tokens'] >= 64
            requests.append(dict(start=before, end=completed, tokens=usage['completion_tokens']))
            ready.set()
            if i == 0:
                started.wait(15)
    except Exception as exc:
        failures.append(exc)
        ready.set()


def measure(cli, model):
    stop, ready, started = threading.Event(), threading.Event(), threading.Event()
    requests, failures = [], []
    run = runpy.run_path(ROOT/'bin/bench-rewind')['run']
    if model:
        worker = threading.Thread(target=generate, args=(model,stop,ready,requests,started,failures))
        worker.start()
    try:
        if model:
            assert ready.wait(20) and not failures, failures
        first = time.monotonic_ns()
        started.set()
        results = run(cli)
        last = time.monotonic_ns()
    finally:
        started.set()
        stop.set()
        if model:
            worker.join(timeout=20)
            assert not worker.is_alive() and not failures, failures
    duration = last-first
    covered = sum(max(0,min(last,r['end'])-max(first,r['start'])) for r in requests)
    if model and covered < .95*duration:
        raise RuntimeError('Inference requests covered less than 95% of the run')
    for r in requests:
        r.update(start=r['start']-first, end=r['end']-first)
    return dict(trial=results, run_ns=duration, request_ns=covered, requests=requests)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('output', type=Path)
    parser.add_argument('--cli', type=Path, default=Path.home()/'.local/bin/p3code')
    parser.add_argument('--model', action='store_true', help='Use the local server on port 8082.')
    parser.add_argument('--simulator', action='store_true', help='Verify P3 is open on the simulator.')
    args = parser.parse_args()
    if args.output.exists():
        raise SystemExit('Choose a new output file.')
    if args.simulator:
        simulator()
    model = request('models')['data'][0]['id'] if args.model else None
    before = os.getloadavg()
    result = measure(args.cli.resolve(strict=True), model)
    result.update(before=before, after=os.getloadavg(), model=model, simulator=args.simulator,
                  harness=hashlib.sha256(Path(__file__).read_bytes()).hexdigest())
    if args.simulator:
        simulator()
    with args.output.open('x') as out:
        json.dump(result, out, indent=2)
        out.write('\n')
    print([group['summary'] for group in result['trial']['groups']])
    print('Time with local requests in flight',round(result['request_ns']/result['run_ns'],4))


if __name__ == '__main__':
    main()
