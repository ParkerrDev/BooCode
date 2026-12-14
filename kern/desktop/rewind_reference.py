"""Rebuild the isolated Rust rewind fixture with the locked product library."""
import json
import os
from pathlib import Path
import subprocess
from tempfile import TemporaryDirectory

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]


def capture(folder):
    view = (ROOT/"desktop/src/view.rs").read_text()
    actions = (ROOT/"desktop/src/unsend.rs").read_text()
    assert "self.is_latest(pane, message.id)" in view and "Action::Rewind(thread, work.turn.clone())" in view
    assert "self.write(Change::Rewind(id, turn))" in actions
    assert "Rewound. The original is in history. File changes remain." in actions
    result = subprocess.run(["cargo", "build", "--locked", "--offline", "--lib", "-p", "omarchycode",
                             "--message-format=json-render-diagnostics"], cwd=ROOT, check=True, stdout=subprocess.PIPE)
    records = [json.loads(line) for line in result.stdout.splitlines()]
    flags = []
    for name in ("omarchycode", "rusqlite", "anyhow", "tempfile"):
        lib, = [Path(path) for record in records if record["reason"] == "compiler-artifact"
                and record["target"]["name"] == name for path in record["filenames"] if path.endswith(".rlib")]
        flags.extend(["--extern", f"{name}={lib}"])
    probe = folder/"reference"
    subprocess.run(["rustc", "--edition=2024", *flags, "-L", f"dependency={lib.parent}",
                    HERE/"rewind_reference.rs", "-o", probe], cwd=ROOT, check=True, timeout=90)
    env = dict(os.environ, HOME=str(folder), XDG_CONFIG_HOME=str(folder/"config"))
    for key in ("TASTO_HOME", "PBRAINCODE_HOME", "OMARCHYCODE_HOME"):
        env.pop(key, None)
    return subprocess.check_output([probe], cwd=folder, env=env, timeout=30)


if __name__ == "__main__":
    with TemporaryDirectory(dir=os.environ.get("TMPDIR", "/var/tmp")) as work:
        assert capture(Path(work)) == (HERE/"reference/rewind.kn").read_bytes()
    print("rewind: fresh Rust desktop pages, stale point, checked prefix and first turn match")
