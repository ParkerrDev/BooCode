"""Exercise bs transport selection, saved state, ticket lifetimes and failed streams."""
from pathlib import Path
import json
import os
import subprocess
import sys
import tempfile
import time


def shell():
    args=sys.argv[1:]
    mode=Path('mode').read_text()
    with Path('log').open('a') as log:
        print(args[0],file=log)
    if args == ['--help']:
        print('  bs protocol-old\n  bs rpc-legacy' if mode=='legacy' else '  bs protocol v1\n  bs rpc')
        return
    if mode=='legacy':
        assert args[0]=='run' and args[-1].startswith('Task: ')
        print('legacy response')
        return
    if args==['protocol']:
        caps='turn text tool tool_done progress usage permission cancel resume result'.split()
        print(json.dumps(dict(version=2 if mode=='version' else 1,
                              capabilities=caps[:-1] if mode=='missing' else caps)))
        return
    assert args==['rpc','--ask','--quiet','--model','local/test']
    req=json.loads(input())
    assert req['version']==1 and req['op']=='turn' and req['model']=='local/test'
    assert req['text']==mode and bool(req['id'])
    if mode=='resume':
        assert req['session']=='private'
    elif mode in ('fresh','after-edit','recover'):
        assert 'session' not in req

    def emit(kind, **data):
        print(json.dumps(dict(version=1,id='invalid' if mode=='wrong' else req['id'],type=kind,**data)),flush=True)

    emit('start',session='private',model='local/test')
    emit('progress',message='reading')
    emit('tool',name='read',brief='fixture')
    emit('tool_done',name='read',failed=False,lines=1)
    emit('usage',input=20,output=4,cached=3,window=512,budget=80)
    emit('text',text='intermediate')
    if mode=='partial':
        return
    if mode=='error':
        emit('error',message='fixture failure')
        sys.exit(1)
    if mode in ('approve','deny','stop'):
        emit('permission',what='write example.txt')
        response=json.loads(input())
        assert response==dict(op='approve',version=1,id=req['id'],allow=mode=='approve')
        if response['allow']:
            Path('example.txt').write_text('approved')
    emit('result',session='other' if mode=='mismatch' else 'private',text='final '+mode)
    if mode=='trailing':
        emit('text',text='too late')
    if mode=='exit':
        sys.exit(1)


def exercise(app, root, old):
    project=root/'project'
    project.mkdir()
    env=dict(OMARCHYCODE_KEEP='off', HOME=str(root),PATH=str(root)+os.pathsep+os.environ['PATH'],OMARCHYCODE_HOME=str(root/'data'))
    stub=root/'bs'
    stub.write_text(f'#!{sys.executable}\n'+Path(__file__).read_text())
    stub.chmod(0o700)
    mode=project/'mode'
    log=project/'log'

    def cli(*args, fail=False, exe=app):
        run=subprocess.run([exe,*args],env=env,cwd=project,timeout=8,text=True,capture_output=True)
        assert bool(run.returncode)==fail,(args,run.stderr)
        return run.stderr if fail else run.stdout.strip()

    cli('provider','Migrated','bs','run','--ask','--quiet',exe=old)
    tid=cli('new','1','Migrated',exe=old)
    cli('model',tid,'local/test',exe=old)
    mode.write_text('legacy')
    assert cli('send',tid,'old task',exe=old)=='legacy response'
    assert cli('send',tid,'another old task')=='legacy response'
    assert log.read_text().splitlines()[-2:]==['--help','run']
    assert len(json.loads(cli('messages',tid)))==4
    for case in ['fresh','resume','after-edit']:
        mode.write_text(case)
        assert cli('send',tid,case)=='final '+case
        answer=json.loads(cli('messages',tid))[-1]
        assert answer['body']=='final '+case
        if case=='resume':
            cli('edit',str(answer['id']),'edited')
    assert json.loads(cli('shell-usage',tid))==dict(input=20,output=4,cached=3,window=512,budget=80)
    for case in ['version','missing','wrong','partial','error','mismatch','trailing','exit']:
        mode.write_text(case)
        log.write_text('')
        cli('send',tid,case,fail=True)
        expected=[] if case in ('missing','version') else ['rpc']
        assert log.read_text().splitlines()==['--help','protocol',*expected]
        assert json.loads(cli('messages',tid))[-1]['role']=='error'
        assert json.loads(cli('inspect',tid))['status']=='failed'

    last='stale'
    for case in ['deny','stop','approve']:
        mode.write_text(case)
        proc=subprocess.Popen([app,'send',tid,case],env=env,cwd=project,stdout=subprocess.PIPE,stderr=subprocess.PIPE)
        try:
            for _ in range(80):
                ticket=json.loads(cli('permission',tid))
                if ticket or proc.poll() is not None:
                    break
                time.sleep(.04)
            assert ticket and ticket['what']=='write example.txt'
            cli('approve',tid,last,fail=True)
            last=ticket['ticket']
            if case=='stop':
                cli('stop',tid,json.loads(cli('inspect',tid))['turn'])
            else:
                cli(case,tid,last)
            _,err=proc.communicate(timeout=5)
            assert bool(proc.returncode)==(case=='stop'),err
            assert f'Review with boocode permission {tid}\n'.encode() in err, err
            assert json.loads(cli('permission',tid)) is None
            cli('approve',tid,last,fail=True)
            assert (project/'example.txt').exists()==(case=='approve')
        finally:
            proc.kill()
            proc.wait()
    mode.write_text('recover')
    cli('edit',str(json.loads(cli('messages',tid))[-1]['id']),'new task')
    cli('send',tid,'recover')


if Path(sys.argv[0]).name=='bs':
    shell()
else:
    with tempfile.TemporaryDirectory() as tmp:
        exercise(Path(sys.argv[1]).resolve(),Path(tmp),Path(sys.argv[-1]).resolve())
    print('PASS: legacy profile, negotiated session, restart, edit, malformed streams, deny, cancel and single-use approvals')
