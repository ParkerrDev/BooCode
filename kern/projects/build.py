"""Compose project commands with a private copy of the native store."""
import os
from pathlib import Path
import subprocess
import sys
import tempfile

HERE = Path(__file__).resolve().parent


def format_source():
    """Use the same generated table list for desktop and terminal opening checks."""
    schemas = (HERE / "schemas.kn").read_text()
    scan = schemas.replace("init_schemas()", "format_schemas()").replace("init_schema(", "format_table(")
    return (HERE / "format.kn").read_text().replace("# @format_schemas@", scan)


def build(output):
    source = (HERE.parent / "store/store.kn").read_text()
    fields, commands = (HERE / "projects.kn").read_text().split("  proc ", 1)
    initial, tables = (HERE / "init.kn").read_text().split("  proc ", 1)
    schemas = (HERE / "schemas.kn").read_text()
    formats = format_source()
    publish = (HERE / "publish.kn").read_text()
    hooks = (
        ("  var dir_n;", fields + initial),
        ("  proc keyed_table(n,k) {", "  proc " + tables + schemas),
        ('    let t=load(put(path,at+n,".ktb"));', '    if init_count>0 { return init_table(n,k); }'),
        ("  proc main() {", formats + "  proc " + commands),
        ("  proc local_pane(id) {", publish),
        ('    if recognized!=ops_used { fail("store: unsupported table in change log"); }',
         '    prepare_table(put(want,0,"send_tickets"),put(query,0,"id ticket workspace client window thread token route predecessor binding prompt body turn"),1145,0);'),
        ("    var cmd=0;", '''    if is(want,c,"check-format") && argc()==3 { return check_format(); }
    if is(want,c,"plan-init") && argc()==3 { return project_create(2,0); }
    if is(want,c,"save-init") && argc()==3 { return project_create(2,1); }
    if is(want,c,"plan-open") { return project_create(1,0); }
    if is(want,c,"save-open") { return project_create(1,1); }
    if is(want,c,"create") && argc()==3 { return project_create(0,-1); }
    if is(want,c,"init") && argc()==3 { return project_create(2,-1); }
    if is(want,c,"open") { return project_create(1,-1); }
    if is(want,c,"roots") && argc()==4 { return project_roots(number_arg(3)); }'''),
    )
    for marker, hook in hooks:
        if source.count(marker) != 1:
            raise ValueError(f"expected one store insertion site at {marker!r}")
        source = source.replace(marker, hook + "\n" + marker)
    with tempfile.TemporaryDirectory(dir=os.environ.get("TMPDIR", "/var/tmp")) as work:
        task = Path(work) / "projects.kn"
        task.write_text(source)
        subprocess.run([os.environ["KERN"], "build", task, "--files", "--io",
                        "--include", os.environ["KERN_TREE"], "-o", output], check=True)


if __name__ == "__main__":
    build(sys.argv[1])
