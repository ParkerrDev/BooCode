"""Exercise live citation routing through an isolated compositor and local provider."""
import hashlib
import re
import select as poll
import tempfile
import time
from pathlib import Path
from citation_window_test import bind, mouse, setup, window, SIZE, message, click, saved
from pixel_test import image

from workspace_window_test import projects
from citation_window_test import crop
from clipboard_window_test import offer,transfer
from forms.storage import decode,encode
from forms.table import Table
import sys


def ready(w,limit=.09):
    return poll.select([w.peer],[],[],limit)[0]

def frame(w):
    result=w.frame()
    while ready(w):
        result=w.frame()
    return result

BANNER='5b7ea7f592f88824ffc57561602f0c0c84af3481c64411c2742ed079a74570f4'

def marked(data):
    # The activity label changes the baseline by six pixels. Compare
    # the full top edge of the highlight, excluding the antialiased text.
    edge='2fedb97af1d43ce61fa8a6d356ec77ef931a027f599849fe66ddd503a4e7ff74'
    return any(hashlib.sha256(crop(data,438,y,152,1)).hexdigest()==edge for y in range(370,455))

def fixture(app,root):
    db,args=setup(app,root,'Reply 1')
    (db/"provider_profiles.ktb").unlink()
    (db/"provider_args.ktb").unlink()
    for key,rows in [('messages',[(1,1,'user','Prompt 1',None),(2,1,'assistant','Reply 1',None)]),('message_versions',[]),
                     ('github_links',[]),('threads',[(1,1,None,'New thread','Claude','idle',None)])]:
        file=db/(key+'.ktb')
        file.write_bytes(encode(Table(decode(file.read_bytes()).columns,tuple(rows))))
    peer=root/'peer'
    code='''#!/usr/bin/python3
import json, sys, time
from pathlib import Path

def gate(name):
    for _ in range(3000):
        if Path(__file__).with_name(name).exists():
            return
        time.sleep(.01)
    raise RuntimeError(name)

def emit(**event):
    print(json.dumps(event), flush=True)

letter = sys.stdin.read()
Path(__file__).with_name("sent").write_text(letter)
gate("text")
emit(type="stream_event", event=dict(delta=dict(type="text_delta", text="Inspect the **shared draft** carefully.")))
gate("extend")
emit(type="stream_event", event=dict(delta=dict(type="text_delta", text="\\n\\nThe next paragraph is here.")))
gate("finish")
emit(type="result", subtype="success", result="Inspect the **shared draft** carefully.\\n\\nThe next paragraph is here.\\n\\nThe next paragraph is here.")
'''
    peer.write_text(code);peer.chmod(0o700)
    return db,[*args,'--delivery',f'Claude={peer}']
def rows(app,db):
    return projects(app,db,'messages','1').splitlines()[1:]
def prep(w):
    bind(w);mouse(w);offer(w)
    w.frame=lambda:image(w.peer,*SIZE,None,slots=w.slots)
def begin(app,db,root,w,body):
    transfer(w,body); frame(w)
    w.key(28)
    end=time.monotonic()+20
    while not (root/'sent').exists():
        if time.monotonic()>end:raise AssertionError(rows(app,db))
        if ready(w): w.frame()
    if ready(w):frame(w)
    (root/'text').touch()
    return frame(w)
def selection(w,y):
    x=439
    w.peer.sendall(message(7,0,9,8,x*256,y*256)+message(7,3,10,11,272,1)); w.frame()
    w.peer.sendall(message(7,2,11,(x+144)*256,y*256))
    drag=w.frame()
    w.peer.sendall(message(7,3,12,13,272,0)); shown=w.frame()
    assert shown!=drag
    added=click(w,466,y-30)
    assert added!=shown
    return drag
def finish(app,db,w,count):
    end=time.monotonic()+24
    while len(rows(app,db))<count or len(Path(f'/proc/{w.child.pid}/task/{w.child.pid}/children').read_text().split())>1:
        assert time.monotonic()<end,rows(app,db)
        if ready(w): w.frame()
    while ready(w):w.frame()
    assert len(rows(app,db))==count

def run(app,root,mode):
    db,args=fixture(app,root)
    with window(app,root,None,args=args,size=SIZE) as w:
        prep(w)
        begin(app,db,root,w,b'begin')
        live=projects(app,db,'table','live_turns','1')
        identity=re.search(rb'"([0-9a-f]{32})"',live)[1]
        y=400
        mark=selection(w,y)
        first=crop(mark,438,390,152,22)
        live=click(w,485,717)
        assert marked(live) and crop(live,438,390,152,22)==first, 'live range'
        w.key(1)
        if mode=='stopped':
            w.key(1)
            finish(app,db,w,4)
            assert b'"Stopped"' in rows(app,db)[3]
            for gate in ('extend','finish'):
                (root/gate).touch()
            retry=list(args)
            retry[3]=root/'other'
            with window(app,root,None,args=retry,size=SIZE) as v:
                prep(v)
                transfer(v,b'retry'); frame(v)
                v.key(28)
                finish(app,db,v,6)
                v.close()
            assert b'"retry"' in rows(app,db)[4]
            assert b'Inspect the **shared draft** carefully.' in rows(app,db)[5]
            turns=re.findall(rb'"([0-9a-f]{32})"',projects(app,db,'table','reply_turns','1'))
            assert len(turns)==2 and identity==turns[0] and turns[1]!=identity
            print("PASS retry recorded a distinct turn for the same words")
            baseline=w.key(19,4)
            if ready(w):
                baseline=frame(w)
            blocked=click(w,485,717)
            header=SIZE[0]*26*4
            print("BANNER",hashlib.sha256(blocked[:header]).hexdigest())
            assert blocked[header:]==baseline[header:],'retry selected'
            assert hashlib.sha256(blocked[:header]).hexdigest()==BANNER,'no saved reply warning'
            assert blocked[:header]!=baseline[:header],'missing warning'
            w.key(1)
        else:
            (root/'extend').touch()
            frame(w)
            (root/'finish').touch()
            finish(app,db,w,4)
            proof=projects(app,db,'table','reply_turns','1')
            assert identity in proof
            print("PASS saved reply for original turn")
            mark=click(w,485,717)
            assert marked(mark),'saved range'
            w.key(1)
        w.close()
    data=saved(app,db,args)
    print("PASS draft", data.split(b"\n",3)[-1])
    assert data.endswith(b'> Inspect the shared dr\n\n'),'retained excerpt'
    rev=int(data.splitlines()[0].split()[2])
    side=next(args[3].glob(f'*.quotes.{rev%2}')).read_bytes()
    assert identity in side
    with window(app,root,None,args=args,size=SIZE) as w:
        mouse(w)
        mark=click(w,485,717)
        if mode=='stopped':
            assert mark[:header]==blocked[:header] and mark[header:]==w.initial[header:],'reopened warning'
        else:
            assert marked(mark),'reopened range'
        w.close()
    print('PASS',mode,'turn provenance and restart')

if __name__=='__main__':
    for name in sys.argv[2:] or ['finished','stopped']:
        with tempfile.TemporaryDirectory() as d:
            run(Path(sys.argv[1]).resolve(),Path(d),name)
