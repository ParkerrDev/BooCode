"""Exercise repository boundaries and GitHub navigation without external requests."""
from pathlib import Path
import json
import os
import sqlite3
import subprocess
import sys
import tempfile

STUB = r'''
import os, sys, json, subprocess
from pathlib import Path
root=Path(os.environ['HOME'])
with (root/'calls').open('a') as out:
    print(json.dumps(sys.argv[1:]),file=out)
assert sys.argv[1:5]==['api','--hostname','github.com','--method']
if sys.argv[5]!='GET':
    assert sys.argv[5] in ['POST','PUT'] and sys.argv[7:10]==['--input','-','--jq']
    payload=json.loads(input())
    with (root/'writes').open('a') as out:
        print(json.dumps([sys.argv[5],sys.argv[6],payload]),file=out)
    if payload.get('body')=='timeout':
        sys.exit(1)
    if sys.argv[5]=='PUT':
        print(json.dumps(dict(merged=True,sha='f'*40)))
    else:
        print(json.dumps(dict(id=17,number=7 if sys.argv[6].endswith('/pulls') else 9)))
    sys.exit(0)
url,flag,query=sys.argv[6:]
assert flag=='--jq' and os.environ['GH_PROMPT_DISABLED']=='1'
assert url.startswith(('repos/demo/repo/', 'search/issues?'))
head=(root/'head').read_text()
pr=dict(number=7,title='Read\x1b]0;unsafe\x07\u202e',state='open',user=dict(login='demo'),
        body='$(touch injected)',head=dict(sha=head,label='fork:work'),base=dict(ref='master'),
        pull_request={},labels=[dict(name='bug')],additions=1,deletions=0,changed_files=1)
if url.startswith('search/issues?'):
    from urllib.parse import parse_qs, urlsplit
    params=parse_qs(urlsplit(url).query,strict_parsing=True)
    q,=params['q']
    assert q.startswith('repo:demo/repo is:')
    assert params['per_page']==['20'] and len(params['page'])==1
    assert set(params)<=set(['per_page','page','sort','order','q'])
    repo='demo/unrelated' if 'different' in q else 'Demo/Repo'
    item=dict(pr,repository_url='https://api.github.com/repos/'+repo)
    if 'is:issue' in q and 'mismatch' not in q:
        item.pop('pull_request')
        item['number']=9
    data=dict(total_count=1501,incomplete_results='partial' in q,items=[item])
elif url.endswith('/pulls/7'):
    if (root/'change').exists():
        pr.update(json.loads((root/'change').read_text()))
    if (root/'detach').exists():
        import sqlite3
        with sqlite3.connect(root/'data'/'state.db') as db:
            db.execute('PRAGMA foreign_keys = ON')
            db.execute('DELETE FROM github_links WHERE thread=?', ((root/'detach').read_text(),))
    data=pr
elif url.endswith('/pulls?state=closed&per_page=20&page=2'):
    data=[pr]
elif url.endswith('/issues?state=open&per_page=20&page=1'):
    data=[pr]*19+[dict(pr,number=9,pull_request=None)]
elif url.endswith('/issues/9'):
    data=dict(pr,number=9,pull_request=None,state='closed' if (root/'change').exists() else 'open')
elif url.endswith('/issues/7'):
    data=pr
elif url.endswith(f'/commits/{head}/check-runs?per_page=20&page=1'):
    data=dict(check_runs=[dict(name='tests',conclusion='failure',head_sha=head)])
elif url.endswith('/pulls/7/files?per_page=20&page=1'):
    data=[dict(filename='main.rs',status='modified',additions=1,deletions=0,patch='+new')]
elif url.endswith('/pulls/7/reviews?per_page=20&page=1'):
    data=[dict(user=dict(login='reviewer'),state='APPROVED',commit_id=head)]
elif url.endswith('/pulls/7/comments?per_page=20&page=1'):
    data=[dict(path='main.rs',user=dict(login='reviewer'),line=7,side='RIGHT',body='inline',commit_id=head)]
elif url.endswith('/issues/7/comments?per_page=20&page=1'):
    data=[dict(user=dict(login='demo'),created_at='2026-01-01',body='conversation')]
elif url.endswith('/pulls/7/commits?per_page=20&page=1'):
    data=[dict(sha=head,commit=dict(message='change',author=dict(name='dev',date='2026-01-01')))]
else:
    sys.exit(1)
subprocess.run(['jq','-c',query],input=json.dumps(data),text=True,check=True)
'''


def check_views(gh,git,root):
    from urllib.parse import parse_qs, urlsplit
    calls = root/'calls'
    for args in [('pulls','--search','repo:other/private'), ('issues','--search','review:approved'),
                 ('pr',7,'--search','private'), ('pulls','--sort','anything'),
                 ('pulls',51,'--sort','newest'), ('pulls','--search','label:"open'),
                 ('pulls','--search','hi OR org:outside'), ('pulls','--search','x'*201),
                 ('save','name','pulls',2),('save','bad','issue',7)]:
        gh(*args,fail=True)
    assert not calls.exists()
    query = 'review-requested:@me draft:false label:"for review" "cache & tests"'
    saved,=gh('save','To review','pulls','all','--sort','updated','--search',query)['views']
    key=saved['id']
    assert saved['revision']==1 and saved['listing']['filter']['text']==query
    gh('save','to REVIEW','issues',fail=True)
    git('remote','set-url','origin','git@github.com:Demo/Other.git')
    assert gh('views')['views']==[]
    gh('view',key,fail=True)
    gh('remove',key,1,fail=True)
    assert not calls.exists()
    git('remote','set-url','origin','git@github.com:Demo/Repo.git')
    page=gh('view',key,2)
    assert page['entries'][0]['number']==7 and page['matches']==1501 and page['more']
    params=parse_qs(urlsplit(json.loads(calls.read_text())[5]).query)
    assert params==dict(q=['repo:demo/repo is:pr '+query],page=['2'],per_page=['20'],order=['desc'],sort=['updated'])
    updated,=gh('update',key,1,'Bugs','issues','closed','--sort','oldest','--search','label:bug partial')['views']
    assert updated['revision']==2 and updated['name']=='Bugs'
    gh('update',key,1,'Stale','issues',fail=True)
    gh('remove',key,1,fail=True)
    assert gh('views')['views']==[updated]
    issue=gh('view',key,50)
    assert issue['entries'][0]['number']==9 and not issue['more'] and issue['incomplete']
    parts=parse_qs(urlsplit(json.loads(calls.read_text().splitlines()[-1])[5]).query)
    assert parts['q']==['repo:demo/repo is:issue is:closed label:"bug" "partial"']
    assert parts['sort']==['created'] and parts['order']==['asc']
    for term in ['different','mismatch']:
        gh('issues','--search',term,fail=True)
    assert not gh('remove',key,2)['views']
    assert not (root/'writes').exists()
    print('PASS search scope, encoding, saved view revisions, partial results and page limits')


def exercise(app,root):
    env=dict(OMARCHYCODE_KEEP='off', PATH=str(root)+os.pathsep+os.environ['PATH'],HOME=str(root),
             PBRAINCODE_HOME=str(root/'data'))
    stub=root/'gh'
    stub.write_text(f'#!{sys.executable}\n'+STUB)
    stub.chmod(0o700)
    project=root/'project'
    other=root/'other'
    project.mkdir()
    other.mkdir()

    def cmd(exe,*args,fail=False,cwd=project,body=""):
        res=subprocess.run([exe,*map(str,args)],cwd=cwd,env=env,input=body,capture_output=True,text=True,timeout=10)
        assert bool(res.returncode)==fail,(args,res.stderr)
        return res.stdout.strip()

    def git(*args,**kwargs):
        return cmd('git',*args,**kwargs)

    def gh(*args,fail=False):
        raw=cmd(app,'github',1,*args,fail=fail)
        return None if fail else json.loads(raw)

    git('init','-q','-b','master')
    git('remote','add','origin','https://github.com.evil.invalid/demo/repo.git')
    gh('pulls',fail=True)
    assert not (root/'calls').exists()
    git('remote','set-url','origin','git@github.com:Demo/Repo.git')
    file=project/'file'
    for text in ['reviewed','local']:
        file.write_text(text)
        git('add','file')
        git('-c','user.name=fixture','-c','user.email=test@example.invalid','commit','-qm',text)
    file.write_text('dirty')
    head=git('rev-parse','HEAD^')
    (root/'head').write_text(head)
    for args in [('pulls','bad'),('issues',0),('checks','-1'),('issue','2?x'),('pr',7,2)]:
        gh(*args,fail=True)
    assert not (root/'calls').exists()
    check_views(gh,git,root)
    pull=gh('pulls','closed',2)
    assert pull['repo']=='demo/repo' and pull['entries'][0]['title']=='Read]0;unsafe'
    assert gh('pr',7)['entries'][0]['head']==head
    issues=gh('issues')
    assert issues['more'] and [i['number'] for i in issues['entries']]==[9]
    assert gh('issue',9)['entries'][0]['number']==9
    gh('issue',7,fail=True)
    for tab,marker in [('comments','conversation'),('files','+new'),('inline','line 7'),
                       ('checks','failure'),('reviews','APPROVED'),('commits',head)]:
        assert marker in str(gh(tab,7)['entries'])
    assert not (project/'injected').exists()
    gh('worktree','demo/repo',7,'0'*40,fail=True)
    gh('worktree','demo/other',7,head,fail=True)
    assert git('worktree','list','--porcelain').count('worktree ')==1
    assert gh('worktree','demo/repo',7,head)==2
    checkout=next((root/'data'/'worktrees').glob('*/checkout'))
    assert git('rev-parse','HEAD',cwd=checkout)==head
    assert (checkout/'file').read_text()=='reviewed' and file.read_text()=='dirty'
    gh('worktree','demo/repo',7,head,fail=True)
    cmd(app,'root',1,other)
    gh('pr',7,fail=True)
    assert gh('pr',7,'--folder',project)['repo']=='demo/repo'
    (root/'head').write_text('../not-a-commit')
    gh('checks',7,'--folder',project,fail=True)
    requests=[json.loads(line) for line in (root/'calls').read_text().splitlines()]
    assert all(req[4]=='GET' for req in requests)
    assert requests[-1][5]=='repos/demo/repo/pulls/7'
    (root/'head').write_text(head)
    def publish(action,fail=False,confirm='--confirm',repo='demo/repo'):
        options=[confirm] if confirm else []
        return cmd(app,'github',1,'publish',repo,*options,'--folder',project,fail=fail,body=json.dumps(action))

    note=dict(action='comment',number=7,body='Hello $(touch injected)\nNext')
    review=dict(action='review',number=7,head=head,event='REQUEST_CHANGES',body='Fix this',
                comments=[dict(path='main.rs',side='RIGHT',line=8,body='inline')])
    merge=dict(action='merge',number=7,head=head,method='squash')
    publish(note,fail=True,confirm='')
    publish(note,fail=True,repo='other/team')
    publish(dict(note,extra='unexpected'),fail=True)
    publish(dict(review,head='f'*40),fail=True)
    publish(dict(merge,head='f'*40),fail=True)
    publish(dict(review,body=''),fail=True)
    assert not (root/'writes').exists()
    assert json.loads(publish(note))['id']==17
    publish(review)
    assert json.loads(publish(merge))['merged']
    publish(dict(action='issue',title='Bug',body='Steps'))
    publish(dict(action='pull',title='PR',body='Change',head='topic',base='master',draft=True))
    publish(dict(note,body='timeout'),fail=True)
    writes=[json.loads(line) for line in (root/'writes').read_text().splitlines()]
    assert writes==[
        ['POST','repos/demo/repo/issues/7/comments',dict(body=note['body'])],
        ['POST','repos/demo/repo/pulls/7/reviews',dict(commit_id=head,event='REQUEST_CHANGES',body='Fix this',comments=review['comments'])],
        ['PUT','repos/demo/repo/pulls/7/merge',dict(sha=head,merge_method='squash')],
        ['POST','repos/demo/repo/issues',dict(title='Bug',body='Steps')],
        ['POST','repos/demo/repo/pulls',dict(title='PR',body='Change',head='topic',base='master',draft=True)],
        ['POST','repos/demo/repo/issues/7/comments',dict(body='timeout')]]
    assert not (project/'injected').exists()
    exercise_links(cmd,app,root,project)
    print('Explicit issue, pull, comment, review and merge requests passed without automatic retries')
    print('GitHub reads, filters, checks, invalid origins, stale heads and worktree isolation passed')


def exercise_links(cmd,app,root,project):
    cmd(app,'provider','Fixture','cat')
    thread=cmd(app,'new',1,'Fixture')
    other=cmd(app,'new',1,'Fixture')
    wrong=cmd(app,'new',2,'Fixture')
    pr='https://github.com/demo/repo/pull/7'
    issue='https://github.com/demo/repo/issues/9'
    def links(t):
        return [x['url'] for x in json.loads(cmd(app,'github','links',t))]
    def publish(t,payload,fail=False):
        return cmd(app,'github',1,'publish','demo/repo','--confirm','--thread',t,'--folder',project,
                   body=json.dumps(payload),fail=fail)

    start=(root/'writes').read_text()
    publish(wrong,dict(action='issue',title='Bad target',body='No'),fail=True)
    assert (root/'writes').read_text()==start
    cmd(app,'alerts','enable',1,'demo/repo')
    assert json.loads(publish(thread,dict(action='pull',title='PR',body='test',base='master',head='changes')))['linked']
    assert json.loads(publish(thread,dict(action='issue',title='Repro',body='Steps')))['linked']
    assert links(thread)==[issue,pr] and not links(other)
    cmd(app,'github','link',thread,pr.replace('demo','Demo')+'/')
    assert links(thread)==[issue,pr]
    cmd(app,'github','linked',other,pr,fail=True)
    cmd(app,'github','link',other,pr)
    assert json.loads(cmd(app,'github','linked',other,pr))['query']['number']==7
    exercise_refresh(cmd,app,root,thread,other,pr,issue)
    for bad in [pr+'?key=bad',pr+'/files',pr.replace('github.com','github.com.invalid'),pr.replace('pull','issues')]:
        cmd(app,'github','link',thread,bad,fail=True)
    cmd(app,'alerts','link',other,'demo/repo','pr:7',fail=True)
    cmd(app,'alerts','link',thread,'demo/repo','pr:7')
    calls=(root/'calls').read_text()
    cmd(app,'github','unlink',thread,pr)
    assert links(thread)==[issue] and links(other)==[pr]
    cmd(app,'alerts','link',other,'demo/repo','pr:7',fail=True)
    assert (root/'calls').read_text()==calls
    (root/'detach').write_text(other)
    cmd(app,'github','linked',other,pr,fail=True)
    assert not links(other)
    print('Scoped links, automatic association, offline unlink and independent CI routing passed')


def exercise_refresh(cmd,app,root,thread,other,pr,issue):
    def rows(t):
        return json.loads(cmd(app,'github','links',t))

    writes=(root/'writes').read_text()
    original=rows(other)
    assert original[0]['status']=='open' and original[0]['checked_at']
    with sqlite3.connect(root/'data'/'state.db') as db:
        db.execute('DELETE FROM github_link_status WHERE thread=? AND url=?',(thread,issue))
    assert rows(thread)[0]['status'] is None
    change=root/'change'
    for payload,expected in [
        (dict(draft=True),'draft'), (dict(draft=True,state='closed'),'closed'),
        (dict(merged=True,state='closed',title='Shipped'),'merged')
    ]:
        change.write_text(json.dumps(payload))
        cmd(app,'github','linked',thread,pr)
        assert rows(thread)[1]['status']==expected
    cmd(app,'github','linked',thread,issue)
    saved=rows(thread)
    assert saved[0]['status']=='closed' and saved[1]['title']=='Shipped'
    change.write_text(json.dumps(dict(state='unexpected',title='Ignore this')))
    cmd(app,'github','linked',thread,pr,fail=True)
    assert rows(thread)==saved and rows(other)==original
    assert (root/'writes').read_text()==writes
    change.unlink()
    print('Linked status, legacy cache recovery, stale reads and thread isolation passed')


with tempfile.TemporaryDirectory() as folder:
    exercise(Path(sys.argv[1]).resolve(strict=True),Path(folder).resolve())
