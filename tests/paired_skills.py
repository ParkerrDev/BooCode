"""Exercise reviewed project-skill export and import in both directions over SSH."""
import hashlib
import json
from pathlib import Path
import re
import shlex
import subprocess
import sys
import tempfile

from project_skills import AFTER, BEFORE, NAME, ROOT, setup, teach

APP = (Path.home()/'.local/bin/p3code').resolve(strict=True)
CHANNEL = 'release-review'
FILES = ('tests/project_skills.py','tests/paired_skills.py','bin/check-knowledge')


def versions():
    return {name: hashlib.sha256(APP.with_name(name).read_bytes()).hexdigest()
            for name in ('omarchycode','pbraincode-engine')}


def examples(home, source):
    sender = setup(home, APP)
    reply = teach(sender, f'Format {source} fix drafts as a release title.', f'Fix drafts ({source})')
    saved = None
    exports = []
    for rule in (BEFORE, AFTER):
        args = [] if not saved else [NAME, saved['revision']]
        if saved:
            reply = teach(sender, 'Put the ticket first now.', f'[{source}] Fix drafts')
        (home/'rule').write_text(rule)
        pending = sender.brain('skill','propose',reply,*args)['pending']
        assert pending['current'] and pending['change']['content']==rule
        [saved] = sender.brain('skill','approve',pending['ticket'])['active']
        data = sender.brain('export','skill/'+NAME,saved['revision'],CHANNEL)
        assert set(data['bundle'])=={'name','channel','kind','digest','content','version'}
        assert data['bundle']['content']==rule and source not in json.dumps(data)
        exports.append(data)
    return exports


def receive(home, pair):
    first, replacement = pair
    receiver = setup(home, APP)
    receiver.brain('import','wrong',payload=first,fail=True)
    staged = receiver.brain('import',CHANNEL,payload=first)
    assert staged['status']=='staged' and not staged['duplicate']
    assert receiver.brain('skill','status')['active']==[]
    duplicate = receiver.brain('import',CHANNEL,payload=first)
    assert duplicate['duplicate'] and duplicate['revision']==staged['revision']
    receiver.brain('inspect',staged['revision'])
    receiver.brain('verify',staged['revision'])
    [active] = receiver.brain('skill','status')['active']
    assert active['name']==NAME and active['content']==BEFORE
    conflict = receiver.brain('import',CHANNEL,payload=replacement,fail=True)
    preserved = 'conflict' in conflict and receiver.brain('skill','status')['active']==[active]
    assert preserved
    prefix = receiver.brain('skill','use',NAME,active['revision'])['draft']
    assert BEFORE in prefix and AFTER not in prefix
    sent = (receiver.root/'calls').exists()
    inferred = (home/'samples').exists()
    assert not sent and not inferred
    return dict(revision=active['revision'], duplicate=duplicate['duplicate'],
                conflict_preserved=preserved, inferred=inferred, sent=sent)


# The peer receives only the three test files and synthetic exports, under a temporary root.
BOOTSTRAP = """
import json, pathlib, subprocess, sys, tempfile
data = json.load(sys.stdin)
with tempfile.TemporaryDirectory() as folder:
    for name in ('tests/project_skills.py', 'tests/paired_skills.py', 'bin/check-knowledge'):
        dest = pathlib.Path(folder)/name
        dest.parent.mkdir(exist_ok=True)
        dest.write_text(data['files'][name])
    subprocess.run([sys.executable,'-B','tests/paired_skills.py','--peer'],
                   cwd=folder,check=True,timeout=80,input=json.dumps(data['samples']),text=True)
"""


def check(home, target):
    if target == '--peer':
        result = receive(home/'receiver',json.load(sys.stdin))
        return dict(binary=versions(),received=result,samples=examples(home/'sender','MAC-134'))
    assert re.fullmatch(r'[a-zA-Z0-9][a-zA-Z0-9.-]*',target)
    request = dict(samples=examples(home/'sender','DESK-283'),
                   files={name:(ROOT/name).read_text() for name in FILES})
    job = subprocess.run(['ssh','-T','-o','BatchMode=yes','-o','StrictHostKeyChecking=yes',
                          '-o','ConnectTimeout=8','--',target,'python3 -B -c '+shlex.quote(BOOTSTRAP)],
                         input=json.dumps(request),stdout=subprocess.PIPE,check=True,text=True,timeout=100)
    peer = json.loads(job.stdout)
    result = receive(home/'receiver',peer.pop('samples'))
    builds = json.loads((ROOT/'docs/installed-checks.json').read_text())['release_files']
    runs = dict(linux=dict(binary=versions(),received=result),mac=peer)
    assert versions().keys()==peer['binary'].keys()
    for host, record in runs.items():
        assert record['binary']=={key:builds[host][key] for key in versions()}
    return runs


if __name__=='__main__':
    if not __debug__ or len(sys.argv)!=2:
        raise SystemExit('Run with assertions enabled and a paired SSH host')
    with tempfile.TemporaryDirectory() as tmp:
        print(json.dumps(check(Path(tmp),sys.argv[1]),indent=2))
