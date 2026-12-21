from hold_first_window_test import bind, choose, drain, fixture, messages, mouse, next_frame, offer, paste, Path, queued, qrows, saved, send_key, staged, sys, tempfile, time, window
from park_window_test import click
from rune.file_dialog.test_open import mock_portal

def later(program,root,files,crash):
    db,args=fixture(program,root)
    note=root/'note.txt'
    note.write_bytes(b'first bytes')
    with mock_portal([note]) as env:
      with window(program,root,None,args=args,bus=env['DBUS_SESSION_BUS_ADDRESS']) as w:
        bind(w);offer(w);mouse(w)
        if files:
            choose(w); old=staged(args)[0].read_bytes()
        paste(w,b'original')
        send_key(w,28)
        next_frame(w)
        w.ping()
        note.write_bytes(b'new selection bytes')
        click(w,311,695)
        drain(w,lambda:len(staged(args))==1)
        selected,=staged(args)
        later=selected.read_bytes()
        assert b'new selection bytes' in later
        if files:
            assert queued(args)[0].read_bytes()==old
        if crash:
            w.child.kill();w.child.wait(timeout=5)
        else:
            send_key(w,1)
            drain(w,lambda:len(qrows(args))==3)
            w.close()
    if crash:time.sleep(.25)
    with window(program,root,None,args=args) as w:
        w.ping();w.close()
    assert staged(args)[0].read_bytes()==later
    assert not messages(program,db)
    assert b'original' not in saved(program,db,args)
    rows=qrows(args)
    assert len(rows)==3 and rows[2][-1]=='original' and rows[2][10]=='',rows
    if files:
        assert queued(args)[0].read_bytes()==old
    print('PASS first files',files,'crash',crash,'later file remained distinct with original in review-only head')

if __name__=='__main__':
    for files in (False,True):
        for crash in (False,True):
            with tempfile.TemporaryDirectory() as d:
                print("START",files,crash)
                later(Path(sys.argv[1]).resolve(),Path(d),files,crash)
