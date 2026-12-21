"""A fresh quote side chat keeps an older draft in the same physical slot."""
from pathlib import Path
import struct
import subprocess
import sys
import tempfile
import time

from citation_window_test import SIZE, bind, click, crop, desk, message, mouse, window
from clipboard_window_test import offer, publish, read_copy, request, transfer
from forms.storage import decode, encode
from forms.table import Table
from pane_window_test import private_layout
from pixel_test import image
from private_window_test import session


def fixture(program, root, mode):
    db, args, _ = desk(program, root)
    messages = [(2*i+j-1, 1, role, f'{label} {i}', None)
                for i in range(1, 6) for j, role, label in [(0, 'user', 'Prompt'), (1, 'assistant', 'Reply')]]
    for k, rows in [('messages', messages), ('message_versions', [])]:
        p = db / (k+'.ktb')
        p.write_bytes(encode(Table(decode(p.read_bytes()).columns, tuple(rows))))
    if mode == 'clean':
        return db, args
    key = (db/'sync-id').read_bytes().hex()
    old = b'Different conversation'
    req = b'checkpoint-view3 0 1 1056964608 1056964608 266000 1 2 1 0 5\nCodex'
    req += b'1 1 0 1 0 0 0\n1 0 0 2 3 11 %d\n' % len(old) + old
    if mode == 'marked':
        req = req.replace(b'0 5\nCodex', b'0 261\nCodex')
    req += b'checkpoint-view3 1 1 1056964608 1056964608 266000 1 1 1 0\n1 1 0 1 0 0 0\n'
    assert session(program, args[3], req, key).endswith(b'ok 1 1\nok 2 1\n')
    return db, args


def view(args, focus, provider):
    rows = decode(next(args[3].glob('*.ktb')).read_bytes()).rows
    assert rows[0][5] == focus, ('focus', rows[0][5])
    raw = bytes.fromhex(rows[0][-1].split('~')[0])
    panes = [(p,t,b,s,name[:n]) for p,t,b,n,s,name in struct.iter_unpack('<QQQII48s',raw[16:])]
    expected = [(1,1,0,1,b'')]
    if provider is not None:
        expected.append((1,0,0,2,provider))
    assert panes == expected, ('pane identities', panes)
    data = {r[8]: r[9:] for r in rows[1:]}
    assert data[1] == (12,12,'Keep me here'), 'source draft'
    return data


def select(w):
    w.peer.sendall(message(7,0,9,8,469*256,700*256)+message(7,3,10,11,272,1))
    pressed = w.frame()
    w.peer.sendall(message(7,2,11,439*256,700*256))
    drag = w.frame()
    w.peer.sendall(message(7,3,12,13,272,0))
    shown = w.frame()
    region = (438,652,240,36)
    assert crop(pressed,*region) == crop(drag,*region), 'toolbar before release'
    assert crop(shown,*region) != crop(drag,*region), 'missing toolbar'
    publish(w)
    w.frame()
    chosen = read_copy(request(w))
    assert chosen == b'Repl', chosen
    return chosen


def exercise(program, root, mode):
    db, args = fixture(program, root, mode)
    if mode == 'files':
        note = root/'note.txt'
        note.write_bytes(b'parked attachment')
        cmd = [program.with_name('store'),db,'desktop-blank-local','0','1','1',
               (db/'sync-id').read_bytes().hex(),args[3],'2']
        metadata = subprocess.run(cmd,input=bytes(68)+bytes(note),capture_output=True,check=True,timeout=10).stdout
        assert metadata[:4] == struct.pack('<I',1)
        note.unlink()
    with window(program, root, None, args=args, size=SIZE) as w:
        bind(w)
        mouse(w)
        offer(w)
        transfer(w, b'Keep me here')
        w.frame()
        chosen = select(w)
        if mode == 'stale':
            versions = db / 'message_versions.ktb'
            versions.write_bytes(encode(Table(decode(versions.read_bytes()).columns,((10,2),))))
        if mode == 'keyboard':
            first = w.key(15)
            second = w.key(15)
            assert first != second and w.key(15,1) == first
            assert w.key(15) == second
            split = w.key(28)
        else:
            split = click(w,570,673)
        if mode not in ('files','marked','stale'):
            data = view(args,2,b'Echo')
            assert data[2] == (8,8,'> '+chosen.decode()+'\n\n'), 'fresh draft'
            if mode == 'clean':
                assert set(data) == {1,2}
                w.close()
                print('PASS a fresh side chat without a predecessor')
                return
            assert data[6] == (562949953421315,11,'Different conversation'), 'parked draft'
        if mode == 'quota':
            w.frame = lambda: image(w.peer,*SIZE,None,slots=(12,18,21))
            loading = w.key(38,5)
            dashboard = w.frame()
            assert loading!=split and dashboard!=loading and dashboard!=split
            assert w.key(48)==dashboard
            assert w.key(19,4)==loading and w.frame()==dashboard
            assert w.key(1)==split, 'return from usage'
            assert view(args,2,b'Echo')==data
        if mode == 'pointer':
            finish(w, split)
        if mode == 'crash':
            w.child.kill()
            w.child.wait(timeout=5)
            time.sleep(.1)
        else:
            w.close()
    if mode in ('files','marked','stale'):
        data = view(args,1,None)
        assert data[2] == (3,11,'Different conversation')
        if mode == 'files':
            assert subprocess.run(cmd,input=bytes(68),capture_output=True,check=True,timeout=10).stdout == metadata
        print('PASS refused',mode,'and kept both drafts')
        return
    if mode != 'pointer':
        private_layout(program,db,args,2,(1,1,0,1),(1,0,0,2))
        with window(program,root,None,args=args,size=SIZE) as w:
            mouse(w)
            finish(w,w.initial)
            w.close()
    data = view(args,2,b'Codex')
    assert set(data)=={1,2} and data[2]==(3,11,'Different conversation'), 'restored draft'
    print('PASS', mode, 'message 10, fresh blank, source focus, removal, closed split and restored selection')


def finish(w, split):
    source = click(w,900,745)
    # The source highlight moved to the first pane without scrolling it.
    assert crop(source,294,730,34,24)!=crop(split,294,730,34,24), 'highlight'
    assert crop(source,274,144,4,88)!=crop(split,274,144,4,88), 'focus return'
    removed = click(w,1330,745)
    assert crop(removed,862,732,510,60)!=crop(source,862,732,510,60), 'removal'
    closed = click(w,1386,84)
    assert crop(closed,847,90,1,360)!=crop(removed,847,90,1,360), 'close'
    click(w,1265,26)


if __name__ == '__main__':
    for case in sys.argv[2:] or ['pointer','restart','keyboard','quota','crash','clean','marked','files','stale']:
        with tempfile.TemporaryDirectory() as d:
            exercise(Path(sys.argv[1]).resolve(),Path(d),case)
