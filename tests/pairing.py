"""Exercise real QR images, two gateways and a receiver without Internet access."""
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
import http.client
import json
import os
import secrets
import select
import socket
import sqlite3
import subprocess
import sys
import tempfile
import urllib.parse

APP = Path(sys.argv[1]).resolve()


def decode(svg):
    assert svg.stat().st_mode & 0o777 == 0o600
    png = subprocess.check_output(['magick', svg, 'png:-'], timeout=12)
    return subprocess.check_output(['zbarimg', '--quiet', '--raw', '-'], input=png,
                                   stderr=subprocess.PIPE, timeout=12).decode().strip()


def cli(home, *args, data='', ok=True):
    run = subprocess.run([APP, *args], cwd=home, env=environment(home), input=data, text=True,
                         capture_output=True, timeout=12)
    if ok is not None:
        assert (run.returncode == 0) == ok, (args[0], run.stderr)
    return run


def environment(home):
    return dict(HOME=str(home), PBRAINCODE_HOME=str(home), PATH='/usr/bin:/bin')


def request(url, token, path, body=None):
    uri = urllib.parse.urlparse(url)
    assert uri.hostname == '127.0.0.1'
    conn = http.client.HTTPConnection(uri.hostname, uri.port, timeout=4)
    try:
        conn.request('GET' if body is None else 'POST', path,
                     None if body is None else json.dumps(body),
                     {'Authorization': 'Bearer ' + token, 'Content-Type': 'application/json'})
        res = conn.getresponse()
        data = res.read()
        return res.status, json.loads(data) if res.status == 200 else None
    finally:
        conn.close()


def exercise(root):
    home, receiver = root / 'host', root / 'receiver'
    home.mkdir()
    receiver.mkdir()
    key = home / 'key'
    key.write_text(secrets.token_hex(32))
    key.chmod(0o600)
    jobs = []

    def server(port='0', secret=key):
        job = subprocess.Popen([APP, 'remote', secret, '--port', str(port), '--sync', '--control'],
                               env=environment(home), cwd=home, stderr=subprocess.PIPE, text=True)
        jobs.append(job)
        line = job.stderr.readline().strip()
        assert line.startswith('Listening on 127.0.0.1:'), line
        return 'http://' + line.split()[-1]

    def invite(scope, first, *extra):
        svg = home / (secrets.token_hex(8) + '.svg')
        run = cli(home, 'remote', 'invite', key, scope, first, svg, *extra)
        raw = decode(svg)
        assert raw.startswith('pbraincode://pair#1~' + scope + '~')
        assert key.read_text() not in raw and raw.split('~')[3] not in run.stdout
        return raw

    try:
        lan, wan = server(), server()
        cli(home, 'settings', 'black')
        cli(home, 'remote', 'invite', key, 'control', 'http://192.168.1.2', home/'bad', ok=False)
        cli(home, 'remote', 'invite', key, 'sync', 'https://remote.test', home/'bad', ok=False)
        for scope in ('view', 'control'):
            _, _, workspace, ticket, _, _ = invite(scope, lan).split('~')
            claim = dict(workspace=workspace, scope=scope)
            assert request(lan, ticket, '/v1/workspace')[0] == 401
            assert request(lan, ticket, '/v2/pair', dict(claim, scope='sync'))[0] == 401
            code, grant = request(lan, ticket, '/v2/pair', claim)
            assert code == 200 and grant['key'] not in [ticket, key.read_text()]
            assert request(lan, ticket, '/v2/pair', claim)[0] == 401
            assert request(lan, grant['key'], '/v1/workspace')[1]['control'] == (scope == 'control')
            assert request(lan, grant['key'], '/v2/sync')[0] == 401
            if scope == 'view':
                assert request(lan, grant['key'], '/v1/thread', {})[0] == 401
        expired = invite('sync', lan)
        with sqlite3.connect(home/'pairing.db') as db:
            db.execute('UPDATE invitations SET deadline=unixepoch()-1')
        cli(receiver, 'remote', 'pair', 'expired', data=expired, ok=False)
        assert not (receiver/'expired').exists()

        with socket.socket() as trap:
            trap.bind(('127.0.0.1', 0))
            trap.listen()
            never = 'http://127.0.0.1:' + str(trap.getsockname()[1])
            raw = invite('sync', lan, never)
            with ThreadPoolExecutor(max_workers=2) as pool:
                results = list(pool.map(lambda name: cli(receiver, 'remote', 'pair', name,
                                                         data=raw, ok=None), ['one', 'two']))
            assert sum(r.returncode == 0 for r in results) == 1
            profile = next(p for p in (receiver/'one', receiver/'two') if p.exists())
            assert profile.stat().st_mode & 0o777 == 0o600
            grant = json.loads(profile.read_text())
            assert grant['secret'] not in raw
            assert request(lan, grant['secret'], '/v1/workspace')[0] == 401
            assert request(lan, grant['secret'], '/v1/run', {})[0] == 401
            cli(receiver, 'remote', 'sync', profile)
            assert json.loads(cli(receiver, 'settings').stdout)['theme'] == 'black'
            profile.write_text(json.dumps(dict(grant, workspace='0'*32)))
            cli(receiver, 'remote', 'sync', profile, ok=False)
            profile.write_text(json.dumps(grant))
            devices = cli(home, 'remote', 'devices').stdout.splitlines()
            assert len(devices) == 3
            cli(home, 'remote', 'revoke', devices[0].split()[0])
            cli(receiver, 'remote', 'sync', profile, ok=False)
            assert not select.select([trap], [], [], 0)[0], 'unexpected fallback connection'
        raw = invite('sync', lan, wan)
        jobs[0].terminate()
        jobs[0].wait(timeout=4)
        cli(receiver, 'remote', 'pair', 'backup', data=raw)
        cli(home, 'settings', 'light')
        cli(receiver, 'remote', 'sync', 'backup', '--prefer-remote')
        assert json.loads(cli(receiver, 'settings').stdout)['theme'] == 'light'
        other = home/'other'
        other.write_text(secrets.token_hex(32))
        other.chmod(0o600)
        server(urllib.parse.urlparse(lan).port, other)
        cli(receiver, 'remote', 'sync', 'backup', ok=False)
    finally:
        for job in jobs:
            if job.poll() is None:
                job.terminate()
                job.wait(timeout=5)


with tempfile.TemporaryDirectory() as folder:
    exercise(Path(folder))
print('QR decode, expiry, racing claims, scopes, identity, revocation, local preference and fallback passed')
