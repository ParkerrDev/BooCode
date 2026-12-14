"""Build the native profile manager with the store and core's profile rules."""
from pathlib import Path
import os
import re
import subprocess
import sys
import tempfile

HERE = Path(__file__).resolve().parent


def procedure(source, name):
    start = f"  proc {name}("
    if source.count(start) != 1:
        raise ValueError(f"expected one core procedure {name}")
    at = source.index(start)
    return source[at:source.index("\n  }", at) + 4]


def handoff(core, picker):
    # Keep the fork planner's sources, ancestry, files and linked metadata.
    # A picker needs the files at preview time. A plain selection can defer them.
    plan = (core / "branch.kn").read_text()
    tables = (core / "branch_tables.kn").read_text()
    loader = procedure(tables, "br_load")
    early = []
    fields = ("threads", "messages", "branches", "context", "versions", "transfers",
              "live", "models", "effort", "speed")
    for field in fields + (("attachments",) if picker else ()):
        line, = (line for line in loader.splitlines() if line.startswith(f"    br_{field}=br_table("))
        early.append(line)
    tables = tables.replace(loader, "\n".join([
        "  proc choice_load() {", *early, "    return 0;", "  }",
        *(line for line in loader.splitlines() if line not in early),
    ]))
    hooks = [
        ('  include "branch_tables.kn"', tables),
        ('  include "branch_decisions.kn"', (core / "branch_decisions.kn").read_text()),
        ("    br_copy(br_threads,4,br_origin);", "    tx_text(pf[0],pf[1]);"),
    ]
    # Rust clears these three settings on the new recipient.
    for table in ("models", "effort", "speed"):
        hooks.append((f'    br_clone(br_{table},put(want,0,"thread_{table}"),thread,br_thread);', ""))
    for marker, replacement in hooks:
        if plan.count(marker) != 1:
            raise ValueError(f"expected one handoff insertion site at {marker!r}")
        plan = plan.replace(marker, replacement)
    return plan


def source(*, picker=False):
    # Use the same Unicode tables, Final_Sigma, optional fields, argument
    # bounds and built-ins as the legacy reader. Adapt just its arena names.
    core = (HERE.parent / "core/core.kn").read_text()
    store = (HERE.parent / "store/store.kn").read_text()
    imports = [line for line in core.splitlines() if line.startswith('include "text/')
               and line not in store and "uppercase" not in line and "lowercase" not in line]
    rules = ("clen cp back space control lstrip rstrip emit chr lower enc same valid_name "
             "final_sigma lowered unique absolute valid_id command_ok home_ok profiles_ok "
             "piece maybe render lp sp builtins").split()
    helpers = "\n".join(procedure(core, name) for name in rules)
    rename = {"inp": "arena", "o": "out_n", "emit": "emit_piece", "load": "load_profile",
              "same": "profile_same"}
    helpers = re.sub(r"\b(inp|o|emit|load|same)\b", lambda m: rename[m[0]], helpers)
    helpers = helpers.replace("cursor[0]", "arena_used")
    render = "proc render(k) {\n    var r=0;"
    if helpers.count(render) != 1:
        raise ValueError("expected core profile renderer")
    helpers = helpers.replace(render, "proc render(first,k) {\n    var r=first;")
    # Keep the ordinary store entry points so a host can use this binary
    # for both the profile commands and the existing store operations.
    planner = HERE.parent / "core"
    fields, preview = "", ""
    if picker:
        fields, preview = (HERE / "transfer.kn").read_text().split("# @procedures@")
    hooks = (
        ("  var dir_n;", (HERE / "fields.kn").read_text() + (planner / "branch_state.kn").read_text() + fields),
        ("  proc main() {", "\n".join([(HERE / "record.kn").read_text(), helpers,
                                         (HERE / "profiles.kn").read_text(), handoff(planner, picker), preview,
                                         (HERE / "selection.kn").read_text()])),
        ("    var cmd=0;", """    if is(want,c,"selection") && argc()==4 { return selection_cmd(number_arg(3),0); }
    if is(want,c,"assign") && argc()==14 { return selection_cmd(number_arg(3),1); }
    let profile_op=profile_operation(c);
    if profile_op!=0 { return metadata_cmd(profile_op); }"""),
    )
    for marker, addition in hooks:
        if store.count(marker) != 1:
            raise ValueError(f"missing store hook {marker}")
        store = store.replace(marker, addition + "\n" + marker)
    return "\n".join([*imports, store])


if __name__ == "__main__":
    with tempfile.TemporaryDirectory(dir=os.environ.get("TMPDIR", "/var/tmp")) as tmp:
        task = Path(tmp) / "accounts.kn"
        task.write_text(source())
        subprocess.run([os.environ["KERN"], "--json", "build", task, "--include",
                        os.environ["KERN_TREE"], "--io", "--files", "-o", sys.argv[1]],
                       check=True, timeout=90)
