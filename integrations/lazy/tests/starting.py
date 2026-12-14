"""Exercise cancellation while a local MCP server starts behind a warm cache."""
from contextlib import contextmanager
import json
from pathlib import Path
import select
import subprocess
import sys
import tempfile
import time

VERSION = '2025-11-25'


def wait_for(condition):
    for _ in range(500):
        if condition():
            return
        time.sleep(.02)
    raise AssertionError('Local server failed to reach the expected state')


def serve(home):
    events = home/'events'
    for raw in sys.stdin:
        item = json.loads(raw)
        method = item['method']
        if method == 'initialize':
            if (home/'hold').exists():
                (home/'waiting').touch()
                wait_for((home/'release').exists)
            result = dict(protocolVersion=VERSION, capabilities={'tools': {}},
                          serverInfo=dict(name='fixture', version='1'))
        elif method == 'tools/list':
            result = dict(tools=[dict(name='echo', inputSchema={'type':'object'})])
        elif method in ('prompts/list', 'resources/list', 'resources/templates/list'):
            result = dict(prompts=[], resources=[], resourceTemplates=[])
        elif method == 'tools/call':
            text = item['params']['arguments']['text']
            with events.open('a') as log:
                print(json.dumps([item['id'], text]), file=log)
            if text == 'in progress':
                print(json.dumps(dict(jsonrpc='2.0', method='notifications/message',
                                      params=dict(level='info', data='ready'))), flush=True)
                continue
            result = dict(content=[dict(type='text', text=text)], isError=text == 'denied')
        elif method == 'notifications/cancelled':
            with events.open('a') as log:
                print(json.dumps([item['params']['requestId'], 'cancel']), file=log)
            continue
        elif method == 'ping':
            result = {}
        else:
            continue
        print(json.dumps(dict(jsonrpc='2.0', id=item['id'], result=result)), flush=True)


def send(job, method, params, number=None):
    item = dict(jsonrpc='2.0', method=method, params=params)
    if number is not None:
        item['id'] = number
    job.stdin.write((json.dumps(item) + '\n').encode())
    job.stdin.flush()


def read(job):
    assert select.select([job.stdout], [], [], 10)[0], 'No MCP reply'
    return json.loads(job.stdout.readline())


@contextmanager
def session(command):
    with subprocess.Popen(command, stdin=subprocess.PIPE, stdout=subprocess.PIPE, bufsize=0) as job:
        try:
            send(job, 'initialize', dict(protocolVersion=VERSION, capabilities={},
                                         clientInfo=dict(name='local-test', version='1')), 1)
            assert read(job)['result']['protocolVersion'] == VERSION
            send(job, 'notifications/initialized', {})
            yield job
            job.stdin.close()
            assert job.wait(timeout=8) == 0
        finally:
            if job.poll() is None:
                job.kill()


def exercise(home, client, full):
    command = [*client, 'lazy', '--name', 'sample', '--cache-dir', home/'cache',
               '--', sys.executable, '-B', Path(__file__).resolve(), '--serve', home]
    with session(command) as job:
        send(job, 'tools/list', {}, 2)
        assert read(job)['result']['tools'][0]['name'] == 'echo'
    assert list((home/'cache').glob('*.json'))
    (home/'hold').touch()
    with session(command) as job:
        def call(number, text):
            send(job, 'tools/call', dict(name='echo', arguments={'text': text}), number)
        call(7, 'withdrawn')
        wait_for((home/'waiting').exists)
        call('7', 'allowed')
        call(8, 'denied')
        if not full:
            send(job, 'notifications/cancelled', dict(requestId=7))
            send(job, 'notifications/cancelled', dict(requestId='unknown'))
            send(job, 'notifications/cancelled', dict(requestId=7))
        # The rejected ping proves the proxy read the cancellation before
        # initialization finished, without relying on a sleep.
        for _ in range(1024):
            send(job, 'notifications/roots/list_changed', {})
        if full:
            send(job, 'notifications/cancelled', dict(requestId=7))
            send(job, 'notifications/roots/list_changed', {})
        send(job, 'ping', {}, 10)
        barrier = read(job)
        assert barrier['id'] == 10 and 'too many requests' in barrier['error']['message']
        (home/'release').touch()
        delivered = []
        for _ in range(8):
            msg = read(job)
            if msg.get('id') == 11 and 'result' in msg:
                break
            delivered.append((msg.get('id'), msg['result']['isError']))
            if msg.get('id') == 8:
                send(job, 'ping', {}, 11)
        assert delivered == [('7', False), (8, True)], delivered
        call(9, 'in progress')
        assert read(job)['params']['data'] == 'ready'
        send(job, 'notifications/cancelled', dict(requestId=9))
        send(job, 'ping', {}, 12)
        assert read(job)['id'] == 12
    rows = [json.loads(s) for s in (home/'events').read_text().splitlines()]
    assert rows == [['7', 'allowed'], [8, 'denied'], [9, 'in progress'], [9, 'cancel']], rows
    print('PASS queued cancellation prevented delivery, other replies stayed ordered, '
          'live cancellation reached the server, full at cancellation', full)


if __name__ == '__main__':
    if sys.argv[1] == '--serve':
        serve(Path(sys.argv[2]))
    else:
        for full_queue in (False, True):
            with tempfile.TemporaryDirectory() as folder:
                exercise(Path(folder), sys.argv[1:], full_queue)
