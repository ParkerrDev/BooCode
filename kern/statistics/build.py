"""Build the native store with its isolated statistics command under one include root."""
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile

HERE = Path(__file__).resolve().parent
STORE = HERE.parent / "store/store.kn"


def stage(root):
    tree = Path(os.environ["KERN_TREE"])
    shutil.copytree(tree / "forms/native", root / "forms/native")
    props = root / "text/props"
    props.mkdir(parents=True)
    shutil.copyfile(tree / "text/props/white_space.kn", props / "white_space.kn")
    for source in HERE.glob("*.kn"):
        shutil.copyfile(source, root / source.name)
    source = STORE.read_text()
    hooks = (
        ("task(1) {", 'include "layout.kn"'),
        ('  include "forms/native/write.kn"', '  include "state.kn"'),
        ("  proc main() {", '  include "statistics.kn"'),
        ("    var cmd=0;", '    if is(want,c,"statistics") { return statistics(0); }\n'
                           '    if is(want,c,"usage-page") { return statistics(1); }\n'
                           '    if is(want,c,"usage-view") { return statistics(2); }'),
    )
    for marker, hook in hooks:
        if source.count(marker) != 1:
            raise ValueError(f"expected one store insertion site at {marker!r}")
        source = source.replace(marker, hook + "\n" + marker)
    staged = root / "query.kn"
    staged.write_text(source)
    return staged


if __name__ == "__main__":
    output, = sys.argv[1:]
    with tempfile.TemporaryDirectory(dir=os.environ.get("TMPDIR", "/var/tmp")) as work:
        task = stage(Path(work))
        subprocess.run([os.environ["KERN"], "--json", "build", task, "--include", work,
                        "--io", "--files", "-o", output], check=True)
