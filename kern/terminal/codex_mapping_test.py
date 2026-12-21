"""Check explicit terminal registrations without invoking any account."""
from pathlib import Path
import subprocess
import sys
import tempfile

import delivery_test as delivery
from forms.storage import encode
from forms.table import Table


def routes(base, root, name):
    db, _ = delivery.fixture(root, "sample", name)
    home = root / "alias home"
    home.mkdir(mode=0o700)
    fields = tuple("id version name command argc home usage_file usage_account".split())
    row = (1, 3, name, "codex", 5, str(home), None, None)
    args = ("exec", "--skip-git-repo-check", "--sandbox", "workspace-write", "-")
    (db / "provider_profiles.ktb").write_bytes(encode(Table(fields, (row,))))
    (db / "provider_args.ktb").write_bytes(encode(Table(("id", "value"), tuple(enumerate(args, 1)))))
    (db / "sync-id").write_bytes(bytes(range(1, 17)))
    for given, version, path in ((name, "3", home), (name, "2", home),
                                 ("Wrong", "3", home), (name, "3", root)):
        cmd = [base / "store", db, "terminal-codex", "61", given, version, path]
        result = subprocess.run(cmd, capture_output=True, timeout=10)
        if given == name and version == "3" and path == home:
            assert result.returncode == 0 and not result.stderr
            assert result.stdout.startswith(b"workspace route predecessor\n") and len(result.stdout) == 132
        else:
            assert result.returncode != 0 and not result.stdout and result.stderr


if __name__ == "__main__":
    delivery.BIN = Path(sys.argv[1]).resolve()
    for profile in ("Lab (é)", "desktop", "Codex", "control"):
        with tempfile.TemporaryDirectory() as directory:
            routes(delivery.BIN, Path(directory), profile)
    print("PASS four terminal Codex identities and twelve mismatched version, name and home controls")
