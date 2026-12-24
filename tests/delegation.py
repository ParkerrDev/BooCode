"""Drive multiple disposable agents across restarts and a real Git worktree."""
from pathlib import Path
import json
import os
import subprocess
import sys
import tempfile
import time

SHELL = r'''
import json, sys, os
assert "ANTHROPIC_API_KEY" not in os.environ
if sys.argv[1:] == ["--help"]:
    print("  bs protocol\n  bs rpc")
elif sys.argv[1:] == ["protocol"]:
    print(json.dumps(dict(version=1, capabilities="turn text tool tool_done progress usage permission cancel resume result".split())))
else:
    assert sys.argv[1:] == ["rpc", "--ask"]
    req=json.loads(input())
    assert 'before delegation' in req['text'] and 'verify' in req['text']
    def emit(kind, **fields):
        print(json.dumps(dict(version=1,id=req['id'],type=kind,**fields)),flush=True)
    emit('start',session='isolated',model='example/model')
    emit('tool',name='ls',brief='project')
    emit('tool_done',name='ls',failed=False,lines=1)
    emit('tool',name='read',brief='example.txt')
    emit('permission',what='read example.txt')
    assert json.loads(input()) == dict(version=1,id=req['id'],op='approve',allow=False)
    emit('tool_done',name='read',failed=True,lines=0)
    emit('result',session='isolated',text='operation denied')
'''


def exercise(app, root):
    project=root/'project'
    project.mkdir()
    env=dict(OMARCHYCODE_KEEP='off', HOME=str(root), PATH=str(root)+os.pathsep+os.environ['PATH'],
             PBRAINCODE_HOME=str(root/'data'), ANTHROPIC_API_KEY='synthetic')
    shell=root/'bs'
    shell.write_text(f'#!{sys.executable}\n'+SHELL)
    shell.chmod(0o700)

    def cli(*args, fail=False, exe=app):
        res=subprocess.run([exe,*map(str,args)],cwd=project,env=env,capture_output=True,text=True,timeout=12)
        assert bool(res.returncode)==fail,(args,res.stderr)
        return res.stdout.strip()

    def wait_for(thread, predicate):
        for _ in range(150):
            rows=json.loads(cli('children',parent))
            row=next(r for r in rows if r['thread']==thread)
            if predicate(row):
                return row
            time.sleep(0.025)
        raise AssertionError(row)

    cli('init','-q','-b','master',exe='git')
    file=project/'tracked'
    file.write_text('committed\n')
    cli('add','tracked',exe='git')
    cli('-c','user.name=fixture','-c','user.email=test@example.invalid','commit','-qm','fixture',exe='git')
    file.write_text('uncommitted\n')
    cli('provider','Parent','cat')
    cli('provider','Child','sh','-c','test -z "$ANTHROPIC_API_KEY" && cat')
    cli('provider','Checkout','sh','-c','git branch --show-current; cat tracked; cat')
    cli('provider','Slow','sh','-c','cat; sleep 30')
    cli('provider','Broken','false')
    cli('provider','Shell','bs','run','--ask')
    parent=cli('new',1,'Parent')
    other=cli('new',1,'Parent')
    cli('send',parent,'initial')
    cli('edit',1,'before delegation')
    assert 'before delegation' in cli('delegate',parent,'Child','read')
    child=json.loads(cli('children',parent))[0]['thread']
    slow=json.loads(cli('delegate',parent,'Slow','--background','work'))
    try:
        assert wait_for(slow['thread'],lambda r:r['output_bytes']>0)['turn']==slow['turn']
        shell_id=json.loads(cli('delegate',parent,'Shell','--background','verify'))['thread']
        assert wait_for(shell_id,lambda r:r['approval_pending'])['tools']>0
        cli('edit',1,'private revision')
        cli('send',parent,'private follow-up')
        assert 'private' not in cli('send',child,'continue')
        assert cli('delegate',parent,'Checkout','--task-only','--worktree','review/test','check').splitlines()==[
            'review/test','committed','check']
        latest=json.loads(cli('children',parent))[0]
        assert latest['isolated'] and not latest['has_history'] and latest['project']!=1
        assert file.read_text()=='uncommitted\n'
        cli('collect',other,latest['thread'],fail=True)
        cli('collect',parent,slow['thread'],fail=True)
        cli('delegate',parent,'Broken','fail',fail=True)
        broken=json.loads(cli('children',parent))[0]
        assert broken['status']=='failed'
        cli('collect',parent,broken['thread'],fail=True)
        ticket=json.loads(cli('permission',shell_id))['ticket']
        cli('deny',shell_id,ticket)
        wait_for(shell_id,lambda r:r['status']=='idle')
        assert json.loads(cli('collect',parent,shell_id))['text']=='operation denied'
    finally:
        cli('stop',slow['thread'],slow['turn'])
    wait_for(slow['thread'],lambda r:r['status']=='stopped')
    cli('collect',parent,slow['thread'],fail=True)
    cli('provider','Coordinator','sh','-c','cat >/dev/null; "$0" delegate here Child --task-only -- nested',app)
    coordinator=cli('new',1,'Coordinator')
    assert cli('send',coordinator,'start')=='nested'
    nested=json.loads(cli('children',coordinator))[0]
    assert json.loads(cli('collect',coordinator,nested['thread']))['text']=='nested'
    print('Delegation passed for parent edits, parallel progress, denied tools, isolation, collection and cancellation')


with tempfile.TemporaryDirectory() as folder:
    exercise(Path(sys.argv[1]).resolve(strict=True), Path(folder).resolve())
