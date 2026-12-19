"""Only an explicitly named, matching registered Codex home may receive text."""
from pathlib import Path
import subprocess
import sys
import tempfile

from send_window_test import MIXED, fixture, window, send_key, next_frame, messages, drain
from queue_window_test import bind, mouse, completed
from forms.storage import encode
from forms.table import Table

NAME = "Lab (é)"
ARGS = ("exec", "--skip-git-repo-check", "--sandbox", "workspace-write", "-")


def register(db, home, revision):
    fields = "id version name command argc home usage_file usage_account".split()
    row = (1, revision, NAME, "codex", 5, str(home), None, None)
    (db / "provider_profiles.ktb").write_bytes(encode(Table(tuple(fields), (row,))))
    (db / "provider_args.ktb").write_bytes(
        encode(Table(("id", "value"), tuple(enumerate(ARGS, 1)))))


def exercise(app, root):
    db, args = fixture(app, root, ids=(61,), profiles={61: NAME})
    home = root / "isolated home"
    home.mkdir()
    peer = root / "Codex"
    probe = "import os\nassert os.environ['CODEX_HOME']==" + repr(str(home))
    peer.write_text(MIXED.replace('name = path.name', probe + '\nname = path.name'))
    peer.chmod(0o700)
    register(db, home, 3)
    base = args[:-2]
    opts = ["--codex", f"{NAME}={peer}", "3", home]
    for invalid in (opts[:2], opts + opts, opts[:2]+["03", home],
                    opts[:2]+["-1", home], opts[:3]+["relative"],
                    ["--codex", "Claude=/tmp/test", "1", home],
                    ["--codex", " =/tmp/test", "1", home],
                    ["--codex", "Codex=relative", "1", home],
                    ["--delivery", "Codex=/a", "--codex", "Codex=/b", "1", home]):
        proc = subprocess.run([app, *base, *invalid], env={}, timeout=10, capture_output=True)
        assert proc.returncode == 2 and b"--codex" in proc.stderr, (invalid, proc)
    assert not (db / "sync-id").exists()
    print("PASS nine invalid home options refused before workspace access")
    with window(app, root, None, args=base + opts) as w:
        bind(w)
        mouse(w)
        send_key(w, 48)
        send_key(w, 28)
        next_frame(w)
        w.ping()
        register(db, home, 4)
        send_key(w, 28, 12)
        completed(w, refused=True)
        assert not messages(app, db) and not peer.with_suffix(".started").exists()
        print("PASS revision changed during hold, no launch or saved prompt")
        register(db, home, 3)
        peer.with_suffix(".finish").touch()
        send_key(w, 28)
        next_frame(w)
        drain(w, lambda: len(messages(app, db)) == 2)
        assert b'"assistant" "answer Codex"' in messages(app, db)[1]
        w.close()
    print("PASS explicitly approved Codex executable, home with spaces and exact reply")


if __name__ == "__main__":
    with tempfile.TemporaryDirectory() as folder:
        exercise(Path(sys.argv[1]).resolve(), Path(folder))
