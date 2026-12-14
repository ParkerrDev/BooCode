"""Build the native store with branch commands, or just the read-only planner."""
import argparse
import os
from pathlib import Path
import shutil
import subprocess
import tempfile

HERE = Path(__file__).resolve().parent
CORE = HERE.parent / "core"
STORE = HERE.parent / "store" / "store.kn"


def stage(root, tree):
    # All nested includes resolve under one trusted root. Never copy
    # private includes into the public compiler checkout.
    shutil.copytree(tree / "forms/native", root / "forms/native")
    props = root / "text/props"
    props.mkdir(parents=True)
    shutil.copyfile(tree / "text/props/white_space.kn", props / "white_space.kn")
    for source in CORE.glob("branch*.kn"):
        shutil.copyfile(source, root / source.name)


def store_source(source):
    # Keep the directly compiled store and its consumers independent of
    # the private include root. Fail the build if an insertion site moves.
    hooks = (
        ('task(1) {', 'include "launch_wire.kn"'),
        ('  var dir_n;', '  var watch_packet;\n  buf launch_record: Launch[1];'),
        ('    out_n=put(out,0,"thread turn prompt provider root lean request");', '    include "watch_start.kn"'),
        ('  include "forms/native/write.kn"', '  include "branch_state.kn"'),
        ('  proc main() {', '  include "branch.kn"\n  include "commands.kn"\n  include "panes.kn"\n  include "reading.kn"\n  include "diagnosis.kn"'),
        ('    var cmd=0;', '''    if is(want,c,"pane-change") { return pane_change(); }
    if is(want,c,"crash-report") && argc()==4 { return crash_report(number_arg(3)); }
    if is(want,c,"diagnose") && argc()==5 { return crash_prompt(number_arg(3),number_arg(4)); }
    if is(want,c,"revision") && argc()==7 { return revision_page(); }
    if is(want,c,"catalog") && argc()==4 { return catalog_page(); }
    if is(want,c,"watch-start") && argc()==5 {
      watch_packet=1;
      return begin_turn(number_arg(3));
    }
    let branch_verb=br_command(c);
    if branch_verb>=0 { return br_execute(branch_verb); }'''),
    )
    for marker, hook in hooks:
        if source.count(marker) != 1:
            raise ValueError(f"expected one store insertion site at {marker!r}")
        source = source.replace(marker, hook + "\n" + marker)
    return source


def build(root, output, planner=False):
    stage(root, Path(os.environ["KERN_TREE"]))
    args = [os.environ["KERN"], "--json", "build"]
    if planner:
        args.append(root / "branch_driver.kn")
    else:
        shutil.copyfile(HERE.parent / "provider/launch_wire.kn", root / "launch_wire.kn")
        shutil.copyfile(HERE / "commands.kn", root / "commands.kn")
        shutil.copyfile(HERE / "panes.kn", root / "panes.kn")
        shutil.copyfile(HERE / "diagnosis.kn", root / "diagnosis.kn")
        shutil.copyfile(HERE / "reading.kn", root / "reading.kn")
        shutil.copyfile(HERE / "watch_start.kn", root / "watch_start.kn")
        task = root / "store.kn"
        task.write_text(store_source(STORE.read_text()))
        args.extend([task, "--files"])
    subprocess.run([*args, "--include", root, "--io", "-o", output], check=True)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("output", type=Path)
    parser.add_argument("--planner", action="store_true")
    options = parser.parse_args()
    with tempfile.TemporaryDirectory(dir=os.environ.get("TMPDIR", "/var/tmp")) as work:
        build(Path(work), options.output, options.planner)
