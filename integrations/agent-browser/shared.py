#!/usr/bin/env python3
"""Serve the shared workspace socket using only owned popups in everyday Brave."""
import contextlib
import fcntl
import json
import os
from pathlib import Path
import socket
import socketserver
import subprocess
import sys
import threading
import time

HOME = Path.home()
RUNTIME = Path(os.getenv('XDG_RUNTIME_DIR', f'/run/user/{os.getuid()}'))
DIR = RUNTIME / 'agent-browser'
PROFILE = HOME / '.config/BraveSoftware/Brave-Browser'
ENDPOINT = DIR / 'shared.sock'
CLASS = 'brave-nmppkgcefhcjfggnokohnhjiaifikncc-Default'
LAUNCH = threading.Lock()


def request(path, cmd, params=None, timeout=30):
    with socket.socket(socket.AF_UNIX) as client:
        client.settimeout(timeout)
        client.connect(str(path))
        client.sendall(json.dumps(dict(id=1, cmd=cmd, params=params or {})).encode() + b'\n')
        with client.makefile('rb') as stream:
            reply = json.loads(stream.readline(96 * 1024 * 1024))
    return reply


def connected(path):
    try:
        return request(path, 'host.info', timeout=2)['result']
    except (OSError, ValueError, KeyError):
        return None


def browser(cmd, params=None):
    return request(DIR / 'brave.sock', 'workspace.' + cmd, params, 330)


def hypr(*args):
    result = subprocess.check_output(['hyprctl', *args], timeout=3, text=True)
    if args[0] == 'eval' and result.strip() != 'ok':
        raise RuntimeError('Could not reserve an agent window')
    return result


def popups():
    return {w['address']: w['workspace']['name'] for w in json.loads(hypr('clients', '-j'))
            if w['class'] == CLASS}


@contextlib.contextmanager
def placement():
    # Only our extension popup, never the normal brave-browser class.
    # The timer releases the reservation even on a process crash.
    with LAUNCH:
        before = popups()
        hypr('eval', f'''
            if not _G.agent_popup then
                _G.agent_popup=hl.window_rule({{name="agent-browser-launch",
                    match={{class="^{CLASS}$"}}, workspace="name:agents silent",
                    no_initial_focus=true, focus_on_activate=false}})
            end
            local rule=_G.agent_popup
            rule:set_enabled(true)
            local ticket={{}}
            _G.agent_popup_ticket=ticket
            hl.timer(function()
                if _G.agent_popup_ticket == ticket then rule:set_enabled(false) end
            end, {{timeout=8000,type="oneshot"}})
        ''')
        try:
            yield before
        finally:
            hypr('eval', 'if _G.agent_popup then _G.agent_popup:set_enabled(false) end')


def open_window(params):
    if params.get('capture') or params.get('window') is not None:
        raise ValueError('Shared sessions require a new agent window without debugger capture')
    with placement() as before:
        created = browser('create', {k: params[k] for k in ('width', 'height') if k in params})
        if not created.get('ok'):
            return created
        tab = created['result']['tab']['id']
        try:
            for _ in range(30):
                windows = popups()
                new = windows.keys() - before.keys()
                if len(new) == 1 and windows[next(iter(new))] == 'agents':
                    result = browser('open', dict(tab=tab, url=params.get('url', 'about:blank')))
                    if result.get('ok'):
                        return result
                    break
                time.sleep(.05)
            raise RuntimeError('Could not open a verified agents workspace window')
        except Exception:
            browser('tab_close', dict(tab=tab))
            raise


class Handler(socketserver.StreamRequestHandler):
    def handle(self):
        self.connection.settimeout(15)
        seq = None
        try:
            data = json.loads(self.rfile.readline(2 * 1024 * 1024))
            seq, cmd, params = data.get('id'), data['cmd'], data.get('params', {})
            if cmd == 'host.info':
                reply = dict(ok=True, result=self.server.info)
            elif cmd in ('tab_open', 'window_open'):
                reply = open_window(params)
            elif cmd in ('create', 'open'):
                raise ValueError('Internal operation')
            else:
                reply = browser(cmd, params)
        except (OSError, ValueError, KeyError, TypeError, RuntimeError, subprocess.SubprocessError) as error:
            reply = dict(ok=False, error=str(error))
        self.wfile.write(json.dumps(dict(reply, id=seq)).encode() + b'\n')


class Server(socketserver.ThreadingUnixStreamServer):
    daemon_threads = True
    request_queue_size = 32


def serve():
    real = connected(DIR / 'brave.sock')
    if not real or real.get('profile') != str(PROFILE) or not browser('ping').get('ok'):
        sys.exit('The everyday Brave extension needs to be reloaded')
    if connected(ENDPOINT):
        sys.exit('The agents socket is already in use')
    ENDPOINT.unlink(missing_ok=True)
    with Server(str(ENDPOINT), Handler) as server:
        server.info = dict(real, name='shared', scope='workspace', pid=os.getpid())
        server.timeout = 2
        try:
            while connected(DIR / 'brave.sock') == real:
                server.handle_request()
        finally:
            ENDPOINT.unlink(missing_ok=True)


def start():
    DIR.mkdir(mode=0o700, exist_ok=True)
    with (DIR / 'shared.lock').open('w') as lock:
        fcntl.flock(lock, fcntl.LOCK_EX)
        if connected(ENDPOINT):
            return
        if not connected(DIR / 'brave.sock'):
            guard = HOME / '.local/bin/bravesync++'
            if guard.exists():
                subprocess.run([guard, 'keyring'], timeout=40, check=True)
            cmd = [HOME / '.local/bin/agent-ws', 'run', 'brave', '--no-startup-window', '--keep-alive-for-test']
            subprocess.run(['systemd-run', '--user', '--quiet', '--wait', '--collect', *cmd], check=True, timeout=10)
            for _ in range(100):
                if connected(DIR / 'brave.sock'):
                    break
                time.sleep(.1)
        if not connected(DIR / 'brave.sock'):
            sys.exit('Everyday Brave did not connect. Check the login keyring and extension.')
        if not browser('ping').get('ok'):
            sys.exit('The running Agent Browser extension is out of date. Restart Brave once.')
        subprocess.run(['systemd-run', '--user', '--quiet', '--collect',
                        '--property=PartOf=graphical-session.target', sys.executable,
                        Path(__file__).resolve(), 'serve'], check=True, timeout=10)
        for _ in range(60):
            if connected(ENDPOINT):
                return
            time.sleep(.1)
        sys.exit('The shared Brave workspace is unavailable')


if __name__ == '__main__':
    os.umask(0o077)
    if sys.argv[1:] == ['serve']:
        serve()
    else:
        start()
