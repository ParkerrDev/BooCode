"""Build the native store with branch commands, or just the read-only planner."""
import argparse
import os
import runpy
from pathlib import Path
import shutil
import subprocess
import tempfile

HERE = Path(__file__).resolve().parent
CORE = HERE.parent / "core"
STORE = HERE.parent / "store" / "store.kn"


def digest_source():
    return runpy.run_path(str(HERE.parent / "send/digest_source.py"))["digest_source"]()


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
        # Picked files and bound desktop queries use watched provider restrictions.
        # The queued form also has project and count arguments.
        ('    if watch_packet!=0 || argc()==5 { return 1; }', '    if arch_mode==3 || send_bound==1 { return 1; }'),
        ('  proc begin_turn(thread) {', '  include "digest.kn"\n  include "ledger.kn"\n  include "archive.kn"\n  include "archive_link.kn"\n  include "archive_store.kn"\n  include "picked.kn"\n  include "target.kn"'),
        ('    let request=turn_context(m,thread,n);',
         '    if watch_packet==2 { send_check(thread,integer_at(t,1,r),provider,root,lean,m,work,n); }'),
        ('    start_work(next_key(work),key,thread,prompt);',
         '    if arch_mode==2 || arch_mode==4 { arch_stage(prompt); }\n    if watch_packet==2 { send_decide(prompt,n,key,32); }'),
        ('    if recognized!=ops_used { fail("store: unsupported table in change log"); }',
         '    prepare_table(put(want,0,"send_tickets"),put(query,0,"id ticket workspace client window thread token route predecessor binding prompt body turn"),1145,0);'),
        ('  var dir_n;', '  include "send_state.kn"\n  buf launch_record: Launch[1];'),
        ('    out_n=put(out,0,"thread turn prompt provider root lean request");', '    include "watch_start.kn"'),
        ('  include "forms/native/write.kn"', '  include "branch_state.kn"'),
        ('  proc main() {', '  include "branch.kn"\n  include "commands.kn"\n  include "panes.kn"\n  include "reading.kn"\n  include "diagnosis.kn"\n  include "inbox.kn"'),
        ('    var cmd=0;', '''    if is(want,c,"pane-change") { return pane_change(); }
    if is(want,c,"reports") && argc()==3 { return report_list(); }
    if is(want,c,"report-target") && argc()==8 { return report_target(); }
    if is(want,c,"crash-report") && argc()==4 { return crash_report(number_arg(3)); }
    if is(want,c,"diagnose") && argc()==5 { return crash_prompt(number_arg(3),number_arg(4)); }
    if is(want,c,"revision") && argc()==7 { return revision_page(0); }
    if is(want,c,"revision-page") { return revision_page(1); }
    if is(want,c,"catalog") && argc()==4 { return catalog_page(); }
    if is(want,c,"pick-root") && argc()==7 { return pick_root(number_arg(3),number_arg(4)); }
    if is(want,c,"pick-review") && argc()==7 { return pick_review(number_arg(3),number_arg(4),number_arg(5),1); }
    if is(want,c,"pick-list") && argc()==7 { return pick_review(number_arg(3),number_arg(4),number_arg(5),0); }
    if is(want,c,"pick-saved") && argc()==7 { return pick_saved(number_arg(3),number_arg(4),number_arg(5)); }
    if is(want,c,"pick-files") && argc()==7 { return pick_edit(number_arg(3),number_arg(4),number_arg(5)); }
    if is(want,c,"send-picked") && (argc()==5 || argc()==7) {
      allow_root_list=1;
      arch_mode=3;
      pick_read();
      return send_target(number_arg(3));
    }
    if is(want,c,"watch-picked") && argc()==6 {
      allow_root_list=1;
      arch_mode=4;
      watch_packet=2;
      send_prefix(1);
      return begin_turn(number_arg(3));
    }
    if is(want,c,"send-files") && argc()==5 {
      allow_root_list=1;
      arch_mode=1;
      arch_read_claim();
      return send_target(number_arg(3));
    }
    if is(want,c,"desktop-target") && argc()==8 {
      allow_root_list=1;
      send_bound=1;
      return send_target(number_arg(3));
    }
    if is(want,c,"send-target") && argc()==5 {
      allow_root_list=1;
      return send_target(number_arg(3));
    }
    if is(want,c,"send-resolve") && argc()==4 { return send_resolve(number_arg(3)); }
    if is(want,c,"watch-files") && argc()==6 {
      allow_root_list=1;
      arch_mode=2;
      watch_packet=2;
      send_prefix(1);
      return begin_turn(number_arg(3));
    }
    if is(want,c,"watch-release") && argc()==5 {
      allow_root_list=1;
      watch_packet=2;
      send_prefix(1);
      return begin_turn(number_arg(3));
    }
    if is(want,c,"watch-lock") && argc()==4 {
      let thread=number_arg(3);
      if thread<=0 { fail("store: invalid watch thread"); }
      lock_store(1,1);
      return abandoned(thread);
    }
    if is(want,c,"watch-start") && argc()==5 {
      allow_root_list=1;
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
        shutil.copyfile(HERE / "inbox.kn", root / "inbox.kn")
        shutil.copyfile(HERE / "reading.kn", root / "reading.kn")
        shutil.copyfile(HERE / "watch_start.kn", root / "watch_start.kn")
        send = HERE.parent / "send"
        declarations = []
        shutil.copyfile(send / "archive_link.kn", root / "archive_link.kn")
        for part in ("digest.kn", "ledger.kn", "archive.kn", "archive_store.kn", "picked.kn"):
            content = digest_source() if part == "digest.kn" else (send / part).read_text()
            fields, procs = content.split("  proc ", 1)
            declarations.append(fields)
            (root / part).write_text("  proc " + procs)
        (root / "send_state.kn").write_text("".join(declarations))
        shutil.copyfile(send / "target.kn", root / "target.kn")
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
