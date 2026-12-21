"""Live pills require a verified paste. Restoring saved Markdown is separate."""
from pathlib import Path
import sys
import tempfile
from reference_window_test import desk, saved, window, bind
from clipboard_window_test import offer, transfer, publish, request, read_copy
from link_ime_window_test import Composer, commit, text
from ime_window_test import key
from thread_paste_window_test import paste


def check(program, root, action):
    db, args, identity = desk(program, root)
    url = b'p3code://thread/' + identity + b'/2'
    missing = b'[missing](' + url + b'90)'
    named = b'[Fix the login form](' + url + b')'
    typed = b'[type me](' + url + b')'
    if action == 'retain':
        paste(program, root, args, b'hey ' + url)
    with window(program, root, None, args=args) as w:
        if action == 'retain':
            ti = Composer(w, b'hey ' + named)
            ti.run(key(105,1))
            assert min(ti.caret, ti.anchor) == 4 and max(ti.caret, ti.anchor) == 4 + len(named)
            ti.run(text(4, 1, 0) + text(5, ti.serial))
            assert ti.state == b'hey' + named, ti.state
            ti.run(key(106))
            ti.run(key(14))
            assert ti.state == b'hey', ('retained pill', ti.state)
            expected = b'hey'
        elif action == 'ime':
            ti = Composer(w, b'')
            ti.run(commit(typed, ti.serial))
            assert ti.state == typed
            ti.run(text(4, 1, 0) + text(5, ti.serial))
            assert ti.state == typed[:-1], ('typed surrounding delete', ti.state)
            expected = typed[:-1]
        else:
            bind(w)
            offer(w)
            before = {'typed':typed[:-2], 'long':b'x' * 2048 + b' ' + url,
                      'mixed':url + b' ' + missing, 'missing':missing, 'restart':missing,
                      'form':typed[:-2], 'plain':b'not a link', 'redo':typed[:-2], 'prefix':url}[action]
            transfer(w, before)
            w.frame()
            if action in ('typed','redo','form'):
                w.key(3)
                w.key(11,1)
                if action == 'form':
                    w.key(24,4)
                    w.key(30)
                    w.key(1)
                if action == 'redo':
                    w.key(44,4)
                    w.key(44,5)
                w.key(14)
                expected = typed[:-1]
            elif action == 'restart':
                expected = missing
            elif action == 'prefix':
                w.key(102)
                w.key(43)
                w.key(107)
                w.key(14)
                expected = bytes([92])
            elif action == 'long':
                w.key(14)
                expected = before[:-len(url)]
            elif action == 'mixed':
                w.key(30,4)
                publish(w)
                actual = read_copy(request(w))
                assert actual == before, ('mixed clipboard', actual)
                expected = named + b' ' + missing
            else:
                w.key(14)
                expected = before[:-1]
        w.close()
    actual = saved(program, db, args)
    assert actual.endswith(expected), (action, actual[-130:], expected[-130:])
    if action == 'restart':
        with window(program, root, None, args=args) as w:
            bind(w)
            w.key(30,4)
            publish(w)
            assert read_copy(request(w)) == url + b'90'
            w.close()


if __name__ == '__main__':
    for case in sys.argv[2:] or ('typed','redo','ime','missing','mixed','prefix','long','plain','restart','form','retain'):
        with tempfile.TemporaryDirectory() as d:
            check(Path(sys.argv[1]).resolve(), Path(d), case)
            print('PASS live link', case, flush=True)
