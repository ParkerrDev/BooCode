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
    branch = HERE.parent / "branch"
    panes = (branch / "panes.kn").read_text()
    identity = panes[panes.index("  proc pane_identity()"):panes.index("  proc pane_reload(")]
    pane_fork = panes[panes.index("  proc pane_fork("):panes.index("  proc pane_update(")]
    core = HERE.parent / "core"
    planner = (core / "branch.kn").read_text()
    for part in ("branch_tables", "branch_decisions"):
        marker = f'  include "{part}.kn"'
        if planner.count(marker) != 1:
            raise ValueError(f"Expected one {part} include")
        planner = planner.replace(marker, (core / f"{part}.kn").read_text())
    fields += (core / "branch_state.kn").read_text()
    parked = (branch / "parked.kn").read_text()
    extra, blank = (HERE / "blank.kn").read_text().split("  proc ", 1)
    blank, read_overlay = blank.split("  proc blank_read()", 1)
    promote_fields, promote = (HERE / "promote.kn").read_text().split("  proc ", 1)
    extra += promote_fields
    read_overlay += "  proc " + promote
    publish += (HERE / "project_claim.kn").read_text()
    read_overlay += planner + pane_fork
    read_overlay += (HERE / "blank_pane.kn").read_text()
    read_overlay += (HERE / "blank_refresh.kn").read_text()
    layout, profiles = (HERE / "blank_providers.kn").read_text().split("  buf ", 1)
    source = layout + source
    preferences, profiles = profiles.split("  proc ", 1)
    extra += "  buf " + preferences
    read_overlay += "  proc " + profiles
    extra += "  buf reference_keys[512];\n"
    read_overlay += (HERE / "thread_references.kn").read_text()
    hooks = (
        ("  proc scene_select(t,p,rows) {", "  proc " + blank),
        ("    var count=rows;\n    var saved=-1;", "    if blank_count>0 { return blank_select(t,p); }"),
        ("  var scene_mode;", "  buf parked_keys[2176];\n  var parked_count;\n  var parked_slots;\n  words parked_rows[68];\n  var parked_visible;"),
        ("  proc scene_overview(p,t,tm,count,desktop) {", parked[:parked.index("  proc parked_blank(")]),
        ("    var recent=0;", "    parked_sidebar(p,t,tm,count);"),
        ("      if desktop==1 && show==0 && recent<6 && cl[cell(t,3,i)]<=512 {",
         "      if parked_shown(i)==1 { show= -1; }"),
        ("  var dir_n;", fields + initial + extra),
        ("  proc keyed_table(n,k,app) {", "  proc " + tables + schemas),
        ('    let t=load(put(path,at+n,".ktb"));', '    if init_count>0 { return init_table(n,k); }'),
        ("  proc main() {", formats + identity + "  proc blank_read()" + read_overlay + "  proc " + commands),
        ("  proc local_recheck() {", (HERE / "private_view.kn").read_text()),
        ("  proc local_pane(id) {", publish),
        ('    if recognized!=ops_used { fail("store: unsupported table in change log"); }',
         '    prepare_table(put(want,0,"send_tickets"),put(query,0,"id ticket workspace client window thread token route predecessor binding prompt body turn"),1145,0);'),
        ("    var cmd=0;", '''    if is(want,c,"check-format") && argc()==3 { return check_format(); }
    if is(want,c,"thread-references") && argc()==4 { return thread_references(number_arg(3)); }
    if is(want,c,"blank-providers") && argc()==3 { return blank_providers(); }
    if is(want,c,"blank-refresh") && argc()==4 { return blank_refresh(); }
    if is(want,c,"blank-pane") && argc()>=10 && argc()<=13 { return blank_pane(); }
    if is(want,c,"promote-blank") && argc()==5 { return promote_blank(1,0); }
    if is(want,c,"promote-locked") && argc()==5 { return promote_blank(1,1); }
    if is(want,c,"resolve-blank") && argc()==5 { return promote_blank(0,0); }
    if is(want,c,"blank-created") && argc()==5 { blank_mode=1; return private_view(); }
    if is(want,c,"blank-base") && argc()==4 { blank_mode=1; return private_view(); }
    if is(want,c,"blank-view") && argc()==4 {
      blank_mode=2;
      blank_window=number_arg(3);
      return blank_read();
    }
    if is(want,c,"resolve-project") && argc()==5 { return resolve_project(); }
    if is(want,c,"editor-blank-locked") && argc()==4 {
      local_editor=1;
      project_receipt=1;
      blank_mode=3;
      blank_window=number_arg(3);
      if lock_present()==0 { fail("Reopen the workspace first."); }
      lock_exclusive();
      write(1,want,0,put(want,0,"R"));
      return project_create(1,-1);
    }
    if is(want,c,"editor-blank") && argc()==4 {
      local_editor=1;
      blank_mode=3;
      blank_window=number_arg(3);
      return project_create(1,-1);
    }
    if is(want,c,"private-view") && argc()==4 { return private_view(); }
    if is(want,c,"plan-init") && argc()==3 { return project_create(2,0); }
    if is(want,c,"save-init") && argc()==3 { return project_create(2,1); }
    if is(want,c,"plan-open") { return project_create(1,0); }
    if is(want,c,"save-open") { return project_create(1,1); }
    if is(want,c,"create") && argc()==3 { return project_create(0,-1); }
    if is(want,c,"init") && argc()==3 { return project_create(2,-1); }
    if is(want,c,"init-blank") && (argc()==3 || argc()==4) {
      local_editor=1;
      blank_mode=1;
      return project_create(2,-1);
    }
    if is(want,c,"editor-open") && argc()>=4 && argc()<=6 {
      local_editor=1;
      return project_create(1,-1);
    }
    if is(want,c,"open") { return project_create(1,-1); }
    if is(want,c,"roots") && argc()==4 { return project_roots(number_arg(3)); }'''),
    )
    for marker, hook in (
        ("  proc selected_row(r,count,project) {", "    if blank_count>0 && project==1 { return blank_project_row(r); }"),
        ("  proc scene_panes(t,count) {", "    if blank_count>0 { return blank_panes(t); }"),
    ):
        if source.count(marker) != 1:
            raise ValueError(f"expected one blank view insertion site at {marker!r}")
        source = source.replace(marker, marker + "\n" + hook)
    marker = '    if tab_rows[t]<1 { fail("store: no threads for recovery"); }'
    if source.count(marker) != 1:
        raise ValueError("expected workspace identity check")
    source = source.replace(marker, '''    if tab_rows[t]<1 {
      if blank_mode!=1 { fail("store: no threads for recovery"); }
      let p=layout(projects_table(),put(query,0,"id name roots source"),1);
      if tab_rows[p]<1 { fail("No project to display."); }
    }''')
    first = source.index("  proc insert_thread(")
    start = source.index("    tx_row(", first)
    end = source.index("    return tx_text(0,-1);", start)
    row = source[start:end]
    if 'put(want,0,"threads"),7,id' not in row or row.count('tx_row(') != 1:
        raise ValueError("expected canonical thread insert")
    source = (source[:start] + "    if claim_marker>0 {\n" + row +
              "      tx_text(claim_marker,41);\n    }\n" + source[start:])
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
