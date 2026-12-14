"""Project skill review against the installed engine and a deterministic local model fixture."""
import json
from pathlib import Path
import runpy
import shutil
import sqlite3
import sys
import tempfile

ROOT = Path(__file__).resolve().parents[1]
tools = runpy.run_path(str(ROOT/'bin/check-knowledge'))
program = tools['program']
NAME = 'release-notes'
BEFORE = 'Write release titles in sentence case. Put the issue ID in parentheses at the end.'
AFTER = 'Start a release title with the issue ID in square brackets. Use sentence case for the title.'


def setup(home, binary):
    p = tools['Project'](home, binary)
    if not binary.with_name('pbraincode-engine').is_file():
        (home/'pbrain').symlink_to(Path(shutil.which('pbraincode-engine')).resolve(strict=True))
    program(home/'counter', """from pathlib import Path
with Path('calls').open('a') as out: print('provider',file=out)
print(Path('answer').read_text())
""")
    program(home/'curl', """import json,sys
from pathlib import Path
root = Path(__file__).parent
if sys.argv[-1].endswith('/models'):
    print(json.dumps({'data':[{'id':'local-test'}]}))
else:
    assert sys.argv[-1] == 'http://127.0.0.1:8082/v1/chat/completions'
    request = json.load(sys.stdin)
    data = json.loads(request['messages'][1]['content'])
    with (root/'samples').open('a') as f:
        print(json.dumps(data),file=f)
    reply = (root/'rule').read_text()
    if (root/'repeat-once').exists():
        (root/'repeat-once').unlink()
        reply = data['existing']['content'] + (root/'suffix').read_text()
    if (root/'copy-once').exists():
        (root/'copy-once').unlink()
        reply = 'Always use the exact title ' + data['reply'].strip()
    text = json.dumps({'name':'release-notes','content':reply})
    print(json.dumps({'usage':{'prompt_tokens':55,'completion_tokens':12},
                      'choices':[{'message':{'content':text}}]}))
""")
    (home/'rule').write_text(BEFORE)
    return p


def teach(p, question, answer):
    (p.root/'answer').write_text(answer)
    p.cli('send', p.tid, question)
    return json.loads(p.cli('messages',p.tid))[-1]['id']


def review(p, home):
    reply = teach(p, 'Turn SYNC-24 fix offline drafts into a release title.', 'Fix offline drafts (SYNC-24)')
    assert 'consent' in p.cli('brain', 'skill', p.tid, 'propose', str(reply), fail=True)
    for flag in ['BS_RECORD','PBRAIN_RECORD','PBRAIN_LEARN','BS_LEARN']:
        p.env[flag]='off'
        assert 'disabled' in p.brain('skill','propose',reply,fail=True)
        del p.env[flag]
    assert not (home/'samples').exists()
    assert 'completed exchange' in p.brain('skill','propose',reply + 1,fail=True)
    (home/'copy-once').touch()
    proposed = p.brain('skill','propose',reply)
    assert not proposed['active'] and proposed['draft'] is None
    pending = proposed['pending']
    assert pending['current'] and pending['change']['content']==BEFORE
    assert pending['change']['calls']==2
    assert pending['change']['input_tokens']==110 and pending['change']['output_tokens']==24
    assert p.brain('skill','status')['pending']==pending
    ticket = pending['ticket']
    assert 'first' in p.brain('skill','propose',reply,fail=True)
    assert 'changed' in p.brain('skill','approve','f'*24,fail=True)
    p.env['PBRAIN_RECORD']='0'
    assert 'disabled' in p.brain('skill','approve',ticket,fail=True)
    del p.env['PBRAIN_RECORD']
    first = p.brain('skill','approve',ticket)['active'][0]
    assert first['name']==NAME and first['content']==BEFORE
    assert 'changed' in p.brain('skill','approve',ticket,fail=True)
    return first


def cross_provider(p, home, first, suffix):
    original = p.tid
    p.cli('provider','Other','counter')
    p.tid = p.cli('new','1','Other')
    assert p.brain('skill','status')['active']==[first]
    revision = first['revision']
    draft = p.brain('skill','use',NAME,revision)['draft']
    assert BEFORE in draft and 'SYNC-24' not in draft
    assert json.loads(p.cli('messages',p.tid))==[]
    assert (p.root/'calls').read_text().splitlines()==['provider']
    reply = teach(p, 'Change release titles to lead with a bracketed issue.', '[UI-55] Restore focus')
    (home/'rule').write_text(AFTER)
    (home/'suffix').write_text(suffix)
    (home/'repeat-once').touch()
    pending = p.brain('skill','propose',reply,NAME,revision)['pending']
    assert pending['change']['previous']==first
    assert pending['change']['content']==AFTER and pending['change']['calls']==2
    assert p.brain('skill','status')['active']==[first]
    second = p.brain('skill','approve',pending['ticket'])['active'][0]
    assert second['content']==AFTER and second['revision']!=revision
    assert 'changed' in p.brain('skill','use',NAME,revision,fail=True)
    assert 'changed' in p.brain('skill','undo','other',second['revision'],fail=True)
    p.tid = original
    assert AFTER in p.brain('skill','use',NAME,second['revision'])['draft']
    assert p.brain('skill','undo',NAME,second['revision'])['active']==[first]
    samples = [json.loads(line) for line in (home/'samples').read_text().splitlines()]
    assert len(samples)==4 and samples[-2]['existing']==first and samples[-1]['existing'] is None
    assert pending['change']['calls']==2
    assert 'SYNC-24' not in json.dumps(samples[-1])
    assert (p.root/'calls').read_text().splitlines()==['provider','provider']


def confirmed_addition(p, home, first):
    reply = teach(p, 'Retain the title convention and omit the final period.', 'Save drafts (UI-52)')
    expanded = BEFORE+' Omit a final period.'
    (home/'rule').write_text(expanded)
    pending = p.brain('skill','propose',reply,NAME,first['revision'])['pending']
    assert pending['change']['content']==expanded and pending['change']['calls']==2
    assert pending['change']['previous']==first
    samples = [json.loads(line) for line in (home/'samples').read_text().splitlines()]
    assert samples[-2]['existing']==first and samples[-1]['existing'] is None
    assert p.brain('skill','discard',pending['ticket'])['active']==[first]
    (home/'rule').write_text(AFTER)


def conflicts(p, home, first):
    old = first['revision']
    reply = p.brain('skill','status')['source']['reply']
    stale = p.brain('skill','propose',reply,NAME,old)['pending']['ticket']
    p.brain('learn','skill',NAME,'Manual project guidance written after the review.',old)
    assert not p.brain('skill','status')['pending']['current']
    assert 'changed' in p.brain('skill','approve',stale,fail=True)
    [current] = p.brain('skill','discard',stale)['active']
    assert current['content'].startswith('Manual project')
    revision = current['revision']
    stale = p.brain('skill','propose',reply,NAME,revision)['pending']['ticket']
    p.cli('edit',str(reply),'Changed after review')
    p.cli('undo',str(reply))
    assert p.brain('skill','status')['source'] is None
    assert 'changed' in p.brain('skill','approve',stale,fail=True)
    assert p.brain('skill','discard',stale)['active']==[current]
    assert 'completed exchange' in p.brain('skill','propose',reply,fail=True)
    reply = teach(p,'Release title for CACHE-713','Restore preview (CACHE-713)')
    (home/'rule').write_text('Always start the title with CACHE-713.')
    assert 'copied' in p.brain('skill','propose',reply,NAME,revision,fail=True)
    (home/'rule').write_text(AFTER)
    stale = p.brain('skill','propose',reply,NAME,revision)['pending']['ticket']
    teach(p, 'Another request', 'Finished')
    assert 'changed' in p.brain('skill','approve',stale,fail=True)
    assert p.brain('skill','discard',stale)['active']==[current]
    with sqlite3.connect(home/'state/state.db') as db:
        db.execute('INSERT INTO turn_issues(turn,problems) SELECT turn,1 FROM reply_turns WHERE reply=(SELECT max(id) FROM messages)')
    assert p.brain('skill','status')['source'] is None


if __name__=='__main__':
    if not __debug__:
        raise SystemExit('Enable assertions')
    app = Path(sys.argv[1]).resolve(strict=True)
    for suffix in ('', ' When asked, use the new order instead.'):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            project = setup(root, app)
            first = review(project, root)
            cross_provider(project, root, first, suffix)
            confirmed_addition(project, root, first)
            conflicts(project, root, first)
            other = setup(root/'unrelated', app)
            assert other.brain('skill','status')['active']==[]
    print('PASS project skill proposal, explicit approval, two providers, undo, consent, copied IDs, stale replies and revisions')
