"""Pair the phone app with a real gateway by its code, and use it."""
from pathlib import Path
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


def exercise(app, root):
    env = dict(OMARCHYCODE_KEEP='off', HOME=str(root), OMARCHYCODE_HOME=str(root), PATH=os.environ['PATH'])
    script = 'cat >/dev/null; printf ok'
    subprocess.check_call([app, 'provider', 'Sample', 'sh', '-c', script], env=env, cwd=root,
                          stdout=subprocess.DEVNULL)
    remote = app.with_name('omarchycode-remote')
    key = root / 'key'
    key.touch(mode=0o600)
    key.write_text(secrets.token_hex(32))
    gate = subprocess.Popen([remote, key, '--port', '0'], env=env, cwd=root, stderr=subprocess.PIPE, text=True)
    try:
        assert select.select([gate.stderr], [], [], 10)[0], 'Gateway timeout'
        started = time.monotonic()
        code = subprocess.check_output([remote, 'phone', 'control'], env=env, cwd=root, text=True, timeout=20)
        ready = time.monotonic() - started
        run = ['cargo', 'test', '--locked', '-q', '-p', 'omarchycode-phone', 'a_scanned_code_opens']
        subprocess.check_call(run, cwd=TREE, env=dict(os.environ, BOOCODE_PHONE_CODE=code.strip()), timeout=600)
        print(f'phone home: code ready in {ready:.1f} s')
    finally:
        gate.terminate()
        gate.wait(timeout=10)


if __name__ == '__main__':
    if reachable():
        with tempfile.TemporaryDirectory() as temp:
            exercise(Path(sys.argv[1]).resolve(strict=True), Path(temp))
    else:
        print('phone home: skipped, this computer has no private address')
