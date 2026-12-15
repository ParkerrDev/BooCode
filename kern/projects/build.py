"""Compose project commands with a private copy of the native store."""
import os
import re
from pathlib import Path
import subprocess
import sys
import tempfile

HERE = Path(__file__).resolve().parent


STORE = HERE.parent / "store/store.kn"


def header_source():
    """Check names and signature widths without a database at build time."""
    schemas = (HERE / "schemas.kn").read_text()
    rows = re.findall(r'^    init_schema\(put\(want,0,"(\w+)"\),put\(query,0,"([\w ]+)"\)\);$', schemas, re.M)
    if len(rows) != 87 or schemas.count("init_schema(") != len(rows):
        raise ValueError("Review the imported workspace schemas")
    rows.extend([
        ("retry_receipts", "thread provider tip receipt"),
        ("provider_args", "id value"),
        ("provider_choices", "thread version"),
        ("provider_profiles", "id version name command argc home usage_file usage_account"),
        ("send_tickets", "id ticket workspace client window thread token route predecessor binding prompt body turn"),
    ])
    if len(dict(rows)) != len(rows) or "threads" not in dict(rows):
        raise ValueError("Expected unique table names and one thread table")
    source = STORE.read_text()
    headers = source[source.index("  # Opening a workspace"):source.index("  proc format_assert(")]
    checks = [line for line in headers.splitlines() if line.startswith("    format_register(put(")]
    for (name, columns), check in zip(sorted(rows), sorted(checks), strict=True):
        width = len(columns.split())
        keys = 2 if name in ("preference_receipts", "t3_unsupported") else 1
        start = f'    format_register(put(format_key,0,"{name}"),{width},{keys},put(format_names,0,"'
        end = f' {columns}"));'
        if not re.fullmatch(re.escape(start) + rf"[ITBR]{{{width}}}" + re.escape(end), check):
            raise ValueError(f"Update format_registry in store.kn for {name}")
    return headers


def format_source():
    source = STORE.read_text()
    version = source[source.index("  proc format_assert("):source.index("  # A fresh import")]
    return header_source() + version + (HERE / "format.kn").read_text()


def build(output):
    header_source()
    source = STORE.read_text()
    fields, commands = (HERE / "projects.kn").read_text().split("  proc ", 1)
    initial, tables = (HERE / "init.kn").read_text().split("  proc ", 1)
    schemas = (HERE / "schemas.kn").read_text()
    formats = (HERE / "format.kn").read_text()
    publish = (HERE / "publish.kn").read_text()
    hooks = (
        ("  var dir_n;", fields + initial),
        ("  proc keyed_table(n,k,app) {", "  proc " + tables + schemas),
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
