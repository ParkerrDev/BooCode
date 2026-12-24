"""Interrupt the response after the real local engine has committed a new example."""
from pathlib import Path
import json
import shutil
import sys
import tempfile

from action_learning import ASK, CLAIMED, NEXT, Project


def install_proxy(root, binary):
    app = root/'omarchycode'
    engine = binary.with_name('pbraincode-engine')
    assert engine.is_file()
    shutil.copy2(binary, app)
    proxy = app.with_name(engine.name)
    proxy.write_text(f'''#!{sys.executable}
from pathlib import Path
import json, os, subprocess, sys
engine = {str(engine)!r}
if sys.argv[1:] != ['rpc']:
    os.execv(engine, [engine, *sys.argv[1:]])
data = sys.stdin.buffer.read()
reply = subprocess.check_output([engine, 'rpc'], input=data)
if json.loads(data)['op']=='observe':
    with Path('observations').open('a') as log:
        print(json.loads(reply)['data']['status'], file=log)
    if Path('drop').is_file():
        sys.exit(0)
sys.stdout.buffer.write(reply)
''')
    proxy.chmod(0o700)
    return app


def check(p, automatic):
    example = p.review(ASK, 3)
    drop = p.project/'drop'
    if automatic:
        p.teach('until-ready', example)
        drop.touch()
        assert p.send(NEXT, 2).strip() == '2'
        previous = json.loads(p.cli('messages', p.thread))[-1]
        assert previous['body'].strip()=='2' and previous['role']=='assistant'
        example = previous['id']
        statuses = ['candidate','active']
    else:
        drop.touch()
        p.teach('until-ready', example, fail=True)
        statuses = ['candidate']
    drop.unlink()
    after = p.teach()
    assert after['stopped'] and not after['learning'] and not after['example'], after
    p.teach('once', example, fail=True)
    p.send('How many lines does c.txt have?',4)
    assert p.teach()['example'] and not p.teach()['learning']
    entries = json.loads(p.cli('brain','history',p.thread,'--consent'))['history']
    assert len(entries)==p.db(CLAIMED)==len(statuses)
    assert (p.project/'observations').read_text().splitlines()==statuses


if __name__=='__main__':
    for automatic in (False, True):
        with tempfile.TemporaryDirectory() as folder:
            cli=install_proxy(Path(folder),Path(sys.argv[1]).resolve(strict=True))
            check(Project(folder,cli,None),automatic)
    print('PASS both lost replies stopped learning, preserved saved answers and avoided duplicate observations')
