"""Keep the watcher behind a private gate after the first release. No actual provider."""

import os
import shutil
import subprocess
import sys
from pathlib import Path
from tempfile import TemporaryDirectory

sys.path.insert(0, os.environ["KERN_TREE"])

from forms.storage import decode, encode
from forms.table import Table, parse

from queue_window_test import (
    bind,
    click,
    drain,
    fixture,
    messages,
    mouse,
    next_frame,
    offer,
    paste,
    saved,
    send_key,
    window,
)


def pending(program, root, custom):
    proxy = root / "proxy"
    shutil.copytree(program.parent, proxy)
    actual = proxy / "watch"
    worker = proxy / "watch.real"
    actual.rename(worker)
    program = proxy / program.name
    db, args = fixture(
        program, root, profiles={61: "Echo", 62: "Claude"} if custom else None
    )
    if custom:
        from stdin_window_test import profile

        profile(db, "metadata-only", [])
        launcher = root / "trusted wrapper"
        launcher.write_text(
            '#!/usr/bin/python3 -I\nimport sys\nassert sys.stdin.buffer.read()==b"original"\nprint("wrapped")\n'
        )
        launcher.chmod(0o700)
        args.extend(["--stdin", f"Echo={launcher}"])

    def store(*values):
        return subprocess.check_output(
            [proxy / "store", db, *map(str, values)], timeout=10
        )

    private = args[3]
    private.mkdir(mode=0o700)
    workspace = store("workspace-id").decode().strip()

    def destination():
        if custom:
            raw = store("desktop-stdin", 61, workspace, 3, 1, 0, launcher)
            return parse("profile route prior\n" + raw.decode()).rows[0]
        return parse(store("send-target", 61, "Claude").decode()).rows[0]

    dest = destination()
    subprocess.run(
        [proxy / "durable", private, workspace, "desktop", "1", "bound-panel"],
        input=b"bind 0 1 61 0 0 0 0 0\n",
        check=True,
        capture_output=True,
    )
    (path,) = private.glob("send.*.ktb")
    table = decode(path.read_bytes())
    header, editor = table.rows
    # An older session row has the same route and no pending receipt.
    old = list(editor)
    old[7:] = [3, 1, dest[1], "", "", 0, 0, "earlier session"]
    path.write_bytes(encode(Table(table.columns, (header, editor, tuple(old)))))
    waiting = root / "entered"
    go = root / "continue"
    actual.write_text(f"""#!/usr/bin/python3 -I
from pathlib import Path
import os,sys,time
Path({str(waiting)!r}).touch()
for i in range(2000):
    if Path({str(go)!r}).exists():break
    if not Path({str(waiting)!r}).exists(): raise SystemExit(2)
    time.sleep(.01)
else: raise SystemExit(2)
os.execv({str(worker)!r},[{str(worker)!r},*sys.argv[1:]])
""")
    actual.chmod(0o700)

    def rows():
        (path,) = args[3].glob("send.*.ktb")
        return decode(path.read_bytes()).rows

    with window(program, root, None, args=args) as w:
        bind(w)
        offer(w)
        mouse(w)
        paste(w, b"original")
        click(w, 653, 695)
        next_frame(w)
        w.ping()
        click(w, 631, 620)
        drain(w, waiting.exists)
        assert rows()[2][7] == 2 and rows()[2][-1] == "original"
        assert not messages(program, db)
        paste(w, b"new")
        send_key(w, 28)
        drain(w, lambda: True)
        attempts = rows()

        assert not messages(program, db)
        assert len(attempts) == 5
        assert attempts[3][13] == 0 and attempts[3][-1] == "earlier session"
        assert attempts[4][13] == 1 and attempts[4][-1] == "new"
        assert attempts[3][9:11] == attempts[4][9:11] == (dest[1], "")
        w.key(49, 12)
        w.key(103, 12)
        drain(w, lambda: rows()[3][-1] == "new")

        click(w, 615, 617)
        next_frame(w)
        amended = paste(w, b" edit")

        go.touch()
        drain(w, lambda: len(messages(program, db)) == 2)
        assert rows()[2][-1] == "new" and rows()[3][-1] == "earlier session"
        assert w.key(44, 4) != amended
        assert w.key(44, 5) == amended
        send_key(w, 28)
        drain(w, lambda: rows()[2][-1] == "new edit")
        paste(w, b"composer")
        assert rows()[2][-1] == "new edit"
        w.close()
    assert len(messages(program, db)) == 2
    assert b"3 61 0 1 8 8 8\ncomposer" in saved(program, db, args)
    after = rows()
    assert len(after) == 4
    latest = destination()
    assert after[3][9:11] == (dest[1], "")
    assert after[2][9:11] == latest[1:] and latest[2] and latest[2] != dest[2]
    assert after[2][13] == after[3][13] == 0
    reply = subprocess.check_output(
        [proxy / "durable", private, workspace, "desktop", "1", "bound-panel"],
        input=b"inspect 0 1 61 0 0 0 0 0\n",
    )
    fields = reply.splitlines()[1].split()
    assert fields[4] == fields[8] == b"0" and fields[9] == b"2", fields
    print("PASS edited early follow-up alone advanced, two rows paused, custom", custom)


if __name__ == "__main__":
    for custom in (False, True):
        with TemporaryDirectory() as d:
            pending(Path(sys.argv[1]).resolve(), Path(d), custom)
