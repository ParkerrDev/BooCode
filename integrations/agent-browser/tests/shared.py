"""Run from the repository root inside a disposable agent-ws desk."""
import json
import os
from pathlib import Path
import subprocess
import tempfile
import time
import sys
import threading
from http.server import BaseHTTPRequestHandler, HTTPServer

ROOT = Path.cwd()
BIN = ROOT / 'integrations/target/release/agent-browser'
EXT = ROOT / 'integrations/agent-browser/extension/dist'
DESK = sys.argv[1]
RUNTIME = Path(os.environ['XDG_RUNTIME_DIR'])
SIG = (RUNTIME / 'agent-ws/desks' / DESK / 'instance').read_text().strip()
assert SIG and SIG != os.environ.get('HYPRLAND_INSTANCE_SIGNATURE')


class Site(BaseHTTPRequestHandler):
    def log_message(self, *args):
        pass

    def do_GET(self):
        self.send_response(200)
        if self.path == '/signin':
            self.send_header('Set-Cookie', 'fixture=1; Path=/; Max-Age=86400; HttpOnly')
        self.end_headers()
        label = b'welcome' if 'fixture=1' in self.headers.get('Cookie','') else b'guest'
        self.wfile.write(b'<title>Fixture</title><p>' + label +
                         b'</p><input id="input"><button onclick="this.textContent=document.querySelector(\'#input\').value">Go</button>')


def run(tmp, port):
    url = f'http://127.0.0.1:{port}'
    cfg = tmp / '.config'
    profile = cfg / 'BraveSoftware/Brave-Browser'
    hosts = profile / 'NativeMessagingHosts'
    hosts.mkdir(parents=True)
    runtime = tmp / 'runtime'
    runtime.mkdir()
    wrapper = tmp / 'native'
    wrapper.write_text(f'#!/bin/sh\nexport XDG_RUNTIME_DIR={runtime}\nexec {BIN} "$@"\n')
    wrapper.chmod(0o700)
    host = 'dev.agent_browser.host'
    (hosts / (host+'.json')).write_text(json.dumps(dict(name=host, path=str(wrapper),
        description='test',type='stdio',allowed_origins=['chrome-extension://nmppkgcefhcjfggnokohnhjiaifikncc/'])))
    env = dict(os.environ, HOME=str(tmp),XDG_RUNTIME_DIR=str(runtime),HYPRLAND_INSTANCE_SIGNATURE=SIG)
    hypr = tmp / 'hyprctl'
    hypr.write_text(f'#!/bin/sh\nexport XDG_RUNTIME_DIR={RUNTIME}\nexec /usr/bin/hyprctl -i {SIG} "$@"\n')
    hypr.chmod(0o700)
    env['PATH'] = str(tmp) + ':' + env['PATH']

    def call(cmd, p=None, ok=True):
        r = subprocess.run([BIN,'call',cmd,json.dumps(p or {})],env=env,text=True,capture_output=True,timeout=15)
        if not r.stdout:
            raise RuntimeError(r.stderr)
        reply = json.loads(r.stdout)
        if ok is not None:
            assert reply['ok'] == ok, (cmd,reply.get('error'))
        return reply.get('result')

    def wait(name):
        for _ in range(90):
            if (runtime/'agent-browser'/name).exists():
                return
            time.sleep(.1)
        raise RuntimeError(name)

    def check():
        assert call('tabs')['tabs'] == []
        tab = call('tab_open',{'url':url+'/test'})['tab']['id']
        print('opened',flush=True)
        call('wait_for',{'tab':tab,'text':'welcome','timeout_ms':3000})
        call('tab_info',{'tab':1_000_000},False)
        assert call('forms',{'tab':tab})['outside_forms'][0]['selector'] == '#input'
        assert 'debugging' not in call('tab_info',{'tab':tab})['tab']
        call('cdp',{'tab':tab,'method':'Page.enable'},False)
        doc = call('snapshot',{'tab':tab})
        assert 'Go' in doc['snapshot']
        button = doc['snapshot'].split('"Go" [ref=')[1].split(']')[0]
        call('fill',{'tab':tab,'selector':'#input','value':'works'})
        call('click',{'tab':tab,'ref':button})
        assert 'works' in call('text',{'tab':tab})['text']
        result = call('screenshot',{'tab':tab},None)
        print('viewport available:',bool(result),flush=True)
        call('reload',{'tab':tab})
        assert len(call('tabs')['tabs']) == 1
        call('tab_close',{'tab':tab})
        assert not call('tabs')['tabs']
        print('shared session, tab scope, actions, navigation and cleanup passed',flush=True)

    for n in range(2):
        subprocess.run(['agent-ws','run','--desk',DESK,'env',f'HOME={tmp}',f'XDG_CONFIG_HOME={cfg}',
            '/opt/brave-bin/brave','--ozone-platform=wayland','--no-first-run','--no-default-browser-check',
            '--user-data-dir='+str(profile),'--disable-background-networking','--disable-extensions-except='+str(EXT),'--load-extension='+str(EXT),
            *([url+'/signin'] if n == 0 else ['--no-startup-window','--keep-alive-for-test'])],check=True)
        live = None
        try:
            wait('brave.sock')
            time.sleep(.6)
            live = subprocess.Popen([sys.executable,'shared.py','serve'],env=env)
            wait('shared.sock')
            check()
        finally:
            pid = int(os.readlink(profile/'SingletonLock').rsplit('-',1)[1])
            assert str(EXT).encode() in Path(f'/proc/{pid}/cmdline').read_bytes()
            helper = ROOT.parent / 'BraveSyncPlusPlus/shutdown.py'
            if helper.is_file():
                subprocess.run([sys.executable,helper],env=env,check=True,timeout=12)
            else:
                os.kill(pid,15)
            if live:
                live.wait(timeout=8)
            for _ in range(60):
                if not Path(f'/proc/{pid}').exists():
                    break
                time.sleep(.1)


if __name__ == '__main__':
    with HTTPServer(('127.0.0.1',0), Site) as site, tempfile.TemporaryDirectory() as folder:
        threading.Thread(target=site.serve_forever,daemon=True).start()
        run(Path(folder), site.server_port)
