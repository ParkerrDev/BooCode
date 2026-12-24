"""Run a local Grok protocol fixture through the actual phone gateway."""
from pathlib import Path
from phone_review import observe, serve
import os
import shutil
import subprocess
import sys
import tempfile


def check(app, path):
    stub = path/'grok'
    shutil.copyfile(Path(__file__).with_name('provider-fixture.py'), stub)
    stub.chmod(0o700)
    env = dict(OMARCHYCODE_KEEP='off', HOME=str(path/'data'), PATH=str(path)+os.pathsep+os.environ['PATH'],
               OMARCHYCODE_HOME=str(path/'data'))

    def cli(*args):
        return subprocess.check_output([app, *args], env=env, cwd=path, text=True, timeout=10).strip()

    cli('harness', 'access', 'project')
    cli('provider', 'TestGrok', 'grok', '--prompt-file', '/dev/stdin')
    thread = cli('new', '1', 'TestGrok')
    cli('model', thread, 'test-id', 'low')
    with serve(app, path, env, True) as gateway:
        previous = None
        for prompt in ('review tool', 'end early', 'decline review tool', 'try again'):
            gateway('run', dict(id=int(thread), body=prompt), 202)
            if prompt.endswith('review tool'):
                current = observe(gateway, thread, True)
                ask = current['activity']['review']
                assert 'Edit sample.txt' in ask['what']
                allow = prompt == 'review tool'
                if previous:
                    gateway('decision', previous, 409)
                    gateway('decision', {**previous, 'turn':current['turn']}, 409)
                previous = dict(id=int(thread), turn=current['turn'], ticket=ask['ticket'], allow=allow)
                gateway('decision', previous)
            final = observe(gateway, thread, False)
            message = final['messages'][-1]
            if prompt == 'end early':
                assert not final['succeeded'] and message['role'] == 'error'
                assert 'Grok ended without a reply' in message['body']
            else:
                assert final['succeeded'] and message['body'] == 'received'
        assert len(final['messages']) == 8
        for case, error in (
            ('preamble', 'without a final reply'),
            ('failed', 'failed tool'),
            ('disconnected', 'disconnected'),
            ('pending', 'unfinished tool'),
            ('limit', 'max_tokens'),
            ('twice', 'without a final reply'),
            ('empty review tool', 'without a final reply'),
            ('complete', None),
        ):
            gateway('run', dict(id=int(thread), body='Grok case ' + case), 202)
            if case == 'empty review tool':
                page = observe(gateway, thread, True)
                assert page['activity']['preview'].rstrip() == 'I need to edit a file.'
                gateway('decision', dict(id=int(thread), turn=page['turn'],
                        ticket=page['activity']['review']['ticket'], allow=True))
            final = observe(gateway, thread, False)
            message = final['messages'][-1]
            if error:
                assert not final['succeeded'] and message['role'] == 'error', (case, message)
                assert error in message['body'], (case, message)
            else:
                assert final['succeeded'] and message['role'] == 'assistant'
                assert message['body'] == 'exact reply', message
    for case in ('preamble', 'disconnected', 'limit', 'complete'):
        run = subprocess.run([app, 'send', thread, 'Grok case ' + case],
                             env=env, cwd=path, text=True, capture_output=True, timeout=10)
        succeeded = case == 'complete'
        assert (run.returncode == 0) == succeeded, (case, run)
        assert run.stdout == ('exact reply\n' if succeeded else ''), (case, run)


if __name__ == '__main__':
    with tempfile.TemporaryDirectory() as temp:
        check(Path(sys.argv[1]).resolve(), Path(temp))
    print('PASS Grok fixture, one-time approval and denial, stale turn, tool boundaries, interrupted turns, final output and recovery')
