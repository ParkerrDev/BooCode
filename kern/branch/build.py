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
        ('  var stdin_wrapper;', '  var codex_alias;\n  var codex_tty;\n  var codex_row;\n  var codex_home;'),
        ('  proc preset_ok(n) {', '  include "codex_alias.kn"'),
        ('    if profile_count==0 { return 1; }', '    if codex_alias==1 { return codex_profile(n); }'),
        ('    if matches(provider,put(want,0,"Codex"))==1 { return put(arena,start,"codex"); }',
         '    if codex_alias==1 { return put(arena,start,"codex"); }'),
        ('    if matches(provider,put(want,0,"Codex"))==1 { return 2; }',
         '    if codex_alias==1 { return 2; }'),
        ('    try let size=arg(4,want) else { fail("store: invalid watched provider"); }',
         '    if codex_alias==1 && n<=131072 && matches(provider,arg(4,want))==1 { return 0; }'),
        ('    if (h==1 && matches(provider,put(want,0,"Claude"))==1) ||',
         '    if codex_alias==1 && h==2 { return 0; }'),
        ('    check_prompt(m,thread,integer_at(work,3,w),provider);',
         '    if codex_alias==1 { codex_finish(thread,key,integer_at(work,3,w),provider); }'),
        ("  buf out[1048576];", "  buf wrapper_argv[4096];"),
        ('task(1) {', 'include "launch_wire.kn"'),
        # Picked files and bound desktop queries use watched provider restrictions.
        # The queued form also has project and count arguments.
        ('    if watch_packet!=0 || argc()==5 { return 1; }', '    if arch_mode==3 || send_bound==1 || codex_alias==1 { return 1; }'),
        ('  proc begin_turn(thread) {', '  include "digest.kn"\n  include "ledger.kn"\n  include "archive.kn"\n  include "archive_link.kn"\n  include "archive_store.kn"\n  include "pick_publish.kn"\n  include "view_pane.kn"\n  include "picked.kn"\n  include "history_export.kn"\n  include "history_files.kn"\n  include "blank_files.kn"\n  include "target.kn"'),
        ('    let request=turn_context(m,thread,n);',
         '    if watch_packet==2 { send_check(thread,integer_at(t,1,r),provider,root,lean,m,work,n); }'),
        ('    start_work(next_key(work),key,thread,prompt);',
         '    if arch_mode==2 || arch_mode==4 { arch_stage(prompt); }\n    if watch_packet==2 { send_decide(prompt,n,key,32); }'),
        ('    if recognized!=ops_used { fail("store: unsupported table in change log"); }',
         '    prepare_table(put(want,0,"send_tickets"),put(query,0,"id ticket workspace client window thread token route predecessor binding prompt body turn"),1145,0);'),
        ('  var scene_mode;', '  buf parked_keys[2176];\n  var parked_count;\n  var parked_slots;\n  words parked_rows[68];\n  var parked_visible;'),
        ('  proc scene_overview(p,t,tm,count,desktop) {', '  include "parked.kn"'),
        ('    var recent=0;', '    parked_sidebar(p,t,tm,count);'),
        ('      if desktop==1 && show==0 && recent<6 && cl[cell(t,3,i)]<=512 {',
         '      if parked_shown(i)==1 { show= -1; }'),
        ('  var dir_n;',  '  include "send_state.kn"\n  buf launch_record: Launch[1];'),
        ('    out_n=put(out,0,"thread turn prompt provider root lean request");', '    include "watch_start.kn"'),
        ('  include "forms/native/write.kn"', '  include "branch_state.kn"'),
        ('  proc main() {', '  include "branch.kn"\n  include "commands.kn"\n  include "panes.kn"\n  include "reading.kn"\n  include "diagnosis.kn"\n  include "inbox.kn"'),
        ('    var cmd=0;', '''    if is(want,c,"pane-change") { return pane_change(0); }
    if is(want,c,"editor-pane") { return pane_change(2); }
    if is(want,c,"editor-reload") && argc()==3 { return pane_reload(1); }
    if is(want,c,"private-pane") { return pane_change(1); }
    if is(want,c,"private-reload") && argc()==3 { return pane_reload(0); }
    if is(want,c,"reports") && argc()==3 { return report_list(); }
    if is(want,c,"report-target") && argc()==8 { return report_target(); }
    if is(want,c,"crash-report") && argc()==4 { return crash_report(number_arg(3)); }
    if is(want,c,"diagnose") && argc()==5 { return crash_prompt(number_arg(3),number_arg(4)); }
    if is(want,c,"revision") && argc()==7 { return revision_page(0); }
    if is(want,c,"revision-page") { return revision_page(1); }
    if is(want,c,"catalog") && argc()==4 { return catalog_page(); }
    if is(want,c,"desktop-blank-root") && argc()==9 { return blank_files(0); }
    if is(want,c,"desktop-blank-local") && argc()==9 { return blank_files(1); }
    if is(want,c,"desktop-blank-copy") && argc()==11 { return blank_files(2); }
    if is(want,c,"desktop-blank-retire") && argc()==11 { return blank_files(3); }
    if is(want,c,"desktop-path-root") && argc()==9 { return history_files(4); }
    if is(want,c,"desktop-archive-counts") && argc()==9 { return history_files(0); }
    if is(want,c,"desktop-archive-list") && argc()==10 { return history_files(1); }
    if is(want,c,"desktop-archive-export") && argc()==11 { return history_files(3); }
    if is(want,c,"desktop-archive-reuse") && argc()==11 { return history_files(2); }
    if is(want,c,"desktop-pick-local") && argc()==9 {
      pick_desktop=1;
      return pick_edit(number_arg(3),number_arg(4),number_arg(5));
    }
    if is(want,c,"desktop-pick-consume") && argc()==9 {
      pick_desktop=1;
      return pick_consume(number_arg(3),number_arg(4),number_arg(5));
    }
    if is(want,c,"desktop-pick-queue") && argc()==10 {
      pick_desktop=1;
      return pick_queue(number_arg(3),number_arg(4),number_arg(5));
    }
    if is(want,c,"desktop-pick-queue-view") && argc()==9 {
      pick_desktop=1;
      return pick_queue_view(number_arg(3),number_arg(4),number_arg(5));
    }
    if (is(want,c,"desktop-pick-enqueue") && argc()==10) ||
       ((is(want,c,"desktop-pick-dispatch") || is(want,c,"desktop-pick-queued")) && argc()==11) {
      if is(want,c,"desktop-pick-enqueue") { pick_enqueuing=1; }
      if is(want,c,"desktop-pick-queued") { pick_from_queue=1; }
      pick_desktop=1;
      allow_root_list=1;
      arch_mode=3;
      if read_up_to(0,66)!=65 { fail("files: invalid desktop claim"); }
      return send_target(number_arg(3));
    }
    if is(want,c,"pick-root") && argc()==7 { return pick_root(number_arg(3),number_arg(4)); }
    if is(want,c,"pick-queue-view") && argc()==8 { return pick_queue_view(number_arg(3),number_arg(4),number_arg(5)); }
    if is(want,c,"pick-review") && (argc()==7 || argc()==8) { return pick_review(number_arg(3),number_arg(4),number_arg(5),1); }
    if is(want,c,"pick-list") && argc()==7 { return pick_review(number_arg(3),number_arg(4),number_arg(5),0); }
    if is(want,c,"pick-saved") && argc()==7 { return pick_saved(number_arg(3),number_arg(4),number_arg(5)); }
    if is(want,c,"pick-queue") && argc()==9 { return pick_queue(number_arg(3),number_arg(4),number_arg(5)); }
    if is(want,c,"pick-consume") && argc()==8 { return pick_consume(number_arg(3),number_arg(4),number_arg(5)); }
    if (is(want,c,"pick-enqueue") && argc()==9) || (is(want,c,"pick-dispatch") && argc()==10) {
      allow_root_list=1;
      arch_mode=3;
      if argc()==9 { pick_enqueuing=1; }
      if argc()==10 && number_arg(6)!=0 { pick_from_queue=1; }
      if read_up_to(0,66)!=65 { fail("files: invalid delivery claim"); }
      return send_target(number_arg(3));
    }
    if is(want,c,"pick-local") && argc()==8 { return pick_edit(number_arg(3),number_arg(4),number_arg(5)); }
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
    if is(want,c,"desktop-codex") && (argc()==11 || argc()==13) {
      codex_alias=1;
      allow_root_list=1;
      send_bound=1;
      return send_target(number_arg(3));
    }
    if is(want,c,"terminal-codex") && argc()==7 {
      codex_alias=1;
      allow_root_list=1;
      return send_target(number_arg(3));
    }
    if is(want,c,"watch-tty-codex") && argc()==7 {
      codex_tty=1;
      codex_alias=1;
      allow_root_list=1;
      watch_packet=2;
      send_prefix(1);
      return begin_turn(number_arg(3));
    }
    if is(want,c,"watch-codex") && argc()==7 {
      codex_alias=1;
      allow_root_list=1;
      watch_packet=2;
      send_prefix(1);
      return begin_turn(number_arg(3));
    }
    if is(want,c,"receipt-tty-codex") && argc()==10 {
      codex_alias=1; codex_tty=1;
      allow_root_list=1;
      return end_turn(number_arg(3),2);
    }
    if is(want,c,"finish-tty-codex") && argc()==10 {
      codex_alias=1; codex_tty=1;
      allow_root_list=1;
      return end_turn(number_arg(3),0);
    }
    if is(want,c,"receipt-codex") && argc()==10 {
      codex_alias=1;
      allow_root_list=1;
      return end_turn(number_arg(3),2);
    }
    if is(want,c,"finish-codex") && argc()==10 {
      codex_alias=1;
      allow_root_list=1;
      return end_turn(number_arg(3),0);
    }
    if is(want,c,"desktop-stdin") && (argc()==9 || argc()==11) {
      stdin_wrapper=1;
      allow_root_list=1;
      send_bound=1;
      return send_target(number_arg(3));
    }
    if is(want,c,"desktop-target") && (argc()==8 || argc()==10) {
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
    if is(want,c,"watch-stdin") && argc()==6 {
      stdin_wrapper=1;
      allow_root_list=1;
      watch_packet=2;
      send_prefix(1);
      return begin_turn(number_arg(3));
    }
    if is(want,c,"finish-stdin") && argc()==7 {
      stdin_wrapper=1;
      return end_turn(number_arg(3),0);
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


def stage_export(root, send):
    # Probe the selected compiler, including cross-build wrappers. A plain
    # rename would silently replace an existing file on older compilers.
    probe = root / "publish_probe.kn"
    probe.write_text("""task(1) {
  buf a[1];
  proc main() {
    try rename_new(a,1,a,1) else { return errno(); }
    return 0;
  }
}
""")
    result = subprocess.run([os.environ["KERN"], "--json", "build", probe,
                             "--io", "--files", "-o", root / "publish_probe"],
                            capture_output=True, timeout=30)
    target = root / "history_export.kn"
    publish = root / "pick_publish.kn"
    if result.returncode == 0:
        shutil.copyfile(send / target.name, target)
        shutil.copyfile(send / publish.name, publish)
    elif b'"E78"' in result.stdout + result.stderr:
        publish.write_text("""  proc pick_publish(end) {
    if end<1 { fail("files: invalid staging path"); }
    return 0;
  }
""")
        target.write_text("""  proc history_export(content,n) {
    if content<0 || n<2 { fail("files: invalid export request"); }
    fail("files: this build lacks atomic save support");
  }
""")
    else:
        raise RuntimeError(f"Archive export probe failed: {result.stdout!r} {result.stderr!r}")


def build(root, output, planner=False):
    stage(root, Path(os.environ["KERN_TREE"]))
    args = [os.environ["KERN"], "--json", "build"]
    if planner:
        args.append(root / "branch_driver.kn")
    else:
        shutil.copyfile(HERE.parent / "provider/launch_wire.kn", root / "launch_wire.kn")
        shutil.copyfile(HERE / "commands.kn", root / "commands.kn")
        shutil.copyfile(HERE / "parked.kn", root / "parked.kn")
        shutil.copyfile(HERE / "panes.kn", root / "panes.kn")
        shutil.copyfile(HERE / "diagnosis.kn", root / "diagnosis.kn")
        shutil.copyfile(HERE / "inbox.kn", root / "inbox.kn")
        shutil.copyfile(HERE / "reading.kn", root / "reading.kn")
        shutil.copyfile(HERE / "watch_start.kn", root / "watch_start.kn")
        send = HERE.parent / "send"
        declarations = []
        shutil.copyfile(send / "archive_link.kn", root / "archive_link.kn")
        for part in ("digest.kn", "ledger.kn", "archive.kn", "archive_store.kn", "view_pane.kn", "picked.kn"):
            content = digest_source() if part == "digest.kn" else (send / part).read_text()
            fields, procs = content.split("  proc ", 1)
            declarations.append(fields)
            (root / part).write_text("  proc " + procs)
        (root / "send_state.kn").write_text("".join(declarations))
        stage_export(root, send)
        shutil.copyfile(send / "blank_files.kn", root / "blank_files.kn")
        shutil.copyfile(send / "history_files.kn", root / "history_files.kn")
        shutil.copyfile(send / "codex_alias.kn", root / "codex_alias.kn")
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
