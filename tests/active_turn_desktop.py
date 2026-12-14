"""Check that withdrawing a follow-up lets the same provider process finish."""
import hashlib
import json
import os
from pathlib import Path
import sqlite3
import sys
import tempfile
import time

from countdown_desktop import Project, start, wait_for, workspace

FIRST = 'Finish the original request'
WITHDRAWN = 'I picked the wrong thread'
PROVIDER = r"""
import os
from pathlib import Path
import sys
import time

prompt = sys.stdin.read()
pid = str(os.getpid())
with open('calls', 'a') as file:
    print(pid, file=file)
Path('context').write_text(prompt)
for _ in range(600):
    if Path('continue').exists():
        Path('finished').write_text(pid)
        print('Original request complete')
        break
    with open('ticks', 'a') as file:
        print(pid, file=file)
    time.sleep(.05)
else:
    raise SystemExit(1)
"""


def check(desk, home, binary, dest):
    project = Project(home, binary)
    provider = home/'counter'
    provider.write_text(f'#!{sys.executable}\n'+PROVIDER)
    project.cli('settings', 'black')
    with sqlite3.connect(home/'state/state.db') as db:
        db.execute('INSERT INTO panes(position,thread) VALUES(0,?)', [project.tid])
    db.close()
    app = binary.with_name('omarchycode-desktop')
    start(desk, project, app)
    session = home/'state/desktop-1.json'
    root = project.root

    def saved():
        return json.loads(session.read_bytes())['open'][0]

    def ticks():
        return (root/'ticks').read_text().splitlines()

    workspace('mouse', desk, 'click', 'left', 680, 878)
    workspace('type', desk, FIRST)
    workspace('key', desk, 'Return')
    wait_for(lambda: (root/'ticks').exists() and len(ticks()) >= 3)
    pid = ticks()[0]
    workspace('type', desk, WITHDRAWN)
    workspace('key', desk, 'Return')
    wait_for(lambda: len(saved().get('queue', [])) == 1)
    workspace('shot', desk, dest/'queued.png')
    before = len(ticks())
    workspace('key', desk, 'Escape')
    wait_for(lambda: saved()['draft'] == WITHDRAWN and not saved().get('queue'))
    wait_for(lambda: len(ticks()) >= before + 5)
    after = ticks()
    assert set(after) == {pid}
    (root/'continue').touch()
    wait_for(lambda: (root/'finished').exists() and (root/'finished').read_text() == pid)
    wait_for(lambda: len(json.loads(project.cli('messages', project.tid))) == 2)
    time.sleep(3.5)
    workspace('shot', desk, dest/'finished.png')
    workspace('key', desk, 'ctrl+q')
    wait_for(lambda: 'size 1580x980' not in workspace('windows', desk))
    assert saved()['draft'] == WITHDRAWN and not saved().get('queue')
    assert (root/'calls').read_text().splitlines() == [pid]
    context = (root/'context').read_text()
    assert FIRST in context and WITHDRAWN not in context
    with sqlite3.connect(home/'state/state.db') as db:
        transcript = db.execute('SELECT role,body FROM messages ORDER BY id').fetchall()
        assert [r for r, _ in transcript] == ['user', 'assistant']
        assert [body.strip() for _, body in transcript] == [FIRST, 'Original request complete']
        assert db.execute('SELECT count(*) FROM prompts WHERE body=?', [WITHDRAWN]).fetchone() == (0,)
    db.close()
    return dict(binary=hashlib.sha256(app.read_bytes()).hexdigest(), provider_calls=1,
                same_process=True, ticks_before=before, ticks_after=len(after), messages=len(transcript),
                restored_draft=True, withdrawn_in_catalog=False)


def main():
    binary = Path(sys.argv[1]).resolve(strict=True)
    dest = Path(sys.argv[2]).resolve()
    dest.mkdir(parents=True, exist_ok=False)
    with tempfile.TemporaryDirectory() as temp:
        desk = workspace('new', 'active-turn-'+str(os.getpid()))
        try:
            result = check(desk, Path(temp), binary, dest)
        finally:
            workspace('close', desk)
    (dest/'result.json').write_text(json.dumps(result, indent=2)+'\n')
    print('PASS Escape restored only the follow-up. The original process finished once.')


if __name__ == '__main__':
    main()
