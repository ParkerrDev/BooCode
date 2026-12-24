"""The installed bundle put to work in a home folder of its own: commands,
skills, the browser extension and an enrolled machine's timer."""
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile

bundle = Path(sys.argv[1]).resolve()

with tempfile.TemporaryDirectory() as folder:
    home = Path(folder)
    bin_dir = home / '.local/bin'
    runtime = home / 'runtime'
    stubs = home / 'stubs'
    for path in (bin_dir, runtime, stubs, home / '.claude/skills/keep', home / '.codex/skills',
                 home / '.config/opencode', home / '.config/agent-sync', home / '.config/systemd/user'):
        path.mkdir(parents=True)
    (stubs / 'systemctl').write_text('#!/bin/sh\necho "$@" >> "$HOME/systemctl"\n')
    (stubs / 'systemctl').chmod(0o700)
    (bin_dir / 'keep').write_text('an older keep')
    (bin_dir / 'elevate').write_text('an older elevate')
    (bin_dir / 'omarchycode').write_text('the app')
    (bin_dir / 'omarchycode').chmod(0o700)
    (bin_dir / 'agent-sync').symlink_to('/nonexistent/agent-sync')
    (home / '.config/agent-sync/config.json').write_text('{}')
    unit = home / '.config/systemd/user/agent-sync.service'
    unit.write_text('[Service]\nType=oneshot\nExecStart=python3 /home/x/agent-sync/agent-sync sync\nTimeoutStartSec=30min\n')
    env = {'HOME': folder, 'PATH': f'{stubs}:/usr/bin:/bin', 'XDG_RUNTIME_DIR': str(runtime)}

    def enable():
        done = subprocess.run([bundle / 'enable'], env=env, capture_output=True, text=True, timeout=60)
        assert done.returncode == 0, done.stderr
        return done.stdout

    first = enable()
    for name, file in {'keep': 'bin/keep', 'agent-browser': 'bin/agent-browser', 'mcp-lazy': 'bin/mcp-lazy',
                       'agent-browser-shared': 'agent-browser/shared.py',
                       'agent-browser-workspace': 'agent-browser/workspace.py',
                       'agent-sync': 'sync/agent-sync',
                       'chatgpt-agent': 'chatgpt/bin/chatgpt-agent'}.items():
        assert os.readlink(bin_dir / name) == str(bundle / file), name
        assert os.access(bin_dir / name, os.X_OK), name
    assert os.readlink(bin_dir / 'elevate') == 'omarchycode'
    kept = next((home / '.local/share/omarchycode/backups').iterdir())
    assert (kept / 'keep').read_text() == 'an older keep' and str(kept) in first
    assert (kept / 'elevate').read_text() == 'an older elevate'
    assert os.readlink(kept / 'agent-sync') == '/nonexistent/agent-sync'
    assert not (home / '.claude/skills/keep').is_symlink(), 'a skill that is there stays'
    assert (home / '.codex/skills/keep/SKILL.md').is_file()
    assert (home / '.config/opencode/plugins/keep.js').is_file()
    assert (home / '.local/share/agent-browser/extension/manifest.json').is_file()
    host = home / '.config/BraveSoftware/Brave-Browser/NativeMessagingHosts/dev.agent_browser.host.json'
    assert json.loads(host.read_text())['path'] == str(bin_dir / 'agent-browser')
    assert unit.read_text() == ('[Service]\nType=oneshot\n'
                                f'ExecStart=python3 -B {bundle}/sync/agent-sync sync\nTimeoutStartSec=30min\n')
    assert enable() == '', 'a second run changes nothing'
    assert (home / 'systemctl').read_text() == '--user daemon-reload\n'
    assert len(list((home / '.local/share/omarchycode/backups').iterdir())) == 1
print('PASS bundle commands, skills, browser extension and timer, with the old ones kept')
