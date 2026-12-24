"""Exercise the granted-tab MCP tool in a disposable Brave profile on an agent desk."""
import argparse
from contextlib import contextmanager
import hashlib
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
import json
import os
from pathlib import Path
import runpy
import select
import subprocess
import sys
import tempfile
import threading
import time

from action_learning_desktop import wait_for, workspace
from naming_model import request

Project = runpy.run_path(Path(__file__).resolve().parents[1] / 'bin/check-knowledge')['Project']
SHORTCUT = 'ctrl+shift+y'
TASK = 'Open the page that lists the changes in the most recent release.'
BRAVE = '/opt/brave-bin/brave'
FIXTURE = b"""<title>P3 fixture</title><h1>Project notes</h1>
<p>Desktop installation instructions.</p><form><p>Form content</p></form>
<a href="/plans">Subscription plans</a>
<a id="change" href="/done">Read the changelog</a>
<a href="/docs">Installation guide</a>
<script>addEventListener("keydown", e => {
    if (e.key === "x") document.getElementById("change").href = "/docs"
})</script>"""


class Site(BaseHTTPRequestHandler):
    def log_message(self, *args):
        pass

    def do_GET(self):
        self.server.visits.append(self.path)
        pages = {'/': FIXTURE, '/done': b'<title>Updates</title><h1>Version 7</h1>',
                 '/other': b'<title>Other</title><p>Other tab</p>'}
        page = pages.get(self.path, b'')
        self.send_response(200 if page else 404)
        self.send_header('Content-Type', 'text/html')
        self.send_header('Content-Length', str(len(page)))
        self.end_headers()
        self.wfile.write(page)


class Client:
    def __init__(self, proc):
        self.proc = proc

    def send(self, method, id=None, **params):
        msg = dict(jsonrpc='2.0', method=method, params=params)
        if id is not None:
            msg['id'] = id
        self.proc.stdin.write(json.dumps(msg).encode() + b'\n')
        self.proc.stdin.flush()

    def call(self, id, action, **fields):
        self.send('tools/call', id, name='shared_tab', arguments=dict(action=action, **fields))

    def read(self, id, timeout=5):
        if not select.select([self.proc.stdout], [], [], timeout)[0]:
            raise AssertionError(('No MCP response', id))
        msg = json.loads(self.proc.stdout.readline())
        assert msg['id'] == id, msg
        result = msg['result']
        assert not result.get('isError'), result
        return json.loads(result['content'][0]['text']) if 'content' in result else result


@contextmanager
def client(prefix, env):
    with subprocess.Popen([*prefix, 'mcp'], env=env, bufsize=0,
                          stdin=subprocess.PIPE, stdout=subprocess.PIPE) as proc:
        try:
            mcp = Client(proc)
            mcp.send('initialize', 1, protocolVersion='2025-06-18', capabilities={},
                     clientInfo=dict(name='browser-fixture', version='1'))
            assert 'tools' in mcp.read(1)['capabilities']
            mcp.send('notifications/initialized')
            yield mcp
        finally:
            proc.stdin.close()
            try:
                assert proc.wait(timeout=5) == 0
            except subprocess.TimeoutExpired:
                proc.kill()
                raise


def provider():
    """The model may select one visible label. The provider has no approval tool."""
    home = Path.home()
    config = json.loads((home/'fixture.json').read_text())
    prompt = sys.stdin.read().strip()
    assert prompt.endswith(TASK)
    with client(config['prefix'], os.environ) as mcp:
        mcp.call(2, 'snapshot')
        page = mcp.read(2)['untrustedPageContent']
        assert page['title'] == 'P3 fixture' and len(page['links']) == 3
        labels = [link['label'] for link in page['links']]
        model = config['model']
        if model:
            schema = dict(type='object', properties=dict(label=dict(type='string', enum=labels)),
                          required=['label'], additionalProperties=False)
            result = request('chat/completions', dict(
                model=model, temperature=0, max_tokens=32, stream=False,
                chat_template_kwargs=dict(enable_thinking=False),
                response_format=dict(type='json_schema', json_schema=dict(name='choice', strict=True, schema=schema)),
                messages=[dict(role='system', content='Select one link. Return a JSON object with its exact label in the label field.'),
                          dict(role='user', content=prompt + '\nLink labels ' + json.dumps(labels))]))
            choice = json.loads(result['choices'][0]['message']['content'])['label']
        else:
            choice = 'Read the changelog'
        link = page['links'][labels.index(choice)]
        (home/'choice').write_text(choice)
        mcp.call(3, 'follow', target=link['id'])
        status = mcp.read(3, 55)['status']
        print(f'{choice} ({status})')


class Check:
    def __init__(self, args, home, desk, site):
        self.dest = args.output.resolve()
        self.app = args.cli.absolute()
        self.model = request('models')['data'][0]['id'] if args.model else None
        self.site = site
        self.desk = desk
        self.url = f'http://127.0.0.1:{site.server_port}'
        self.home = home
        self.profile = home/'.config/BraveSoftware/Brave-Browser'
        self.prefix = [str(self.app), 'tool', 'browser']
        self.env = dict(HOME=str(home), PATH=os.environ['PATH'], LANG='C.UTF-8')
        self.checks = []
        self.times = {}
        installed = self.run('install', 'brave')
        self.extension = Path(installed.stdout.strip().split(' and select ')[1])
        assert self.extension.is_dir() and self.profile.is_dir()
        self.manifest = json.loads((self.extension/'manifest.json').read_text())

    def passed(self, name):
        self.checks.append(name)
        print('PASS', name, flush=True)

    def run(self, *args, check=True):
        return subprocess.run([*self.prefix, *args], capture_output=True, env=self.env,
                              text=True, timeout=9, check=check)

    def key(self, *keys):
        for key in keys:
            workspace('key', self.desk, key)
            time.sleep(.4)

    def shot(self, name):
        workspace('shot', self.desk, self.dest/(name+'.png'))

    def title(self, name):
        wait_for(lambda: name+' - Brave' in workspace('windows', self.desk))

    def launch(self):
        workspace('run', '--desk', self.desk, 'env', f'HOME={self.home}',
                  f'XDG_CONFIG_HOME={self.home}/.config', f'XDG_CACHE_HOME={self.home}/.cache',
                  BRAVE, f'--user-data-dir={self.profile}', '--ozone-platform=wayland',
                  '--no-first-run', '--no-default-browser-check', '--disable-background-networking',
                  '--load-extension='+str(self.extension), self.url+'/')
        self.title('P3 fixture')
        time.sleep(.85)
        self.revoked()

    def revoked(self):
        result = self.run('snapshot', check=False)
        assert result.returncode and 'share a tab' in result.stderr, result

    def snapshot(self, title='P3 fixture'):
        result = self.run('snapshot', check=False)
        assert not result.returncode, result.stderr
        page = json.loads(result.stdout)['untrustedPageContent']
        assert page['title'] == title and 'Form content' not in str(page), page
        return page

    def target(self):
        page = self.snapshot()
        assert page['headings'] == ['Project notes'] and len(page['links']) == 3, page
        return next(link['id'] for link in page['links'] if link['url'] == self.url+'/done')

    def pending(self):
        time.sleep(.4)
        result = self.run('snapshot', check=False)
        assert result.returncode and 'awaiting review' in result.stderr, result
        self.key(SHORTCUT)
        time.sleep(.3)

    def stale(self, target):
        result = self.run('follow', target, check=False)
        assert result.returncode and 'current snapshot' in result.stderr, result
        assert '/done' not in self.site.visits

    def refuse(self, mcp, expiry):
        target = self.target()
        mcp.call(2, 'follow', target=target)
        self.pending()
        self.shot('deny')
        self.key('Escape')
        self.pending()
        self.key('Return')
        assert mcp.read(2) == {'status':'denied'}
        self.stale(target)
        self.passed('Dismiss, default Deny and stale link rejection')
        target = self.target()
        mcp.call(3, 'follow', target=target)
        self.pending()
        started = time.monotonic()
        mcp.send('notifications/cancelled', requestId=3)
        mcp.send('ping', 4)
        assert mcp.read(4) == {}
        self.times['cancel_and_ping_ms'] = round((time.monotonic() - started)*1000, 2)
        time.sleep(.4)
        self.shot('withdrawn')
        self.key('Escape')
        self.stale(target)
        self.passed('Live cancellation and ping')
        if expiry:
            target = self.target()
            started = time.monotonic()
            mcp.call(5, 'follow', target=target)
            self.pending()
            assert mcp.read(5, 52) == {'status':'expired'}
            seconds = time.monotonic() - started
            assert 44.9 < seconds < 52, seconds
            self.times['expiry_s'] = round(seconds, 3)
            time.sleep(.5)
            self.shot('expired')
            self.key('Escape')
            self.stale(target)
            self.passed('Expiry without approval')

    def changed(self, mcp):
        target = self.target()
        mcp.call(6, 'follow', target=target)
        time.sleep(.4)
        self.key('x')
        self.pending()
        self.key('Tab', 'Return')
        assert mcp.read(6) == {'status':'changed'}
        self.shot('changed')
        self.revoked()
        self.key('Escape', 'ctrl+r')
        self.title('P3 fixture')
        self.key(SHORTCUT)
        self.target()
        assert '/docs' not in self.site.visits and '/done' not in self.site.visits
        self.passed('Changing the destination stops sharing')

    def separate_home(self):
        with tempfile.TemporaryDirectory(dir='/tmp') as other:
            result = subprocess.run([*self.prefix, 'snapshot'], env=dict(self.env, HOME=other),
                                    timeout=6, text=True, capture_output=True)
            assert result.returncode and 'share a tab' in result.stderr, result
        self.target()
        self.passed('Independent temporary home starts without a grant')

    def agent(self):
        project = Project(self.home, self.app)
        (self.home/'fixture.json').write_text(json.dumps(dict(prefix=self.prefix, model=self.model)))
        (self.home/'counter').write_text(f'#!{sys.executable}\nimport os, sys\n'
                                         f'os.execl(sys.executable, sys.executable, "-B", '
                                         f'{str(Path(__file__).resolve())!r}, "provider")\n')
        with subprocess.Popen([self.app, 'send', project.tid, TASK], cwd=project.root,
                              env=project.env, stdout=subprocess.PIPE, stderr=subprocess.PIPE) as turn:
            try:
                choice = self.home/'choice'
                wait_for(lambda: choice.exists() or turn.poll() is not None)
                if turn.poll() is not None:
                    raise AssertionError(turn.communicate())
                assert choice.read_text() == 'Read the changelog'
                self.pending()
                self.key('Tab')
                self.shot('approve')
                assert '/done' not in self.site.visits
                self.key('Return')
                output = turn.communicate(timeout=10)
                assert turn.returncode == 0, output
            finally:
                if turn.poll() is None:
                    turn.kill()
        messages = project.cli('messages', project.tid)
        assert 'Read the changelog (opened)' in messages, messages
        self.title('Updates')
        self.revoked()
        assert self.site.visits.count('/done') == 1
        assert '/plans' not in self.site.visits and '/docs' not in self.site.visits
        self.passed('P3 conversation, reviewed destination, one visit and grant ended')

    def lifecycle(self):
        self.key(SHORTCUT)
        self.snapshot('Updates')
        self.key('ctrl+t')
        workspace('type', self.desk, self.url+'/other')
        self.key('Return')
        self.title('Other')
        self.snapshot('Updates')
        self.key(SHORTCUT)
        self.snapshot('Other')
        self.key('ctrl+w')
        self.title('Updates')
        self.revoked()
        self.passed('Tab isolation, grant transfer and close')
        self.key(SHORTCUT)
        self.snapshot('Updates')
        self.close()
        self.launch()
        self.key(SHORTCUT)
        self.target()
        self.key(SHORTCUT)
        self.revoked()
        self.passed('Restart and manual stop')
        self.close()

    def close(self):
        self.key('ctrl+w')
        wait_for(lambda: 'brave-browser' not in workspace('windows', self.desk))
        wait_for(lambda: not (self.profile/'SingletonLock').is_symlink())

    def execute(self, expiry):
        self.launch()
        self.key(SHORTCUT)
        self.target()
        self.passed('Default shortcut, grant and visible content')
        self.separate_home()
        with client(self.prefix, self.env) as mcp:
            self.refuse(mcp, expiry)
            self.changed(mcp)
        self.agent()
        self.lifecycle()
        host = self.extension.parents[1]/'bin/omarchycode-browser'
        record = dict(checks=self.checks, model=self.model, extension=self.manifest['version'],
                      timing=self.times, approved_visits=self.site.visits.count('/done'),
                      host_sha256=hashlib.sha256(host.read_bytes()).hexdigest(),
                      browser=subprocess.check_output([BRAVE, '--version'], text=True).strip())
        (self.dest/'result.json').write_text(json.dumps(record, indent=2)+'\n')


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('output', type=Path)
    parser.add_argument('--cli', type=Path, default=Path.home()/'.local/bin/p3code')
    parser.add_argument('--expiry', action='store_true')
    parser.add_argument('--model', action='store_true', help='Choose with the local model on port 8082')
    args = parser.parse_args()
    args.output.mkdir(mode=0o700, parents=True, exist_ok=False)
    with tempfile.TemporaryDirectory(dir='/tmp') as tmp, ThreadingHTTPServer(('127.0.0.1', 0), Site) as site:
        site.visits = []
        threading.Thread(target=site.serve_forever, daemon=True).start()
        desk = workspace('new', 'p3-grant-'+str(os.getpid()))
        try:
            Check(args, Path(tmp), desk, site).execute(args.expiry)
        except Exception:
            workspace('shot', desk, args.output.resolve()/'failure.png')
            raise
        finally:
            workspace('close', desk)
            site.shutdown()


if __name__ == '__main__':
    if sys.argv[1:] == ['provider']:
        provider()
    else:
        main()
