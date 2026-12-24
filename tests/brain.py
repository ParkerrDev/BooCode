"""Prove that only an explicitly shared, verified count reaches the learning process."""
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile


def rpc_fixture():
    if sys.argv[1:] == ['protocol']:
        print(json.dumps({'version':1,'capabilities':['observe','run','actions','explain','undo','history']}))
        return
    assert sys.argv[1:] == ['rpc']
    assert 'private-marker' not in os.environ.values()
    req = json.loads(input())
    if req["op"] == "actions":
        active = dict(action="count-lines", revision=1, status="active")
        print(json.dumps(dict(version=1, id=req["id"], type="result", data=dict(actions=[active]))))
        return
    assert req['version']==1 and req['id'] and req['consent'] is True
    op=req['op']
    log=Path("shared.jsonl")
    old=log.read_text().splitlines() if log.exists() else []
    with log.open('a') as stream:
        print(json.dumps(req),file=stream)
    result=dict(action='count-lines',revision=1)
    if op=='observe':
        assert set(req)=={'version','id','op','source','text','steps','answer','consent'}
        [step]=req['steps']
        assert step['op']=='lines' and req['source']=='Fixture'
        assert req['text']=='count lines in '+step['path']
        assert int(req['answer'])==len(Path(step['path']).read_text().splitlines())
        result.update(status='active' if old else 'candidate',verified=True)
    elif op=='run':
        assert len(old)>=2
        lines = len(Path(req['text'].split()[-1]).read_text().splitlines())
        if Path('wrong-count').exists():
            lines += 1
        result.update(text=str(lines),inference=0,tokens=0)
    elif op=='undo':
        assert req['revision']==1
    else:
        raise ValueError('Unexpected operation')
    print(json.dumps(dict(version=1,id=req['id'],type='result',data=result)))


def exercise(binary, root, live):
    env=dict(OMARCHYCODE_KEEP='off', HOME=str(root), OMARCHYCODE_HOME=str(root/'state'), PBRAIN_HOME=str(root/'knowledge'),
             XDG_DATA_HOME=str(root/'data'), PATH=str(root)+os.pathsep+os.environ['PATH'],
             ELEVATE_TOKEN='private-marker', OPENAI_API_KEY='private-marker')
    if '--bundled' in sys.argv[2:]:
        assert binary.with_name('pbraincode-engine').is_file()
        env['PATH'] = str(root)
    project=root/'project'
    project.mkdir()
    server=root/'pbrain'
    if not live:
        server.write_text(f'#!{sys.executable}\n'+Path(__file__).read_text())
        server.chmod(0o700)
    counter=root/'calls'
    provider=root/'provider'
    provider.write_text(f'''#!{sys.executable}
from pathlib import Path
import sys
with Path({str(counter)!r}).open("a") as log: print("call",file=log)
print(len(Path(sys.stdin.read().split()[-1]).read_text().splitlines()))
''')
    provider.chmod(0o700)

    def cli(*argv, fail=False):
        job=subprocess.run([binary,*argv],env=env,cwd=project,timeout=12,capture_output=True,text=True)
        assert (job.returncode!=0)==fail, (argv,job.stderr)
        return job.stderr if fail else job.stdout

    cli('provider','Fixture',str(provider))
    thread=cli('new','1','Fixture').strip()
    for name,n in [('a',3),('b',2),('c',4)]:
        (project/f'{name}.txt').write_text('line\n'*n)
    for name,state in [('a.txt','candidate'), ('b.txt','active')]:
        cli('send',thread,'count lines in '+name)
        args=('brain','observe',thread,'lines',name)
        cli(*args,fail=True)
        cli('brain','observe',thread,'words',name,'--consent',fail=True)
        observation=json.loads(cli(*args,'--consent'))
        assert observation['verified'] is True and observation['status']==state, observation
        cli(*args,'--consent',fail=True)
    last=str(json.loads(cli('messages',thread))[-1]['id'])
    cli('edit',last,'0')
    cli('undo',last)
    cli('brain','observe',thread,'lines','b.txt','--consent',fail=True)
    provider.unlink()
    if not live:
        (project/'wrong-count').touch()
        error = cli('brain','run',thread,'count lines in c.txt','--consent',fail=True)
        assert 'disagreed' in error, error
        (project/'wrong-count').unlink()
    result=json.loads(cli('brain','run',thread,'count lines in c.txt','--consent'))
    assert result['text']=='4' and result['inference']==result['tokens']==0
    assert counter.read_text().splitlines()==['call','call']
    if live:
        for op in ('history','stats','actions'):
            assert json.loads(cli('brain',op,thread,'--consent'))
        explanation=json.loads(cli('brain','explain',thread,'count lines in c.txt','--consent'))
        assert explanation['status']=='active', explanation
        print(dict(replay=result, provider_calls=2))
    else:
        assert len((project/'shared.jsonl').read_text().splitlines())==4
    cli('brain','undo',thread,str(result['revision']),'--consent')
    if live:
        cli('brain','run',thread,'count lines in c.txt','--consent',fail=True)
    (project/'link.txt').symlink_to('a.txt')
    for path in ['link.txt','../outside.txt','/absolute.txt']:
        cli('brain','observe',thread,'lines',path,'--consent',fail=True)
    cli('brain','observe',thread,'elevate','a.txt','--consent',fail=True)
    if not live:
        assert len((project/'shared.jsonl').read_text().splitlines())==5



if Path(sys.argv[0]).name=='pbrain':
    rpc_fixture()
else:
    with tempfile.TemporaryDirectory() as home:
        exercise(Path(sys.argv[1]).resolve(strict=True),Path(home), '--live' in sys.argv[2:])
    print('PASS: two consented observations, verified answers, held-out replay, no further inference and undo')
