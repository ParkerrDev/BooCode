"""Exercise Linux user service refresh with isolated stores and a recording systemctl.

The installed helper is a thin call to `omarchycode refresh-watchers`, so this
runs the CLI's own checks against real watcher processes."""
import fcntl
import os
from pathlib import Path
import shutil
import signal
import subprocess
import sys
import tempfile
import time

ROOT = Path(__file__).resolve().parents[1]
SYSTEMCTL = r'''
import fcntl, os, signal, sys, time
from pathlib import Path
assert sys.argv[1] == '--user'
root = Path.home()
operation, unit = sys.argv[2], sys.argv[3]
kind = os.environ['KIND']
if unit != 'pbraincode-' + kind + '.service':
    sys.exit(1)
if operation == 'show':
    for value in (root/'properties').read_text().splitlines():
        print(value)
elif operation == 'try-restart':
    for name in os.environ['LOCKS'].split():
        with (root/'store'/name).open('rb') as lock:
            try:
                fcntl.flock(lock, fcntl.LOCK_EX|fcntl.LOCK_NB)
            except BlockingIOError:
                continue
            sys.exit('Missing lock for ' + name)
    # Emulate systemd retiring this fixture. The replacement must get its
    # first poll before the restart command returns.
    os.kill(int(os.environ['FIXTURE_PID']), signal.SIGKILL)
    for name in os.environ['LOCKS'].split():
        with (root/'store'/name).open('rb') as lock:
            for _ in range(100):
                try:
                    fcntl.flock(lock, fcntl.LOCK_EX|fcntl.LOCK_NB)
                    break
                except BlockingIOError:
                    time.sleep(0.005)
            else:
                sys.exit('Missed first poll for ' + name)
    with (root/'calls').open('a') as log:
        print(unit, file=log)
else:
    sys.exit('unexpected action')
'''


def exercise(home, helper, kind, locks, source):
    binary = home/'.local/bin'
    binary.mkdir(parents=True)
    cli = binary/'omarchycode'
    shutil.copy2(source, cli)
    alias = binary/'tasto'
    alias.symlink_to(cli.name)
    unit = 'pbraincode-' + kind + '.service'
    service = home/'.local/share/systemd/user'/unit
    service.parent.mkdir(parents=True)
    folder = 'omarchy/maintenance' if kind == 'upstream' else 'omarchy'
    shutil.copyfile(ROOT/folder/unit, service)
    state = home/'store'
    state.mkdir()
    gh = home/'gh'
    gh.write_text('#!/bin/sh\nexit 1\n')
    gh.chmod(0o700)
    stub = home/'systemctl'
    stub.write_text(f'#!{sys.executable}\n' + SYSTEMCTL)
    stub.chmod(0o700)
    env = dict(HOME=str(home), PATH=f'{home}:/usr/bin:/bin', KIND=kind, LOCKS=' '.join(locks))
    events = home/'calls'
    events.touch()
    with subprocess.Popen([alias, kind, 'watch'], env=dict(env, PBRAINCODE_HOME=str(state)),
                          stderr=subprocess.DEVNULL) as worker:
        try:
            env['FIXTURE_PID'] = str(worker.pid)
            for _ in range(120):
                if all((state/name).is_file() for name in locks):
                    break
                time.sleep(0.05)
            assert all((state/name).is_file() for name in locks) and worker.poll() is None
            time.sleep(0.2)
            worker.send_signal(signal.SIGSTOP)
            def run(**overrides):
                props = dict(ActiveState='active', MainPID=worker.pid, DropInPaths='', FragmentPath=service)
                (home/'properties').write_text(''.join(f'{k}={v}\n' for k,v in (props | overrides).items()))
                result = subprocess.run([helper], env=env, timeout=10, capture_output=True, text=True)
                assert not result.returncode, result.stderr
                return events.read_text().splitlines()

            assert not run(), 'a current process should keep running'
            cli.unlink()
            shutil.copy2(source, cli)
            assert not run(ActiveState='inactive')
            assert not run(DropInPaths='/custom.conf')
            assert not run(FragmentPath=home/'other.service')
            assert not run(MainPID=0)
            for name in locks:
                with (state/name).open('rb') as lock:
                    fcntl.flock(lock, fcntl.LOCK_EX|fcntl.LOCK_NB)
                    assert not run(), f'interrupted {name}'
            assert run() == [unit], 'idle service still on the old executable'
            assert worker.wait(timeout=3) == -signal.SIGKILL
        finally:
            worker.kill()
            worker.wait(timeout=3)


if __name__ == '__main__':
    # tests/watchers.py [HELPER [CLI]]. The helper only calls the CLI it finds in HOME.
    helper = Path(sys.argv[1]).resolve() if sys.argv[1:] else ROOT/'bin/refresh-watchers'
    source = Path(sys.argv[2]).resolve(strict=True) if sys.argv[2:] else ROOT/'target/release/omarchycode'
    with tempfile.TemporaryDirectory() as temp:
        exercise(Path(temp)/'reviews', helper, 'upstream', ['upstream.lock', 'ports.lock'], source)
        exercise(Path(temp)/'alerts', helper, 'alerts', ['actions.lock', 'reviews.lock'], source)
    print('PASS current, inactive, custom and busy services stayed put, both idle old services refreshed under lock')
