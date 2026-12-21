"""Drag, copy, cite and reveal a saved reply through an isolated socket."""
from pathlib import Path
import sys
import tempfile

from reference_window_test import bind, mouse, saved, window, desk, SIZE, message
from clipboard_window_test import publish, request, read_copy
from forms.storage import decode, encode
from forms.table import Table

BODY='First **bold** and `code` in a reply.\n\nAnother paragraph.'
SELECTED=b'First bold and code in a'
PREFIX=b'> '+SELECTED+b'\n\n'


def setup(app, root, body=BODY):
    db,args,_=desk(app,root)
    for key,rows in [('messages',[(1,1,'user','go',None),(2,1,'assistant',body,None)]),
                     ('message_versions',[(2,4)])]:
        target=db/(key+'.ktb')
        target.write_bytes(encode(Table(decode(target.read_bytes()).columns,tuple(rows))))
    return db,args


def crop(data, x=438, y=158, w=80, h=38):
    return b''.join(data[(i*SIZE[0]+x)*4:(i*SIZE[0]+x+w)*4] for i in range(y,y+h))


def select(w, start=439, end=598):
    w.peer.sendall(message(7,0,9,8,start*256,210*256)+message(7,3,10,11,272,1))
    beginning=w.frame()
    w.peer.sendall(message(7,2,11,end*256,210*256))
    drag=w.frame()
    assert crop(drag)==crop(beginning), 'toolbar before release'
    assert crop(drag,438,200,160,22)!=crop(beginning,438,200,160,22), 'selection'
    w.peer.sendall(message(7,3,12,13,272,0))
    ready=w.frame()
    assert crop(ready)!=crop(beginning), 'missing toolbar'
    return crop(drag,438,200,160,22)


def click(w,x,y):
    w.peer.sendall(message(7,0,13,8,x*256,y*256)+message(7,3,14,15,272,1)
                   +message(7,3,16,17,272,0))
    return w.frame()


def check(app, root, action):
    body=BODY if action!='plain' else 'First plain text and code in a reply.'
    expected=SELECTED if action!='plain' else b'First plain text and code'
    db,args=setup(app,root,body)
    with window(app,root,None,args=args,size=SIZE) as w:
        bind(w)
        mouse(w)
        initial=w.key(30)
        if action=='reverse':
            selection=select(w,598,439)
        else:
            selection=select(w)
        publish(w)
        ready=w.frame()
        actual=read_copy(request(w))
        assert actual==expected, ('rendered',actual,expected)
        if action.startswith('key_'):
            focused=w.key(15)
            assert crop(focused)!=crop(ready), 'no keyboard focus ring'
            assert crop(focused,438,200,160,22)==selection, 'lost selection on Tab'
            if action=='key_cancel':
                assert w.key(1)==initial
                wanted=b'a'
            else:
                added=w.key(28 if action=='key_enter' else 57)
                assert crop(added)!=crop(focused)
                assert crop(click(w,485,717),438,200,160,22)==selection
                wanted=PREFIX+b'a'
        elif action=='escape':
            assert w.key(1)==initial
            wanted=b'a'
        else:
            added=click(w,466,177)
            wanted=b'> '+expected+b'\n\na'
            if action=='source':
                mark=click(w,485,717)
                assert crop(mark,438,200,160,22)==selection, 'source span'
                assert crop(mark,0,0,780,26)==crop(added,0,0,780,26)
                assert w.key(1)==added
            if action=='remove':
                click(w,1180,717)
                wanted=b'a'
            if action=='undo':
                w.key(44,4)
                w.key(44,5)
            if action=='multiple':
                select(w)
                click(w,466,177)
                wanted=PREFIX*2+b'a'
        w.close()
    actual=saved(app,db,args).split(b'\n',3)[-1]
    assert actual==wanted, ('draft',actual,wanted)
    with window(app,root,None,args=args,size=SIZE) as w:
        bind(w)
        w.key(30,4)
        publish(w)
        assert read_copy(request(w))==wanted
        w.close()


if __name__=='__main__':
    for action in sys.argv[2:] or ('source','reverse','remove','undo','escape','plain','multiple','key_enter','key_space','key_cancel'):
        with tempfile.TemporaryDirectory() as d:
            check(Path(sys.argv[1]).resolve(), Path(d),action)
            print('PASS citation',action,flush=True)
