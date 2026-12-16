"""Compose a private search reader from the store's actual find command."""
import os
import sys
from pathlib import Path
import subprocess
from tempfile import TemporaryDirectory

HERE = Path(__file__).resolve().parent


def source():
    task = (HERE.parent / "store/store.kn").read_text()
    # The normal find command lowercases in place and emits only ids.
    # Keep the original spelling for the desktop's title and detail rows.
    start = task.index("  proc fold_arena()")
    stop = task.index("  proc dump_table(", start)
    part = task[start:stop]
    for marker, replacement in (
        ("arena[i]=b+32;", "search_case[i/8]=search_case[i/8]+shl(1,i%8); arena[i]=b+32;"),
        ("    fold_arena();", '    let status_=need_text(t,put(want,0,"status"));\n    fold_arena();'),
        ('out_n=put(out,out_n,"id");', 'out_n=put(out,out_n,"id project name title provider status pane");'),
        ("emit_int(cv[col_cells[id]+i]);", "search_row(i,pr,id,project,pname,title,provider,status_);"),
        ("shown<500", "shown<search_limit"),
    ):
        if part.count(marker) != 1:
            raise ValueError("Store find changed at " + marker)
        part = part.replace(marker, replacement)
    fields, rows, command = (HERE / "search_reader.kn").read_text().split("  # ---\n")
    task = task[:start] + rows + part + task[stop:]
    for marker, addition in (
        ("  var dir_n;", fields),
        ("  proc main() {", command),
        ("    # Decide the command before anything reuses want.",
         '    if is(want,c,"link") { return search_link(); }\n'
         '    if is(want,c,"choose") { return search_read(8,0); }\n'
         '    if is(want,c,"results") { return search_read(4,1); }\n'
         '    if is(want,c,"pick") { return search_read(8,1); }\n'
         '    if !is(want,c,"search") { fail("Expected a workspace search."); }\n'
         '    if argc()>=3 { return search_read(4,0); }'),
    ):
        if task.count(marker) != 1:
            raise ValueError("Store entry changed at " + marker)
        task = task.replace(marker, addition + "\n" + marker)
    return task


if __name__ == "__main__":
    with TemporaryDirectory(dir=os.environ.get("TMPDIR", "/var/tmp")) as root:
        path = Path(root)/"search.kn"
        path.write_text(source())
        subprocess.run([os.environ["KERN"], "build", path, "--io", "--files",
                        "--include", os.environ["KERN_TREE"], "-o", Path(sys.argv[1]) if len(sys.argv)>1 else HERE/"build/search"],
                       check=True, timeout=90)
