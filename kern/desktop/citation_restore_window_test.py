"""Saved citations preserve source identity through parking and restart."""
import struct
import subprocess
import sys
import tempfile
import zlib
from pathlib import Path

from citation_window_test import PREFIX, SIZE, bind, click, crop, mouse, saved, select, setup, window
from forms.storage import decode, encode
from forms.table import Table


def exercise(app, root, mode):
    db,args=setup(app,root)
    with window(app,root,None,args=args,size=SIZE) as w:
        bind(w)
        mouse(w)
        w.key(30)
        selected=select(w)
        click(w,466,177)
        if mode=='park':
            click(w,110,342)
            w.key(48)
        w.close()
    listing=saved(app,db,args)
    assert PREFIX+b'a' in listing,listing
    if mode=='park':
        assert listing.endswith(b'\nb'),listing
    if mode=='revision':
        p=db/'message_versions.ktb'
        p.write_bytes(encode(Table(decode(p.read_bytes()).columns,((2,5),))))
    if mode=='corrupt':
        p=next(args[3].glob('*.quotes.1'))
        p.write_bytes(p.read_bytes()[:-1])
    with window(app,root,None,args=args,size=SIZE) as w:
        bind(w)
        mouse(w)
        if mode=='park':
            click(w,110,286)
        if mode!='corrupt':
            mark=click(w,485,717)
            assert (crop(mark,438,200,160,22)==selected)==(mode!='revision')
            w.key(1)
        click(w,1180,717)
        w.close()
    after=saved(app,db,args)
    if mode=='corrupt':
        assert PREFIX+b'a' in after,after
    else:
        assert PREFIX not in after and b'\na' in after, after
    if mode=='park':
        assert after.endswith(b'\nb'),after


def packets(app,root):
    key='0123456789abcdef'*2
    def worker(data,ok=True):
        proc=subprocess.run([app.with_name('session'),root,key,'desktop','1'],
                            input=data,capture_output=True,timeout=10)
        assert proc.returncode==(0 if ok else 2), (proc.stderr,proc.stdout)
        return proc.stdout.split(b'\n',1)[1]
    block=b'> a\n> b\n\n'
    text=block*16+b'comment'
    record=struct.pack('<qqqIIIIIII',11,2,4,0,3,len(block),3,0,0,3)
    quotes=struct.pack('<I',16)+record*16
    header=b'checkpoint-quotes3 0 1 1056964608 1056964608 266000 1 2 3 4 0\nTest'
    rows=b'3 0 17 1 1 1 1\nx3 11 0 4 0 1 %d\n'%len(text)+text
    packet=header+rows+bytes(4)
    for bad in [quotes[:-1],struct.pack('<I',17),quotes.replace(record,bytes(52))]:
        worker(packet+bad,False)
        assert not list(root.glob('*.ktb'))
    assert worker(packet+quotes)==b'ok 1 2\n'
    def query(rev):
        return worker(b'read-quotes %d 3 11 0 4\n'%rev)
    def expected(rev):
        return b'editors %d %d\n'%(rev,len(quotes)+16*len(block))+quotes+block*16
    assert query(1)==expected(1)
    side=next(root.glob('*.quotes.1'))
    original=side.read_bytes()
    assert side.stat().st_mode==0o100600 and block not in original
    for offset in (0,4,36,40,48,52,56,60,68,76,84,88,92,124):
        bad=bytearray(original[:-4])
        bad[offset]^=1
        side.write_bytes(bad+struct.pack('<I',zlib.crc32(bad)))
        assert query(1)==b'editors 1 0\n',offset
        assert text in worker(b'list\n')
    side.write_bytes(original)
    before=next(root.glob('*.ktb')).read_bytes()
    token=worker(b'claim-view3 1 1 3 17\n').split()[2]
    assert query(2)==expected(2)
    image=next(root.glob('*.ktb'))
    current=image.read_bytes()
    image.write_bytes(before)
    assert query(1)==expected(1)
    image.write_bytes(current)
    worker(b'abort-view3 2 '+token+b'\n')
    assert query(3)==expected(3)
    assert worker(b'checkpoint-view3 3'+header.split(b' 0',1)[1]+rows)==b'ok 4 2\n'
    assert query(4)==b'editors 4 0\n'
    assert text in worker(b'list\n')


def keyboard_restart(app, root, case):
    from arabic_citation_window_test import select as drag, block

    name, body, left, right, y, text = case
    db, args = setup(app, root, body)
    with window(app, root, None, args=args, size=SIZE) as w:
        bind(w)
        mouse(w)
        w.key(30)
        selected = drag(w, left, right, y)
        assert block(w.key(15)) == selected
        w.key(28)
        w.close()
    expected = b"> " + text.encode() + b"\n\na"
    assert saved(app, db, args).endswith(expected), name
    with window(app, root, None, args=args, size=SIZE) as w:
        bind(w)
        mouse(w)
        row = 695 if name == "wrap" else 717
        assert block(click(w, 485, row)) == selected, name
        w.key(1)
        click(w, 1180, row)
        w.close()
    assert saved(app, db, args).split(b"\n", 3)[-1] == b"a", name


if __name__=='__main__':
    app=Path(sys.argv[1]).resolve()
    for mode in sys.argv[2:] or ['restart','park','revision','corrupt','packets']:
        if mode == 'keyboard':
            continue
        with tempfile.TemporaryDirectory() as d:
            if mode=='packets':
                packets(app,Path(d)/'private')
            else:
                exercise(app,Path(d),mode)
            print('PASS',mode,flush=True)

    if not sys.argv[2:] or sys.argv[2:] == ['keyboard']:
        from arabic_citation_window_test import CASES
        for case in CASES:
            with tempfile.TemporaryDirectory() as d:
                keyboard_restart(app, Path(d), case)
                print('PASS keyboard restart',case[0],flush=True)
