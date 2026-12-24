"""Compose only the checked rewind planner and pane validation into a private task."""
from importlib.util import module_from_spec, spec_from_file_location
import os
from pathlib import Path
import subprocess
import sys
from tempfile import TemporaryDirectory

HERE = Path(__file__).resolve().parent
BRANCH = HERE.parent/"branch"


def insert(text, marker, addition):
    if text.count(marker) != 1:
        raise ValueError(f"Rewind composition changed at {marker}")
    return text.replace(marker, addition + "\n" + marker)


def compile_task(root, output=HERE/"build/rewind"):
    spec = spec_from_file_location("branch_build", BRANCH/"build.py")
    branch = module_from_spec(spec)
    spec.loader.exec_module(branch)
    branch.stage(root, Path(os.environ["KERN_TREE"]))
    # The review and br_plan share a single set of locked, replayed tables.
    planner = root/"branch.kn"
    code = planner.read_text()
    if code.count("    br_load();") != 1:
        raise ValueError("Branch table initialization changed")
    planner.write_text(code.replace("    br_load();", ""))
    task = branch.STORE.read_text()
    fields, code = branch.digest_source().split("  proc ", 1)
    task = insert(task, "  var dir_n;", fields + "  buf reviewed[790528];")
    task = insert(task, '  include "forms/native/write.kn"', '  include "branch_state.kn"')
    helpers = ['  include "branch.kn"', '  proc ' + code]
    for file, proc in (("commands", "br_check_tail"), ("panes", "pane_expect")):
        source = (BRANCH/f"{file}.kn").read_text()
        start = source.index("  proc " + proc + "(")
        helpers.append(source[start:source.index("\n  }", start)+4])
    layouts, fields, reader = (HERE/"rewind_store.kn").read_text().split("# @section@")
    task = layouts + insert(task, "  var dir_n;", fields)
    helpers.append(reader)
    task = insert(task, "  proc main() {", "\n".join(helpers))
    task = insert(task, "    # Decide the command before anything reuses want.", """
    if is(want,c,"review") { return rewind_read(0); }
    if is(want,c,"confirm") { return rewind_read(1); }
    if argc()>=3 { fail("Expected a rewind request."); }""")
    path = root/"rewind.kn"
    path.write_text(task)
    subprocess.run([os.environ["KERN"], "build", path, "--include", root, "--files", "--io",
                    "-o", output], check=True, timeout=90)


if __name__ == "__main__":
    with TemporaryDirectory(dir=os.environ.get("TMPDIR", "/var/tmp")) as work:
        compile_task(Path(work), *map(Path, sys.argv[1:]))
