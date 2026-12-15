"""Rehearse the actual activation script. All session commands are local stand-ins."""
import json
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import unittest

ROOT = Path(__file__).resolve().parents[1]
ENTRY = ROOT/'bin/activate'
LINE = b'dofile(os.getenv("HOME") .. "/.local/share/omarchycode/key.lua")'
STOCK = Path('/usr/share/omarchy/config/hypr/bindings.lua')
WATCH = (ROOT/'omarchy/watch.conf').read_bytes()
TOOL = r'''#!/usr/bin/env python3
import json, os, sys
from pathlib import Path
home=Path.home()
cmd=[Path(sys.argv[0]).name,*sys.argv[1:]]
with (home/'calls').open('a') as out:
    print(json.dumps(cmd),file=out)
enabled=home/'enabled'
fail=home/'fail'
if fail.exists() and fail.read_text()==' '.join(cmd):
    fail.unlink()
    sys.exit(42)
stop=home/'interrupt'
if stop.exists() and stop.read_text()==' '.join(cmd):
    stop.unlink()
    os.kill(os.getppid(), 15)
    sys.exit(0)
if cmd[:2]==['omarchy','plugin']:
    assert cmd[2] in ('list','enable','disable')
    if cmd[2]=='list':
        print(json.dumps([dict(id='parkerrdev.omarchycode',enabled=enabled.exists())]))
    else:
        assert cmd[3]=='parkerrdev.omarchycode'
        if cmd[2]=='enable':
            assert cmd[4:]==['--after','omarchy.agents']
            enabled.touch()
        else:
            enabled.unlink()
elif cmd==['hyprctl','configerrors']:
    if (home/'bad').exists() and 'key.lua' in (home/'.config/hypr/bindings.lua').read_text():
        print('Test syntax error')
    else:
        print()
else:
    assert cmd in (['omarchy-shell','shell','rescanPlugins'], ['hyprctl','reload'],
                   ['systemctl','--user','daemon-reload'],
                   ['systemctl','--user','try-restart','omarchy-crash-watch.service'])
'''


class Activation(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.home = Path(tmp.name)
        self.data = self.home/'.local/share/omarchycode'
        self.bin = self.home/'.local/bin'
        self.keys = self.home/'.config/hypr/bindings.lua'
        self.override = self.home/'.config/systemd/user/omarchy-crash-watch.service.d/omarchycode.conf'
        self.enabled = self.home/'enabled'
        for folder in (self.bin, self.keys.parent, self.override.parent, self.data/'crash'):
            folder.mkdir(parents=True)
        for name in ('omarchy','omarchy-shell','systemctl','hyprctl','omarchycode-desktop','tasto'):
            program = self.bin/name
            program.write_text(TOOL)
            program.chmod(0o755)
        shutil.copy2(ROOT/'omarchy/key.lua', self.data/'key.lua')
        shutil.copy2(ROOT/'omarchy/crash/omarchy-notification-send', self.data/'crash')
        self.original = STOCK.read_bytes() if STOCK.is_file() else b'local first = true\n'
        self.keys.write_bytes(self.original)
        self.env = dict(HOME=str(self.home), PATH=str(self.bin)+':/usr/bin:/bin')

    def invoke(self, mode='install', fail=False):
        run = subprocess.run([ENTRY, mode], env=self.env, timeout=10, capture_output=True)
        self.assertEqual(run.returncode != 0, fail, (mode, run.stderr, run.stdout))

    def inactive(self):
        self.assertEqual(self.keys.read_bytes(), self.original)
        self.assertFalse(self.override.exists())
        self.assertFalse(self.enabled.exists())

    def active(self):
        self.assertEqual(self.keys.read_bytes().count(LINE), 1)
        self.assertEqual(self.override.read_bytes(), WATCH)
        self.assertTrue(self.enabled.exists())

    def test_existing(self):
        self.keys.write_bytes(self.original+LINE+b'\n')
        self.enabled.touch()
        self.override.write_bytes(WATCH)
        self.invoke()
        self.invoke('undo')
        self.active()

    def test_two_cycles(self):
        for _ in range(2):
            self.invoke()
            self.active()
            first = self.keys.read_bytes()
            self.invoke()
            self.assertEqual(self.keys.read_bytes(), first)
            self.active()
            if shutil.which('lua'):
                code = """local seen = 0
                o = { rebind = function(chord, name, command)
                    assert(chord == "SUPER + SHIFT + CTRL + A" and name == "BooCode")
                    assert(command == "tasto open" or command == "p3code open")
                    seen = seen + 1
                end }
                dofile(os.getenv("HOME").."/.config/hypr/bindings.lua")
                assert(seen == 1)
                """
                subprocess.run(['lua','-'], env=self.env, input=code, text=True, check=True, timeout=5)
            self.invoke('undo')
            self.invoke('undo')
            self.inactive()

    def test_linked_bindings_and_later_edits(self):
        real = self.home/'dotfiles.lua'
        self.keys.rename(real)
        self.keys.symlink_to(real)
        self.keys.chmod(0o640)
        self.invoke()
        self.active()
        extra = b'local added = true\n'
        self.keys.write_bytes(self.keys.read_bytes()+extra)
        self.override.write_bytes(b'[Service]\nEnvironment=USER_EDIT=1\n')
        self.invoke('undo')
        self.assertTrue(self.keys.is_symlink())
        self.assertEqual(real.read_bytes(), self.original+extra)
        self.assertEqual(real.stat().st_mode & 0o777, 0o640)
        self.assertEqual(self.override.read_bytes(), b'[Service]\nEnvironment=USER_EDIT=1\n')
        self.assertFalse(self.enabled.exists())

    def test_no_final_newline(self):
        self.original = self.original.rstrip(b'\n')
        self.keys.write_bytes(self.original)
        self.invoke()
        self.active()
        self.invoke('undo')
        self.inactive()

    def test_comment_survives(self):
        self.original += b'-- Example: '+LINE+b'\n'
        self.keys.write_bytes(self.original)
        self.invoke()
        self.invoke('undo')
        self.inactive()

    def test_missing_key_script(self):
        (self.data/'key.lua').unlink()
        self.invoke(fail=True)
        self.inactive()
        self.assertFalse((self.home/'calls').exists())

    def test_interrupt_before_validation(self):
        (self.home/'interrupt').write_text('hyprctl reload')
        self.invoke(fail=True)
        self.inactive()
        self.invoke()
        self.active()
        self.invoke('undo')
        self.inactive()

    def test_repeated_install_after_customization(self):
        self.invoke()
        self.invoke('undo')
        self.keys.write_bytes(self.original+LINE+b'\n')
        self.enabled.touch()
        self.override.write_bytes(WATCH)
        self.invoke()
        self.invoke('undo')
        self.active()

    def test_legacy(self):
        (self.data/'bindings.before-omarchycode.lua').write_bytes(self.original)
        (self.data/'added-widget').touch()
        self.keys.write_bytes(self.original+b'\n'+LINE+b'\nlocal more = true\n')
        self.original += b'local more = true\n'
        self.override.write_bytes(WATCH)
        self.enabled.touch()
        self.invoke('undo')
        self.inactive()

    def test_preserve_conflicting_dropin(self):
        self.override.write_bytes(b'custom')
        self.invoke(fail=True)
        self.assertEqual(self.keys.read_bytes(), self.original)
        self.assertEqual(self.override.read_bytes(), b'custom')
        self.assertFalse(self.enabled.exists())

    def test_symlink_dropin(self):
        mine = self.home/'mine'
        mine.write_bytes(WATCH)
        self.override.symlink_to(mine)
        self.invoke(fail=True)
        self.assertTrue(self.override.is_symlink())
        self.assertEqual(mine.read_bytes(), WATCH)
        self.assertFalse(self.enabled.exists())

    def test_failed_refresh(self):
        (self.home/'fail').write_text('systemctl --user try-restart omarchy-crash-watch.service')
        self.invoke(fail=True)
        self.inactive()
        self.invoke()
        self.active()
        (self.home/'fail').write_text('hyprctl reload')
        self.invoke('undo', fail=True)
        self.active()
        self.invoke('undo')
        self.inactive()

    def test_bad_binding(self):
        (self.home/'bad').touch()
        self.invoke(fail=True)
        self.inactive()
        self.assertIn(['hyprctl','configerrors'],
                      [json.loads(line) for line in (self.home/'calls').read_text().splitlines()])

    def test_missing_widget_state(self):
        (self.home/'fail').write_text('omarchy plugin list --json')
        self.invoke(fail=True)
        self.inactive()


if __name__ == '__main__':
    if len(sys.argv) > 1 and not sys.argv[1].startswith('-'):
        ENTRY = Path(sys.argv.pop(1)).absolute()
    unittest.main()
