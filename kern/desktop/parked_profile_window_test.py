from profile_window_test import *
from clipboard_window_test import bind, offer, transfer
from forms.log import read

def park(program, root, slot=1):
    db,args=profiles(program,root)
    args += ["--slot",str(slot)]
    with window(program,root,None,args=args,slot=slot) as w:
        mouse(w)
        w.key(49,4)
        w.key(38,4)
        w.key(106)
        w.key(28)
        w.key(30)
        w.key(48)
        w.key(105,1)
        w.close()
    assert provider(program,db,args,slot)==b'Claude'
    key=(db/'sync-id').read_bytes().hex()
    def ask(cmd):
        return session(program,args[3],cmd,key,slot)
    with window(program,root,None,args=args,slot=slot) as w:
        mouse(w)
        click(w,114,286)
        w.close()
    view=ask(b'preview-view\n')
    rev=int(view.split()[2])
    out=ask(f'parked-providers {rev}\n'.encode())
    assert b'Claude' in out,out
    with window(program,root,None,args=[*args[:4],*args[6:]],slot=slot) as w:
        w.key(49,4)
        w.close()
    assert provider(program,db,args,slot)==b'Claude',ask(b'preview-view\n')
    assert ask(b'list\n').endswith(b'3 0 0 1 2 1 2\nab'),ask(b'list\n')
    print('PASS exact returning blank, changed delivery paths, reverse selection, slot',slot)

if __name__=='__main__':
    program=Path(sys.argv[1]).resolve()
    for slot in (1,2):
        with tempfile.TemporaryDirectory() as folder:
            park(program,Path(folder),slot)
