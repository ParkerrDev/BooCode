#!/usr/bin/env python3
"""Start a managed browser only on demand. Never attach to everyday Brave."""
import fcntl
import json
import os
from pathlib import Path
import socket
import subprocess
import sys
import time

home = Path.home()
name, = sys.argv[1:]
if name not in ('agents', 'proton-headless'):
    sys.exit('Unknown workspace')
if name == 'agents':
    os.execl(sys.executable, sys.executable, home / '.local/bin/agent-browser-shared')
os.umask(0o077)
base = home / '.local/share/bravesync-plus/profiles' / name
runtime = Path(os.getenv('XDG_RUNTIME_DIR') or f'/run/user/{os.getuid()}')
endpoint = runtime / 'agent-browser' / (name + '.sock')
os.environ.setdefault('DBUS_SESSION_BUS_ADDRESS', 'unix:path=' + str(runtime / 'bus'))
os.environ.setdefault('XDG_RUNTIME_DIR', str(runtime))


def ready():
    with socket.socket(socket.AF_UNIX) as conn:
        conn.settimeout(1)
        try:
            conn.connect(str(endpoint))
            conn.sendall(b'{"id":1,"cmd":"host.info","params":{}}\n')
            info = json.loads(conn.makefile('rb').readline(65536))['result']
        except (OSError, ValueError, KeyError):
            return False
        if info['name'] != name or info['profile'] != str(base):
            sys.exit('Workspace name belongs to a different profile')
        return True


def start():
    sync = home / '.local/bin/bravesync++'
    paths = [str(home / '.local/share/agent-browser/extension')]
    twofa = home / '.local/share/twofa/extension'
    if name == 'proton-headless' and (twofa / 'manifest.json').is_file():
        paths.append(str(twofa))
    if sync.is_file():
        subprocess.run([sync, 'keyring'], check=True, timeout=20)
    browser = ['/opt/brave-bin/brave', '--no-first-run', '--no-default-browser-check',
               '--password-store=gnome-libsecret', '--user-data-dir=' + str(base),
               '--disable-features=DisableLoadExtensionCommandLineSwitch',
               '--load-extension=' + ','.join(dict.fromkeys(paths)), '--window-size=1280,900']
    cmd = ['systemd-run', '--user', '--quiet', '--collect', '--unit=agent-proton-headless',
               '--property=KillMode=mixed', '--property=UMask=0077',
               '--property=UnsetEnvironment=WAYLAND_DISPLAY DISPLAY',
               '--property=StandardOutput=null', '--property=StandardError=null',
               *browser, '--disable-extensions-except=' + ','.join(paths), '--headless=new', '--disable-gpu', 'about:blank']
    subprocess.run(cmd, check=True, timeout=8, stdout=subprocess.DEVNULL)


base.mkdir(parents=True, exist_ok=True, mode=0o700)
with (base / '.launch').open('w') as lock:
    fcntl.flock(lock, fcntl.LOCK_EX)
    if ready():
        sys.exit(0)
    start()
    for _ in range(100):
        if ready():
            sys.exit(0)
        time.sleep(.1)
    sys.exit('Agent Browser did not connect to its workspace')
