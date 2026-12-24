"""Refresh the real Rust store answers used by the desktop's Find panel."""
import os
from pathlib import Path
import subprocess
from tempfile import TemporaryDirectory

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]
REFERENCE = HERE.parent/"store/reference"


def cases(root=REFERENCE):
    for line in (root/"cases.txt").read_text().splitlines():
        name, command, *rest = line.split(" ")
        if command == "find":
            yield name, bytes.fromhex(rest[0]), None if len(rest) > 1 else (root/f"{name}.out").read_bytes()


def compare():
    # Pin the desktop call sites, including the initial list and label
    # choice, separately from the query answers supplied by Rust.
    panels = (ROOT/"desktop/src/panels.rs").read_text()
    worker = (ROOT/"desktop/src/worker.rs").read_text()
    sidebar = (ROOT/"desktop/src/sidebar.rs").read_text()
    assert "self.field.text.trim().to_owned()" in panels
    assert "Panel::Find => Search::Threads" in panels
    assert "Search::Threads => Event::Found(store.find_threads(&query)" in worker
    assert "self.data.overview.threads.iter().take(30)" in panels and "ids.iter().take(500)" in panels
    assert 'self.search("Project, provider, title or message")' in panels
    assert 'format!("{} · {}", p.name, t.provider)' in sidebar
    subprocess.run(["cargo", "build", "--locked", "--offline", "--example", "store_reference"],
                   cwd=ROOT, check=True)
    target = Path(os.environ.get("CARGO_TARGET_DIR", "target"))
    tool = ROOT/target/"debug/examples/store_reference"
    with TemporaryDirectory(dir=os.environ.get("TMPDIR", "/var/tmp")) as root:
        directory = Path(root)
        home, project, out = (directory/name for name in ("home", "project", "results"))
        home.mkdir()
        project.mkdir()
        env = dict(os.environ, HOME=str(home))
        for key in ("TASTO_HOME", "PBRAINCODE_HOME", "OMARCHYCODE_HOME"):
            env.pop(key, None)
        subprocess.run([tool, directory/"data", out], cwd=project, env=env, check=True, timeout=60)
        assert list(cases(out)) == list(cases()) and len(list(cases(out))) == 17
        assert (out/"threads.out").read_bytes() == (REFERENCE/"threads.out").read_bytes()
    print("thread search: Rust desktop call sites and 17 fresh Store::find_threads references match")


if __name__ == "__main__":
    compare()
