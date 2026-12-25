from profile_window_test import *
from blank_window_test import tables

def inspect_db(db):
    result = tables(db)
    return tuple(len(result[k].rows) for k in ("projects", "panes", "threads", "messages"))

from attachment_window_test import staged

def selected(program,root,mixed=False):
    db,args=profiles(program,root,2)
    with window(program,root,None,args=args) as w:
        w.key(49,4)
        w.key(38,4)
        w.key(106)
        w.key(28)
        w.close()
    assert provider(program,db,args)==b'Claude'
    source=root/'private.txt'
    source.write_bytes(b'file only draft')
    with opening(program,root,args,[source]) as w:
        choose(w)
        if mixed: w.key(48)
    source.unlink()
    original,=args[3].glob('*.blank.*')
    before=original.read_bytes()
    assert b'file only draft' in before
    with window(program,root,None,args=args[:4] if mixed else args) as w:
        mouse(w)
        if mixed: w.key(14)
        click(w,114,330)
        w.close()
    parked=saved(program,db,args)
    assert b'3 0 0 1 0 0 0\n' in parked,parked
    assert provider(program,db,args)==b''
    # Send on another thread while the original provider is parked.
    prior=inspect_db(db)
    with window(program,root,None,args=args) as w:
        w.key(30)
        send_key(w,28)
        next_frame(w)
        send_key(w,1)
        completed(w)
        w.close()
    assert b'3 61 0 1 1 1 1\na' in saved(program,db,args), saved(program,db,args)
    assert inspect_db(db)[3] == prior[3]
    # Change path order, then resume offline. Keep exact file key through restart.
    with window(program,root,None,args=args[:4]) as w:
        w.key(49,4)
        w.close()
    assert provider(program,db,args)==b'Claude'
    with window(program,root,None,args=args) as w:
        assert original.read_bytes()==before
        send_key(w,28)
        next_frame(w)
        send_key(w,1)
        completed(w)
        w.close()
    assert not original.exists() and inspect_db(db)[2]==prior[2]+1
    child,=staged(args,63)
    assert b'file only draft' in child.read_bytes()
    print('PASS file-only park, unrelated send/Undo, offline restore, exact selection moved to real destination, prior offline clear',mixed)

def offline(program,root):
    db,args=profiles(program,root)
    with window(program,root,None,args=args[:4]) as w:
        mouse(w)
        w.key(49,4)
        w.key(30)
        click(w,114,286)
        w.close()
    with window(program,root,None,args=args) as w:
        w.key(49,4)
        w.close()
    assert provider(program,db,args)==b''
    assert saved(program,db,args).endswith(b'\na')
    print('PASS no provider remains empty despite configured default')

def no_text(program,root):
    db,args=profiles(program,root)
    with window(program,root,None,args=args) as w:
        mouse(w)
        w.key(49,4)
        w.key(38,4)
        w.key(106)
        w.key(28)
        click(w,114,286)
        w.key(49,4)
        w.close()
    assert provider(program,db,args)==b'Codex'
    print('PASS discarded empty blank returns to compatible default')

def stale(program,root):
    db,args=profiles(program,root)
    with window(program,root,None,args=args) as w:
        mouse(w)
        w.key(49,4)
        w.key(38,4)
        w.key(106)
        w.key(28)
        w.key(30)
        click(w,114,286)
        w.close()
    disable(db,'Claude')
    with window(program,root,None,args=args) as w:
        w.key(49,4)
        w.key(28)
        w.key(1)
        w.close()
    assert provider(program,db,args)==b'Claude'
    assert saved(program,db,args).endswith(b'\na')
    print('PASS disabled provider retained until explicit choice, no automatic delivery')

if __name__=='__main__':
    program=Path(sys.argv[1]).resolve()
    for case in (offline,no_text,stale,selected,lambda p,d:selected(p,d,True)):
        with tempfile.TemporaryDirectory() as folder: case(program,Path(folder))
