"""Use real capture and open commands. Capture notification and desktop arguments locally."""
import json
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile

cli = Path(sys.argv[1]).resolve(strict=True)
source = Path(sys.argv[2] if len(sys.argv) > 2 else 'omarchy/crash/omarchy-notification-send')

with tempfile.TemporaryDirectory(dir="/var/tmp") as folder:
    home = Path(folder)
    tools = home/'.local/bin'
    tools.mkdir(parents=True)
    app = tools/'omarchycode'
    shutil.copy2(cli, app)
    env = dict(HOME=folder, PATH='/usr/bin:/bin', PBRAINCODE_HOME=str(home/'state'))
    notify = home/'notify'
    desktop = tools/'omarchycode-desktop'
    route = home/'route'
    notify.write_text('#!/bin/sh\nprintf "%s\\0" "$@"\n')
    desktop.write_text('#!/bin/sh\nprintf "%s\\0" "$PBRAINCODE_INBOX" "$OMARCHYCODE_DRAFT"\n')
    assert source.read_text().count('/usr/bin/omarchy-notification-send') == 2
    route.write_text(source.read_text().replace('/usr/bin/omarchy-notification-send', str(notify)))
    for tool in [notify, desktop, route]:
        tool.chmod(0o700)

    def call(*args):
        result = subprocess.run(args, cwd=home, env=env, check=True, timeout=6, capture_output=True)
        return result.stdout.decode().removesuffix('\0').split('\0')

    fake = tools/'coredumpctl'
    fake.write_text('#!/bin/sh\n[ "$1" = info ] && printf "           PID: %s (app)\\n       Message: Stack trace of thread 1:\\n" "$2"\nexit 0\n')
    fake.chmod(0o700)
    env['PATH'] = f'{tools}:/usr/bin:/bin'

    def alert(pid, path):
        args = call(route, 'Crash report', 'Diagnose', '--exec', 'omarchy-agent-crash',
                    str(pid), 'app --test', path, '11')
        assert args[:4] == ['Crash report','Diagnose','--exec',str(app)], args
        assert args[4:] == ['diagnose', str(pid), 'app --test', path, '11'], args
        return args[3:]

    for args in [['other','--exec','keep'], ['--exec','omarchy-agent-crash','x','app','path','11']]:
        assert call(route, *args) == args
    first = alert(843, '/opt/example/file name')
    alert(843, '/opt/example/second')
    reports = json.loads(call(app, 'inbox', 'list')[0])
    assert len(reports) == 2, 'each crash still leaves a local record'
    inbox, draft = call(*first)
    assert not inbox, 'the click opened the reports window instead of a draft'
    assert draft.startswith('A process crashed on this Omarchy machine and I want to know why.\n'), draft
    for line in ['  process:  app --test', '  PID:      843', '  binary:   /opt/example/file name',
                 '  signal:   11', 'Use the omarchy-diagnose-crash skill',
                 'Logs from coredumpctl info:', 'Stack trace of thread 1:']:
        assert line in draft, (line, draft)
    failed = home/'unavailable'
    failed.write_text('not a database directory')
    env['PBRAINCODE_HOME'] = str(failed)
    unsaved = alert(732, '/opt/example/not captured')
    assert 'PID:      732' in call(*unsaved)[1], 'a failed record must not block the draft'
    env['P3_KERN_DESKTOP'] = str(desktop)
    alert(843, '/opt/example/without store')
    workspace = home / 'store with spaces'
    workspace.mkdir()
    env['P3_KERN_WORKSPACE'] = str(workspace)
    env['PBRAINCODE_HOME'] = str(home / 'state')
    original = call(app, 'inbox', 'list')
    facts = ['843', 'app --test', '/opt/example/file name', 'SIGABRT']
    routed = call(route, 'Crash', '--exec', 'omarchy-agent-crash', *facts)
    assert routed == ['Crash', '--exec', str(desktop), '--workspace', str(workspace), '--diagnose', *facts]
    assert call(route, 'other', '--exec', 'keep') == ['other', '--exec', 'keep']
    # An opted-in workspace never falls back to a second capture,
    # including when build/store is unavailable or fails.
    assert call(app, 'inbox', 'list') == original
    writer = tools / 'build/store'
    writer.parent.mkdir()
    writer.write_text('#!/bin/sh\nprintf "%s\\0" "$@" > "$HOME/attempt"\nexit 2\n')
    writer.chmod(0o700)
    assert call(route, 'Crash', '--exec', 'omarchy-agent-crash', *facts) == routed
    attempt = home / 'attempt'
    assert attempt.read_bytes().decode().split('\0') == [str(workspace), 'capture-crash', '843',
                                                       facts[2], facts[3], '']
    assert call(app, 'inbox', 'list') == original
    attempt.unlink()
    # Existing relative paths are not opt-ins, even in the working directory.
    env['P3_KERN_WORKSPACE'] = workspace.name
    alert(846, '/opt/example/relative workspace')
    env['P3_KERN_WORKSPACE'] = str(workspace)
    env['P3_KERN_DESKTOP'] = str(desktop.relative_to(home))
    alert(847, '/opt/example/relative executable')
    assert not attempt.exists()
    assert len(json.loads(call(app, 'inbox', 'list')[0])) == 4
    env['P3_KERN_DESKTOP'] = 'missing'
    alert(843, '/opt/example/bad executable')
    print('PASS the click puts Omarchy\'s crash prompt and its logs in a draft, records stay local')
