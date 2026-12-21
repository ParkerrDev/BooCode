from queue_window_test import bind, click, drain, messages, mouse, next_frame, offer, paste, saved, send_key, window
from pathlib import Path
import sys, tempfile
from send_window_test import fixture
from attachment_window_test import opening, choose, staged, delivery
from queue_files_window_test import queued
from forms.table import parse
from forms.storage import decode
import subprocess,time

from struct import unpack_from

def banner(program,text):
    atlas=program.with_suffix(".glyphs").read_bytes()
    n,=unpack_from("<I",atlas,4)
    codes=unpack_from(f"<{n}I",atlas,8)
    page=8+4*n+20*(n+1)*12
    bg=bytearray(bytes.fromhex("011288ff")*1120*26)
    pen=10
    for char in text:
        glyph=page+12*(1+codes.index(ord(char)))
        at,w,h,x,y,step=unpack_from("<IBBBBI",atlas,glyph)
        for i in range(w*h):
            alpha=atlas[at+i]
            offset=((18+y-128+i//w)*1120+pen+x-128+i%w)*4
            for j in range(offset,offset+3):
                bg[j]=(255*alpha+bg[j]*(255-alpha)+127)//255
        pen+=(step+32)//64
    return bg

def qrows(args):
    path,=args[3].glob('send.*.ktb')
    return decode(path.read_bytes()).rows

def compete(program,root):
    db,args=fixture(program,root)
    def store(*a,data=None):
        return subprocess.check_output([program.with_name('store'),db,*map(str,a)],input=data,timeout=10)
    with window(program,root,None,args=args) as w:
        bind(w);offer(w);mouse(w)
        paste(w,b'original')
        click(w,653,695)
        next_frame(w)
        w.ping()
        paste(w,b'next thought')
        turn=parse(store("begin",61,"Claude",data=b"elsewhere").decode()).rows[0][1]
        store("finish",61,turn,"assistant",8,data=b"done")
        click(w,631,620)
        top=banner(program,"Another turn arrived. Review your message before sending.")
        for i in range(10):
            if next_frame(w)[:len(top)]==top:
                break
        else:
            raise AssertionError("Missing competing turn notice")
        drain(w,lambda:len(qrows(args))==3)
        w.close()
    with window(program,root,None,args=args,size=(1420,900)) as w:
        w.ping();w.close()
    rows=qrows(args)
    assert len(rows)==3 and rows[2][9:11]==('','') and rows[2][-1]=='original',rows
    assert saved(program,db,args).endswith(b'\nnext thought')
    assert len(messages(program,db))==2
    assert not [r for r in parse(store('table','prompts',1).decode()).rows if 'original' in r]
    print("PASS competing first restored paused original with next thought and only outside turn")

def hard(program,root,files,later):
    db,args=fixture(program,root)
    note=root/'note.txt'
    note.write_bytes(b'original bytes')
    from rune.file_dialog.test_open import mock_portal
    with mock_portal([note]) as env:
      with window(program,root,None,args=args,bus=env['DBUS_SESSION_BUS_ADDRESS']) as w:
        bind(w);offer(w);mouse(w)
        if files:
            choose(w); old=staged(args)[0].read_bytes()
        paste(w,b'original')
        send_key(w,28)
        next_frame(w)
        w.ping()
        if later:
            paste(w,later)
            time.sleep(.65)
            w.ping()
        w.child.kill();w.child.wait(timeout=5)
    time.sleep(.2)
    with window(program,root,None,args=args) as w:
        w.ping();w.close()
    assert not messages(program,db)
    assert saved(program,db,args).endswith(b'\n'+(later or b'original'))
    if later:
        rows=qrows(args)
        assert len(rows)==3 and rows[2][-1]=='original' and rows[2][10]==''
        if files:
            assert not staged(args)
            assert queued(args)[0].read_bytes()==old
    elif files:
        assert staged(args)[0].read_bytes()==old and not queued(args)
    print('PASS crash',files,later)
def text(program,root): hard(program,root,False,b'original')
def file(program,root): hard(program,root,True,b'next')
def undo(program,root): hard(program,root,True,b'')
if __name__=='__main__':
    for t in sys.argv[2:] or ('compete','text','file','undo','delivery'):
        with tempfile.TemporaryDirectory() as d:
            print('START',t)
            globals()[t](Path(sys.argv[1]).resolve(),Path(d))
