"""Check discovery with the same command, two fresh profiles and a shared cache root."""
import json
import os
from pathlib import Path
import sys
import tempfile
from unittest.mock import patch

from starting import VERSION, read, send, session


def serve(home):
    with (home/'starts').open('a') as output:
        print(os.environ['FIXTURE_TOOL'], file=output)
    for line in sys.stdin:
        message = json.loads(line)
        if 'id' not in message:
            continue
        if message['method'] == 'initialize':
            result = dict(protocolVersion=VERSION, capabilities={'tools': {}},
                          serverInfo=dict(name='profile-test', version='1'))
        elif message['method'] == 'tools/list':
            result = dict(tools=[dict(name=os.environ['FIXTURE_TOOL'], inputSchema={'type':'object'})])
        else:
            result = dict(prompts=[], resources=[], resourceTemplates=[])
        print(json.dumps(dict(jsonrpc='2.0', id=message['id'], result=result)), flush=True)


def verify(home, client, key):
    command = [*client, 'lazy', '--name', 'catalog', '--', sys.executable, '-B',
               Path(__file__).resolve(), '--serve', home]
    cache = home/'cache'
    for name in ['first', 'second']:
        (home/name).mkdir()
    for account, tool in [('first','first'), ('second','second'),
                          ('first','unexpected'), ('second','unexpected')]:
        env = {'HOME':str(home), 'XDG_CACHE_HOME':str(cache), key:str(home/account),
               'PATH':'/usr/bin:/bin', 'FIXTURE_TOOL':tool}
        with patch.dict(os.environ, env, clear=True), session(command) as job:
            send(job, 'tools/list', {}, 2)
            result = read(job)['result']
            assert [t['name'] for t in result['tools']] == [account], result
    assert (home/'starts').read_text().splitlines() == ['first','second']
    records = list(cache.rglob('*.json'))
    assert len({path.parent for path in records}) == len(records) == 2
    assert all(path.stat().st_mode & 0o077 == 0 for path in records)
    print('PASS', key, 'two tool catalogs, two starts, two cache hits, owner-only files')


if __name__ == '__main__':
    if sys.argv[1] == '--serve':
        serve(Path(sys.argv[2]))
    else:
        for variable in ('CODEX_HOME', 'CLAUDE_CONFIG_DIR', 'GROK_HOME'):
            with tempfile.TemporaryDirectory() as folder:
                verify(Path(folder), sys.argv[1:], variable)
