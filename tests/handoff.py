"""Inspect the exact history and attachments sent to a second, isolated provider."""
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile


def provider():
    prompt = sys.stdin.read()
    if Path(sys.argv[0]).name == 'source-fixture':
        if prompt.startswith('boundary '):
            _, symbol, size = prompt.split()
            print('first marker' + symbol * int(size) + 'latest marker', end='')
        else:
            print('source reply')
        return
    files = json.loads(os.environ.get('OMARCHYCODE_ATTACHMENTS', '[]'))
    data = [(f['name'], Path(f['path']).read_text()) for f in files]
    with Path('received.jsonl').open('a') as log:
        print(json.dumps({'prompt': prompt, 'files': data}), file=log)
    print('destination reply')


def exercise(binary, home):
    env = dict(OMARCHYCODE_KEEP='off', HOME=str(home), PBRAINCODE_HOME=str(home/'state'), LANG='C.UTF-8',
               PATH=str(home)+os.pathsep+os.environ['PATH'])
    project = home/'project'
    project.mkdir()
    log = project/'received.jsonl'

    def cli(*args):
        result = subprocess.run([binary, *args], env=env, cwd=project, capture_output=True,
                                text=True, check=True, timeout=15)
        return result.stdout.strip()

    for name in ('Source', 'Destination'):
        tool = home/(name.lower()+'-fixture')
        tool.write_text(f'#!{sys.executable}\n'+Path(__file__).read_text())
        tool.chmod(0o700)
        cli('provider', name, tool.name)

    source = cli('new', '1', 'Source')
    for i in range(20):
        cli('send', source, f'turn-{i:02d}')
    previous = home/'earlier.txt'
    previous.write_text('old file body')
    cli('send-file', source, str(previous), 'check the old file')
    source_rows = json.loads(cli('messages', source))
    assert len(source_rows) == 42
    branch = cli('handoff', source, 'Destination')
    rows = json.loads(cli('messages', branch))
    assert len(rows) == 42 and not log.exists()
    old = json.loads(cli('attachments', str(rows[-2]['id'])))
    assert len(old) == 1 and old[0]['name'] == previous.name
    fresh = home/'staged.txt'
    fresh.write_text('new file body')
    cli('send-file', branch, str(fresh), 'unsent until now')
    [received] = list(map(json.loads, log.read_text().splitlines()))
    assert received['files'] == [[fresh.name, 'new file body']]
    prompt = received['prompt']
    assert 'turn-04' not in prompt and 'turn-05' in prompt and 'turn-19' in prompt
    assert 'earlier.txt' not in prompt and 'old file body' not in prompt
    assert 'unsent until now' in prompt and 'check the old file' in prompt
    assert json.loads(cli('messages', source)) == source_rows
    print('PASS: 42 visible messages, 32 sent, only the new file shared on explicit send')

    labels = len('first markerlatest marker')
    for symbol, size, truncated in [('a', 8192-labels, False), ('é', 32768-labels, False),
                                    ('x', 32769-labels, True), ('🦜', 25000, True),
                                    ('🦜', 40000, True)]:
        wide = cli('new', '1', 'Source')
        cli('send', wide, f'boundary {symbol} {size}')
        child = cli('handoff', wide, 'Destination')
        cli('send', child, 'continue here')
        handoff = json.loads(log.read_text().splitlines()[-1])['prompt']
        assert 'latest marker' in handoff, f'Lost the newest reply. Received {len(handoff.encode())} bytes'
        history, current = handoff.split('\nCurrent request:\n')
        body = history.removeprefix('Conversation history for context:\n')
        assert len(body.encode()) <= 96 * 1024 and symbol in body and '\ufffd' not in body
        assert 'first marker' in body and current.strip() == 'continue here'
        assert ('omitted' in body) == truncated, (symbol, size, len(body))
        if not truncated:
            assert 'first marker' + symbol * size + 'latest marker' in body
    print('PASS: five UTF-8 boundaries kept both ends, with omission notices only on truncated replies')


if __name__ == '__main__':
    if Path(__file__).name.endswith('-fixture'):
        provider()
    else:
        with tempfile.TemporaryDirectory() as folder:
            exercise(Path(sys.argv[1]).resolve(strict=True), Path(folder))
