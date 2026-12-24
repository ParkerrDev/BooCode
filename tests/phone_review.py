"""Time the gateway response separately from the provider's next polling tick."""
from contextlib import contextmanager
from http.client import HTTPConnection
from pathlib import Path
from statistics import median
import argparse
import json
import os
import secrets
import select
import subprocess
import sys
import tempfile
import time


@contextmanager
def serve(app, path, env, review):
    flags = ['--review-tools'] if review else []
    token = secrets.token_hex(32)
    key = path / ('review.key' if review else 'control.key')
    key.touch(mode=0o600)
    key.write_text(token)
    proc = subprocess.Popen([app, 'remote', key, '--control', '--stop-local', *flags, '--port', '0'],
                            env=env, cwd=path, stderr=subprocess.PIPE, text=True)
    try:
        assert select.select([proc.stderr], [], [], 10)[0], 'Gateway timeout'
        line = proc.stderr.readline().strip()
        assert line.startswith('Listening on 127.0.0.1:'), line
        port = int(line.rsplit(':', 1)[1])

        def request(route, body=None, expected=200):
            connection = HTTPConnection('127.0.0.1', port, timeout=10)
            try:
                headers = {'Authorization': 'Bearer '+token, 'Content-Type': 'application/json'}
                data = json.dumps(body) if body is not None else None
                connection.request('POST' if data else 'GET', '/v1/'+route, data, headers)
                response = connection.getresponse()
                raw = response.read()
                assert response.status == expected, (route, response.status, expected)
                return json.loads(raw) if raw and expected < 300 else None
            finally:
                connection.close()

        yield request
    finally:
        proc.terminate()
        proc.wait(timeout=10)


def observe(request, thread, pending):
    for _ in range(500):
        page = request(f'history/{thread}/0')
        if not page['running']:
            assert not pending and 'activity' not in page, 'Run ended unexpectedly'
            return page
        if pending and page.get('activity', {}).get('waiting'):
            return page
        time.sleep(.01)
    raise TimeoutError('No change in the current run')


def trial(path, thread, review, basic, allow):
    mode = 'approve' if allow else 'deny'
    (path/'mode').write_text(mode)
    output = path/'example.txt'
    if output.exists():
        output.unlink()
    review('run', dict(id=thread, body=mode), 202)
    current = observe(review, thread, True)
    activity = current['activity']
    assert activity['preview'] == 'intermediate' and activity['completed'] == 1
    assert activity['review']['what'] == 'write example.txt'
    assert 'activity' not in basic(f'history/{thread}/0')
    body = dict(id=thread, turn=current['turn'], ticket=activity['review']['ticket'], allow=allow)
    basic('decision', body, 403)
    review('decision', {**body, 'turn': 'stale'}, 409)
    start = time.perf_counter_ns()
    review('decision', body)
    ack = time.perf_counter_ns()
    review('decision', body, 409)
    final = observe(review, thread, False)
    end = time.perf_counter_ns()
    assert final['succeeded'] and final['messages'][-1]['body'] == 'final '+mode
    assert output.exists() == allow and (not allow or output.read_text() == 'approved')
    return dict(allow=allow, ack_ms=round((ack-start)/1e6, 3),
                observed_ms=round((end-start)/1e6, 3))


def exercise(app, path, count):
    stub = path/'bs'
    stub.write_text(f'#!{sys.executable}\n'+Path(__file__).with_name('structured.py').read_text())
    stub.chmod(0o700)
    env = dict(OMARCHYCODE_KEEP='off', HOME=str(path/"data"), PATH=str(path)+os.pathsep+os.environ['PATH'],
               OMARCHYCODE_HOME=str(path/'data'))

    def cli(*args):
        return subprocess.check_output([app, *args], env=env, cwd=path, text=True, timeout=12).strip()

    cli('provider', 'Review', 'bs', 'run', '--ask', '--quiet')
    thread = cli('new', '1', 'Review')
    cli('model', thread, 'local/test')
    with serve(app, path, env, True) as review, serve(app, path, env, False) as basic:
        rows = [trial(path, int(thread), review, basic, bool(i % 2)) for i in range(count)]
        (path/'mode').write_text('stop')
        basic('run', dict(id=int(thread), body='stop'), 202)
        page = observe(basic, thread, True)
        assert page['activity']['review'] is None
        ticket = json.loads(cli('permission', thread))['ticket']
        body = dict(id=int(thread), turn=page['turn'], ticket=ticket, allow=True)
        review('decision', body, 409)
        basic('stop', dict(id=int(thread), turn=page['turn']))
        assert not observe(basic, thread, False)['succeeded']
        assert not json.loads(cli('permission', thread))
    return dict(trials=rows, median_ack_ms=median(r['ack_ms'] for r in rows),
                median_observed_ms=median(r['observed_ms'] for r in rows))


if __name__ == '__main__':
    parser = argparse.ArgumentParser()
    parser.add_argument('app', type=Path)
    parser.add_argument('--runs', type=int, default=2, choices=range(2, 51, 2))
    args = parser.parse_args()
    with tempfile.TemporaryDirectory() as tmp:
        print(json.dumps(exercise(args.app.resolve(), Path(tmp), args.runs)))
