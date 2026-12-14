"""Run the iOS simulator against installed Omarchy and Mac clients in temporary homes."""
import json
import os
from pathlib import Path
import re
import secrets
import select
import subprocess
import sys
import tempfile
import time

from paired_recovery import APP, Workspace, draft_set, drafts, invitation, stop, tunnel, versions


BUNDLE = 'dev.parkerr.OmarchyCode.Rune'
PAIRING = 'Open the pairing QR on your computer'


def simulator(command, *args):
    run = subprocess.run(['simbox', 'native', command, 'iphone18max', *args],
                         capture_output=True, text=True, timeout=30)
    if run.returncode:
        raise RuntimeError(f'Simulator failed to {command}')
    return run.stdout


def see(pattern):
    for _ in range(40):
        tree = simulator('snapshot', '--text')
        if f'front {BUNDLE}' in tree:
            match = re.search(pattern, tree, re.MULTILINE)
            if match:
                return match, tree
        time.sleep(.2)
    raise RuntimeError(f'Missing phone control or label {pattern}')


def tap(key):
    match, _ = see(r'^(@e\d+) .+ id=' + re.escape(key) + r' (?!\[disabled\])')
    simulator('tap', match.group(1))


def connect(server, key, port, thread=2):
    qr = server.root / ('phone-' + secrets.token_hex(4) + '.svg')
    server.cli('remote', 'invite', key, 'control', f'http://127.0.0.1:{port}', qr)
    png = subprocess.check_output(['magick', qr, 'png:-'], timeout=10)
    link = subprocess.check_output(['zbarimg', '--quiet', '--raw', '-'], input=png,
                                   stderr=subprocess.PIPE, timeout=10)
    see(PAIRING)
    simulator('open-url', link.decode().strip())
    for _ in range(5):
        marker, tree = see('Open in “P3 Code”[?]|id=pair ')
        if marker.group(0) == 'id=pair ':
            break
        button = re.search(r'^(@e\d+) button "Open" ', tree, re.MULTILINE)
        if button:
            time.sleep(.6)
            simulator('tap', button.group(1))
    see('Pair for control access')
    tap('pair')
    if thread is not None:
        tap(f'thread-{thread}')
        see('id=draft ')


def type_message(body):
    tap('draft')
    # On a cold launch the Rune field can appear before iOS attaches
    # the keyboard. Give focus a moment to settle and type only once.
    time.sleep(.5)
    simulator('type', body, '--keys')
    see('value="' + re.escape(body) + '" id=draft ')


def phone_rows(*expected):
    tap('catalog')
    tap('project-drafts')
    _, tree = see(r'id=draft-' + str(len(expected) - 1) + ' ')
    rows = re.findall(r'^@e\d+ button "([^"]+)" id=draft-\d+ ', tree, re.MULTILINE)
    assert sorted(rows) == sorted(expected), (rows, expected)
    assert tree.count('"Parallel edit"') == (len(expected) if len(expected) > 1 else 0)
    tap('back')
    see('value="Private" id=draft ')
    return sorted(rows)


def start(server, key, port, mode='--sync'):
    job = subprocess.Popen([APP, 'remote', key, mode, '--control', '--port', str(port)],
                           cwd=server.root, env=server.env, stderr=subprocess.PIPE, text=True)
    try:
        assert select.select([job.stderr], [], [], 10)[0]
        address = job.stderr.readline().strip()
        assert address.startswith('Listening on 127.0.0.1:')
        return job, int(address.rsplit(':', 1)[1])
    except BaseException:
        stop(job)
        raise


def shared(server, host):
    build = versions()
    key = server.root / 'key'
    key.write_text(secrets.token_hex(32))
    assert int(server.cli('new', '2', 'Echo')) == 2
    ports = (35000 + secrets.randbelow(15000), 50000 + secrets.randbelow(10000))
    job, port = start(server, key, 0)
    try:
        connect(server, key, port)
        type_message('first')
        tap('catalog')
        tap('save-draft')
        see('id=draft-0 ')
        original = draft_set(server, 'first')['first']
        tap('back')
        type_message('Private')
        time.sleep(.85)
        with tunnel(server.root, host, port, ports, '--draft-peer') as (exchange, switch):
            exchange(invitation(server, key, ports), 'ready')
            stop(job)
            simulator('launch', BUNDLE, '--terminate')
            see(PAIRING)
            drafts(server, 'edit', original, body='Linux offline')
            exchange('edit', 'edited')
            job, _ = start(server, key, port)
            exchange('interrupt', 'interrupted')
            both = draft_set(server, 'Linux offline', 'Mac offline')
            stop(job)
            switch(1)
            job, _ = start(server, key, port)
            assert json.loads(exchange('resume')) == both
            connect(server, key, port)
            observed = [phone_rows(*both)]
            exchange('remove', 'removed')
            draft_set(server, 'Mac offline')
            observed.append(phone_rows('Mac offline'))
            restored = json.loads(exchange('undo'))
            assert draft_set(server, *both) == restored
            observed.append(phone_rows(*restored))
            drafts(server, 'edit', restored['Mac offline'], body='newer')
            result = json.loads(exchange('race'))
            final = draft_set(server, 'Linux offline', 'newer')
            assert result.pop('final') == final and versions() == build
            observed.append(phone_rows(*final))
        tap('back')
        tap('back')
        tap('disconnect')
        see(PAIRING)
        messages = json.loads(server.cli('messages', '2'))
        prompts = json.loads(server.cli('prompts'))
        assert not messages and not prompts
        result.update(linux=build, phone='iOS simulator', phone_save=True, private_restored=True,
                      phone_rows=observed, messages=len(messages), prompts=len(prompts))
        return result
    finally:
        stop(job)


if __name__ == '__main__':
    if len(sys.argv) != 2 or not __debug__:
        sys.exit('usage: python3 -B tests/phone_trio.py SSH_HOST (assertions required)')
    os.umask(0o077)
    with tempfile.TemporaryDirectory() as folder:
        print(json.dumps(shared(Workspace(Path(folder), 'Linux'), sys.argv[1]), indent=2))

