"""Pinned Unicode comment replay through a private socket and session worker."""
import sys
import tempfile
from pathlib import Path
from citation_window_test import (SIZE, bind, mouse, setup, select, click, saved, window, crop,
                                  publish, read_copy, request, encode, decode, Table)
from clipboard_window_test import offer, transfer

BUBBLE='🫧'
LIMIT=BUBBLE*4000

def fixture(app,root):
    db,args=setup(app,root,'Reply 1')
    file=db/'messages.ktb'
    columns=decode(file.read_bytes()).columns
    file.write_bytes(encode(Table(columns,((1,1,'user','Prompt 1',None),(2,1,'assistant','Reply 1',None)))))
    return db,args

def replay(app,root,mode):
    db,args=fixture(app,root)
    expected=LIMIT
    paste=expected+'x'
    if mode=='boundary':
        expected='界'*7999
        paste=expected+BUBBLE+'x'
    if mode=='multiline':
        paste='  why?  '
        expected=paste+'\na'
    with window(app,root,None,args=args,size=SIZE) as w:
        bind(w)
        mouse(w)
        if mode=='multiline':
            w.key(48)
        mark=select(w,439,470)
        click(w,466,177)
        click(w,1074,717)
        offer(w)
        transfer(w,paste.encode())
        w.frame()
        if mode!='boundary':
            w.key(28,1)
        if mode=='multiline':
            w.key(30)
            w.key(28)
        w.close()
    with window(app,root,None,args=args,size=SIZE) as w:
        bind(w)
        mouse(w)
        y=next(i for i in range(560,740) if any(w.initial[(i*SIZE[0]+1074)*4:(i*SIZE[0]+1074)*4+3]))+26
        click(w,1074,y)
        w.key(30,4)
        publish(w)
        actual=read_copy(request(w))
        assert actual==expected.encode(), ('restored comment',len(actual),len(expected.encode()),actual[-12:])
        w.key(1)
        selected=click(w,485,y)
        assert crop(selected,438,200,160,22)==mark, 'original quote'
        w.key(1)
        w.close()
    body=saved(app,db,args).split(b'\n',3)[-1]
    assert body==b'> Repl\n'+expected.encode()+b'\n\n'+(b'b' if mode=='multiline' else b''),len(body)
    print('PASS',mode,'restart and source',len(actual),'bytes',len(expected.encode('utf-16-le'))//2,'UTF-16 units')

if __name__=='__main__':
    for mode in sys.argv[2:] or ('limit','boundary','multiline'):
        with tempfile.TemporaryDirectory() as d:
            replay(Path(sys.argv[1]).resolve(),Path(d),mode)
