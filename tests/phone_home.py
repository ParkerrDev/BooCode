"""Pair the phone app with real gateways by their codes, and use it."""
from pathlib import Path
import json
import os
import secrets
import select
import socket
import subprocess
import sys
import tempfile
import time

TREE = Path(__file__).resolve().parent.parent


def reachable():
    """The app connects to private addresses only, never to this computer's loopback."""
    probe = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
    try:
        probe.connect(('10.255.255.255', 9))
        first, second = map(int, probe.getsockname()[0].split('.')[:2])
        return first == 10 or (first, second) == (192, 168) or (first == 172 and 16 <= second < 32) \
            or (first == 100 and 64 <= second < 128)
    except OSError:
        return False
    finally:
        probe.close()


class Computer:
    """A workspace of its own with a gateway that lets phones in."""

    def __init__(self, app, root):
        root.mkdir()
        self.root = root
        self.remote = app.with_name('omarchycode-remote')
        self.env = dict(OMARCHYCODE_KEEP='off', HOME=str(root), OMARCHYCODE_HOME=str(root), PATH=os.environ['PATH'])
        script = 'cat >/dev/null; printf ok'
        subprocess.check_call([app, 'provider', 'Sample', 'sh', '-c', script], env=self.env, cwd=root,
                              stdout=subprocess.DEVNULL)
        key = root / 'key'
        key.touch(mode=0o600)
        key.write_text(secrets.token_hex(32))
        self.gate = subprocess.Popen([self.remote, key, '--port', '0'], env=self.env, cwd=root,
                                     stderr=subprocess.PIPE, text=True)
        assert select.select([self.gate.stderr], [], [], 10)[0], 'Gateway timeout'

    def code(self):
        return subprocess.check_output([self.remote, 'phone', 'control'], env=self.env, cwd=self.root, text=True,
                                       timeout=20).strip()

    def computers(self):
        path = self.root / 'computers.json'
        return json.loads(path.read_text()) if path.exists() else []

    def close(self):
        self.gate.terminate()
        self.gate.wait(timeout=10)


def phone(test, **codes):
    run = ['cargo', 'test', '--locked', '-q', '-p', 'omarchycode-phone', test]
    subprocess.check_call(run, cwd=TREE, env=dict(os.environ, **codes), timeout=600)


def exercise(app, root):
    one = Computer(app, root / 'one')
    try:
        started = time.monotonic()
        code = one.code()
        ready = time.monotonic() - started
        phone('a_scanned_code_opens', BOOCODE_PHONE_CODE=code)
        other = Computer(app, root / 'other')
        try:
            phone('two_scanned_codes', BOOCODE_PHONE_CODE=one.code(), BOOCODE_OTHER_CODE=other.code())
            met = one.computers() + other.computers()
            assert len(met) == 1 and met[0]['auto'], 'the phone did not introduce the computers'
        finally:
            other.close()
        print(f'phone home: code ready in {ready:.1f} s, two computers met')
    finally:
        one.close()


if __name__ == '__main__':
    if reachable():
        with tempfile.TemporaryDirectory() as temp:
            exercise(Path(sys.argv[1]).resolve(strict=True), Path(temp))
    else:
        print('phone home: skipped, this computer has no private address')
