"""Check Grok turn completion with two nested tool input formats, offline."""
import hashlib
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile


TESTS = Path(__file__).resolve().parent
ENTRY = '        def update(event, **fields):\n'


def fixture(source, key, receipt):
    if key is None:
        return source
    # Vary only the metadata in a disposable copy of the ordinary transcript.
    assert source.count(ENTRY) == 1
    extra = f'''            if event in ("tool_call", "tool_call_update"):
                fields["title"] = "t3-code__tool_call"
                fields["kind"] = "other"
                fields["rawInput"] = dict(variant="UseTool", tool_name=fields["title"],
                    {key}=dict(name="html_render", arguments=dict(html="<p>test</p>")))
                with open({str(receipt)!r}, "a") as log:
                    print(event, fields.get("status", "open"), file=log)
'''
    return source.replace(ENTRY, ENTRY + extra)


def check(app, key, root):
    receipt = root/'updates'
    for name in ('phone_grok.py', 'phone_review.py', 'terminal.py'):
        shutil.copyfile(TESTS/name, root/name)
    name = 'provider-fixture.py'
    (root/name).write_text(fixture((TESTS/name).read_text(), key, receipt))
    for command in (['phone_grok.py', app], ['terminal.py', app, '--grok-only']):
        if receipt.exists():
            receipt.unlink()
        subprocess.run([sys.executable, '-B', *command], cwd=root,
                       check=True, timeout=100, stdout=subprocess.DEVNULL)
        if key:
            events = set(receipt.read_text().splitlines())
            assert {'tool_call open', 'tool_call_update completed'} <= events
            if command[0] == 'phone_grok.py':
                assert 'tool_call_update failed' in events
    print('PASS', key or 'ordinary', 'Grok gateway, CLI and terminal queue recovery')


if __name__ == '__main__':
    if not __debug__:
        raise SystemExit('Run with Python assertions enabled')
    app = Path(sys.argv[1]).resolve(strict=True)
    digest = hashlib.sha256(app.read_bytes()).hexdigest()
    for key in (None, 'arguments', 'tool_input'):
        with tempfile.TemporaryDirectory() as folder:
            check(app, key, Path(folder))
    assert hashlib.sha256(app.read_bytes()).hexdigest() == digest
    print(digest)
