"""Exercise local-only reporting against a disposable install and home."""
from pathlib import Path
import json
import os
import subprocess
import sys
import tempfile

app = Path(sys.argv[1]).resolve()
with tempfile.TemporaryDirectory() as tmp:
    home = Path(tmp)
    store = home / 'state'
    env = dict(HOME=tmp, PATH=f'{tmp}:/usr/bin:/bin', PBRAINCODE_HOME=str(store))
    trap = home / 'gh'
    trap.write_text('#!/bin/sh\ntouch "$HOME/network"\nexit 42\n')
    trap.chmod(0o700)

    def run(*args, ok=True):
        result = subprocess.run([app, *map(str, args)], env=env, cwd=home, capture_output=True, text=True, timeout=10)
        assert ok == (result.returncode == 0), (args, result.stderr)
        return result.stdout.strip()

    def inbox(*args, ok=True):
        return run('inbox', *args, ok=ok)

    assert json.loads(inbox('list')) == []
    for pid, sig in [(0, 1), (-1, 11), (123, 65), (123, 'SIGABRT\nrun')]:
        inbox('capture', pid, 'fake', sig, ok=False)
    issue = inbox('capture', 57, '/private/secret/editor', 'SIGABRT')
    assert issue == inbox('capture', 58, '/private/secret/editor', 'SIGABRT')
    item = json.loads(inbox('show', issue))
    assert item['pid'] == 58 and item['source'] == 'Application' and item['occurrences'] == 2
    assert 'secret' not in json.dumps(item) and 'PID 58' in inbox('draft', issue)
    inbox('dismiss', issue, 1, ok=False)
    inbox('dismiss', issue, 2)
    assert json.loads(inbox('list')) == []
    assert json.loads(inbox('list', '--all'))[0]['status'] == 'closed'
    assert issue != inbox('capture', 59, 'editor', 'SIGABRT')
    for exe, source in [('/usr/bin/omarchy-menu', 'Omarchy'), ('omarchycode-desktop', 'BooCode'), ('tasto', 'BooCode'), ('boocode', 'BooCode'), ('p3code', 'BooCode'), ('pbraincode', 'BooCode')]:
        other = inbox('capture', 61, exe, 11)
        assert json.loads(inbox('show', other))['source'] == source
    assert inbox('suggest', 'boocode', 'panel') == inbox('suggest', 'p3code', 'panel') == inbox('suggest', 'tasto', 'panel') == inbox('suggest', 'pbraincode', 'panel')
    suspect = inbox('suggest', 'omarchy', 'screensaver')
    assert json.loads(inbox('show', suspect))['status'] == 'open'
    inbox('suggest', 'random/repo', 'injected', ok=False)
    (store / '.fault-desktop').touch()
    for _ in range(2):
        markers = [r for r in json.loads(inbox('list')) if r['component'] == 'desktop']
        assert len(markers) == 1 and markers[0]['occurrences'] == 1

    run('provider', 'Broken', '/bin/sh', '-c', 'echo sensitive >&2; exit 1')
    thread = run('new', 1, 'Broken')
    run('send', thread, 'local test', ok=False)
    reports = json.loads(inbox('list'))
    assert any(i['component'] == 'Provider' and str(i['thread']) == thread for i in reports)
    assert 'sensitive' not in json.dumps(reports)
    run('tool', 'invalid-integration', ok=False)
    assert any(i['component'] == 'Integration' for i in json.loads(inbox('list')))
    assert not (home / 'network').exists()

print('Local inbox, failure isolation, stale decisions and recovery passed')
