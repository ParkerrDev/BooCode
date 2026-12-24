"""Race two phone sends against the same conversation on independent local gateways."""
from concurrent.futures import ThreadPoolExecutor
from contextlib import contextmanager
from http.client import HTTPConnection
from pathlib import Path
from threading import Barrier
from time import perf_counter_ns
import argparse
import hashlib
import json
import os
import secrets
import select
import subprocess
import tempfile

from phone_review import observe


@contextmanager
def gateway(app, root, env, name):
    key = root / name
    key.touch(mode=0o600)
    token = secrets.token_hex(32)
    key.write_text(token)
    cmd = [app, 'remote', key, '--control', '--port', '0']
    process = subprocess.Popen(cmd, env=env, cwd=root, stderr=subprocess.PIPE, text=True)
    try:
        assert select.select([process.stderr], [], [], 10)[0], 'Gateway timeout'
        address = process.stderr.readline().strip()
        assert address.startswith('Listening on 127.0.0.1:')
        port = int(address.rsplit(':', 1)[1])

        def request(route, message=None):
            conn = HTTPConnection('127.0.0.1', port, timeout=10)
            try:
                body = json.dumps(message) if message is not None else None
                conn.request('GET' if body is None else 'POST', '/v1/' + route, body,
                             {'Authorization': 'Bearer ' + token, 'Content-Type': 'application/json'})
                response = conn.getresponse()
                raw = response.read()
                if route == 'run' and response.status == 409:
                    return None
                assert response.status == (202 if route == 'run' else 200), response.status
                result = json.loads(raw)
                assert isinstance(result, dict)
                return result
            finally:
                conn.close()

        yield request
    finally:
        process.terminate()
        process.wait(timeout=10)


def race(pool, gates, thread, attempt):
    before = [observe(gate, thread, False)['delivery'] for gate in gates]
    assert before[0] and before[0] == before[1]
    choices = [dict(id=thread, body=f'round {attempt} choice {i}', delivery=target)
               for i, target in enumerate(before)]
    ready = Barrier(2, timeout=5)

    def send(index):
        ready.wait()
        start = perf_counter_ns()
        receipt = gates[index]('run', choices[index])
        return receipt, (perf_counter_ns() - start) // 1000

    results = list(pool.map(send, range(2)))
    winner, = [i for i, (receipt, _) in enumerate(results) if receipt is not None]
    accepted, elapsed = results[winner]
    assert accepted['route'] == before[0]['route']
    assert accepted['after'] and accepted['after'] != before[0]['after']
    page = observe(gates[1 - winner], thread, False)
    assert page['succeeded'] and page['delivery'] == accepted
    assert page['messages'][-2]['body'] == choices[winner]['body']
    assert page['messages'][-1]['body'] == 'ok'
    # Reconnect through the other gateway after losing the acknowledgement.
    assert gates[1 - winner]('run', choices[winner]) is None
    return dict(winner=winner, ack_us=elapsed, rejected_us=results[1 - winner][1])


def exercise(app, root, count):
    env = dict(OMARCHYCODE_KEEP='off', HOME=str(root), OMARCHYCODE_HOME=str(root), PATH=os.environ['PATH'])

    def cli(*args):
        return subprocess.check_output([app, *map(str, args)], env=env, cwd=root,
                                       text=True, timeout=12).strip()

    script = 'cat >/dev/null; echo call >> "$1"; printf ok'
    cli('provider', 'Sample', 'sh', '-c', script, 'sample', root / 'calls')
    thread = int(cli('new', 1, 'Sample'))
    with gateway(app, root, env, 'one') as a, gateway(app, root, env, 'two') as b:
        with ThreadPoolExecutor(max_workers=2) as pool:
            rows = [race(pool, [a, b], thread, i) for i in range(count)]
        before = observe(a, thread, False)
        cli('edit', before['messages'][-1]['id'], 'Corrected')
        assert b('run', dict(id=thread, body='old revision', delivery=before['delivery'])) is None
        changed = observe(b, thread, False)
        assert changed['delivery'] != before['delivery']
        providers = root / 'providers.json'
        profiles = json.loads(providers.read_text())
        sample, = [profile for profile in profiles if profile['name'] == 'Sample']
        sample['args'].append('changed')
        providers.write_text(json.dumps(profiles))
        assert a('run', dict(id=thread, body='old provider', delivery=changed['delivery'])) is None
        assert observe(a, thread, False)['delivery'] != changed['delivery']
    prompts = json.loads(cli('prompts', ''))
    history = json.loads(cli('messages', thread))
    expected = [f"round {i} choice {row['winner']}" for i, row in enumerate(rows)]
    assert [item['body'] for item in history if item['role'] == 'user'] == expected
    assert len(history) == 2 * count and sorted(prompts) == sorted(expected)
    assert (root / 'calls').read_text().splitlines() == ['call'] * count
    return dict(trials=rows, calls=count, prompts=len(prompts), lost_ack_rejections=count,
                rejected_edits=1, rejected_provider_changes=1)


if __name__ == '__main__':
    parser = argparse.ArgumentParser()
    parser.add_argument('app', type=Path)
    parser.add_argument('--runs', type=int, default=2, choices=range(1, 21))
    args = parser.parse_args()
    app = args.app.resolve(strict=True)
    with tempfile.TemporaryDirectory() as temp:
        record = exercise(app, Path(temp), args.runs)
    record['sha256'] = {p.name: hashlib.sha256(p.read_bytes()).hexdigest()
                        for p in (app, app.with_name('omarchycode-remote'))}
    print(json.dumps(record))
