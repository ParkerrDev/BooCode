"""Build the terminal and its private session, controller and watcher tools."""
from importlib.util import module_from_spec, spec_from_file_location
import os
import re
import runpy
from pathlib import Path
import subprocess
import sys
import tempfile

HERE = Path(__file__).resolve().parent


def section(source, first, last):
    if source.count(first) != 1 or source.count(last) != 1:
        raise ValueError(f"Review the native source boundary {first!r} to {last!r}")
    start = source.index(first)
    return source[start:source.index(last, start)]


def viewer_source():
    # Share the decoder's frame limits. Metal rejects the unused desktop
    # and replay functions in the rest of this module.
    extent = (HERE.parent / "watch/extent.kn").read_text()
    return section(extent, "# P3P1", "# P3P3") + (HERE / "viewer.kn").read_text()


def composer_parts():
    # Use the desktop's exact excerpt, delta format, budget and coalescing
    # rules. The terminal has fixed pane slices and its own scalar decoder.
    desktop = HERE.parent / "desktop/src"
    reply = section((desktop / "messages.kn").read_text(),
                    "  proc reply_start(", "  # Only the locked reader can")
    reply += section((desktop / "reply.kn").read_text(),
                     "  proc reply_end(", "  proc reply_apply(")
    if reply.count("let next = decode(p);") != 2:
        raise ValueError("Review the desktop reply decoder")
    reply = reply.replace("let next = decode(p);", "let cp = scalar(p);\n      let next = p + step_n;")
    reply = change(reply, "copybytes(reply_quote, n, ar,", "copybytes(reply_quote, n, page_text,")
    storage = (desktop / "editor_storage.kn").read_text()
    fields = section(storage, "  buf changes[", "  # Optional in-memory")
    fields = change(fields, "buf edit_shadow[4194304]", "buf edit_shadow[524288]")
    editor = (desktop / "editor.kn").read_text()
    undo = section(editor, "  proc trim_shadow(", "  # Another editor")
    undo = change(undo, "    reset_column(r);\n", "")
    undo += editor[editor.index("  proc reserve_edit("):]
    # Desktop labels carry per-edit byte ranges. The terminal stores
    # plain text, so its history only depends on changed bytes.
    for hook in (
        "    store32(chip_steps,r*66564,0);",
        "      copybytes(chip_steps,first*516,chip_steps,(first+skip_)*516,(count-skip_+1)*516);",
        "    copybytes(chip_steps,chip_snapshot(r),chip_pending,0,516);",
        "    let marks_=chip_splice(r,s,n,start,removed,added);",
    ):
        undo = change(undo, hook + "\n", "")
    undo = change(undo, "if marks_==0 && removed == added", "if removed == added")
    undo = change(undo, section(undo, "    let cell = draft_cell(r);", "    if kind == 0"),
                  "    let n = undo_old;\n")
    undo = change(undo, "    copybytes(gb_text, 0, ar, s, n);\n", "")
    undo = change(undo, "cmpbytes(ar, s+start,", "cmpbytes(gb_text, start,")
    undo = undo.replace("gb_text", "undo_text").replace("ar[base_ap+", "gb_text[r*131072+")
    undo = undo.replace("ar, base_ap+", "gb_text, r*131072+")
    undo = change(change(undo, "anchors[r]", "undo_mark"), "carets[r]", "undo_caret")
    for word in ("anchor", "prefix", "changes"):
        undo = re.sub(rf"\b{word}\b", "draft_" + word, undo)
    fields = change(fields, "buf changes[", "buf draft_changes[")
    return {"undo_fields": fields, "undo": undo + (HERE / "undo.kn").read_text(),
            "reply": reply + (HERE / "reply.kn").read_text()}


def program():
    store = (HERE.parent / "store/store.kn").read_text()
    core = (HERE.parent / "core/core.kn").read_text()
    # The CLI retains its shared lock until exit. Return the descriptor
    # here so a live view can release it immediately after loading.
    lock = section(store, "  proc lock_shared()", "  # Opening a workspace")
    for fd in ("ro", "fd"):
        line = f'try lock({fd},1) else {{ fail("store: cannot lock the store"); }}'
        assert lock.count(line) == 1
        lock = lock.replace(line, line + f"\n    view_fd={fd};")
    read = section(store, "  proc read_up_to(", "  # Low-level workspace locks")
    for field in ("start", "valid", "size"):
        assignment = f"    log_{field}={field};\n"
        assert read.count(assignment) == 1
        read = read.replace(assignment, "")
    exclusive = section(store, "  proc lock_exclusive()", "  # Keep the shared lock")
    exclusive = change(exclusive, "    return 0;", "    view_fd=lk;\n    return 0;")
    # Share the store's staged publication and identity checks. The
    # renderer owns the lock and has already decoded the thread table.
    identity = section(store, "  proc workspace_id_cmd()", "  # No clock or counter fallback.")
    body = section(identity, "    if len(arena)-start<17", "    var i=0;")
    body = change(body, "    } else {", """    } else {
      if start_writes==0 { fail("terminal: workspace identity disappeared"); }""")
    main = (HERE / "terminal.kn").read_text()
    # Use Rune's forward scanner without the desktop Backspace and
    # scalar-caret query procedures. Slop rejects unused procedures.
    rune = Path(os.environ["KERN_TREE"]) / "rune"
    scan = runpy.run_path(str(HERE.parent / "grapheme_source.py"))["scanner"](rune)
    saved = (HERE / "saved.kn").read_text()
    divide = saved.index("  proc saved_choose(")
    calls = (
        section(store, "  proc same_text(", "  # Native profile tables")
        + section(store, "  proc matches(", "  proc saved_text(")
        + section(store, "  proc char_size(", "  # Rust trims the entire")
        + section(store, "  proc catalog_table()", "  # The catalog keeps")
        + section((HERE.parent / "branch/reading.kn").read_text(), "  proc catalog_match(",
                  "  # Each row has a stable").replace("source_key", "catalog_fold").replace("query_n", "needle_n")
        + section(store, "  proc work_table(", "  proc selection_table(")
        + section(store, "  proc regular(", "  proc table_path(")
        + section(store, "  proc profile_image(", "  proc prepare_images(")
        + section(store, "  proc profile_available(", "  proc enabled_provider(")
        + section(store, "  proc mode_provider(", "  proc mode_arg(")
        + section(store, "  proc mode_table(", "  proc turn_lean(")
        + section(store, "  proc enabled_mode(", "  proc reply_provider(")
        + section(store, "  proc reply_measurements(", "  proc check_reply(")
        + section(store, "  proc check_measurement(", "  proc emit_first(")
        + section(store, "  proc calls_index(", "  # The Rust header appears")
        + section(store, "  proc calls_label(", "  # Responses bind the exact turn")
    )
    # Validate the profile arguments without retaining the launcher offsets.
    calls = change(calls, "      profile_first[r]=a;\n", "")
    archive = HERE.parent / "send"
    fields, digest = runpy.run_path(str(archive / "digest_source.py"))["digest_source"]().split("  proc ", 1)
    declarations, checks = (archive / "archive.kn").read_text().split("  proc ", 1)
    project = runpy.run_path(str(HERE.parent / "projects/build.py"))
    components = {
        "format_fields": section(store, "  buf format_names[", "  buf head[16]"),
        "opening": project["format_source"]() + section(store, "  proc attachment_base(", "  proc threads_table("),
        "identity": (
            exclusive
            + section(store, "  proc stage(m)", "  proc install_blob(").replace("prefix", "temp_prefix")
            + section(store, "  proc random_id()", "  # Use the same 16 big-endian bytes")
            + "  proc workspace_identity(n,start) {\n" + body + "    return 0;\n  }\n"
        ),
        "archive_fields": fields + declarations,
        "archive": "  proc " + digest + "  proc " + checks + (archive / "archive_link.kn").read_text(),
        "mode_fields": section(store, "  words mode_row[", "  words profile_first["),
        "saved_index": saved[:divide],
        "saved_view": saved[divide:],
        "call_reader": calls.replace("matches(", "label_eq("),
        "scanner": section(scan, "  proc gb_entry(", "  proc gb_delete("),
        "width": (HERE / "reference/width.kn").read_text(),
        "tool_event": (HERE.parent / "desktop/src/tool_event.kn").read_text(),
        "readers": (
            read
            + lock
            + section(store, "  proc cell(", "  proc attachment_base(")
            + section(store, "  proc threads_table(", "  proc projects_table()")
            + section(store, "  proc messages_table()", "  # Compaction only replaces")
            + section(store, "  proc ieq(", "  proc threads_cmd()")
            + section(store, "  proc number_arg(", "  # ---- Explicit project saves.")
            + section(core, "  proc lower(c)", "  # Write code point c as UTF-8.")
        ),
    }
    for part in ("clusters", "private", "live", "firsts", "view", "retry", "picked_io", "delivery", "queue", "text", "editor",
                 "history", "review", "picked_ui", "files", "rewind_io", "rewind", "launch", "provider_io",
                 "providers", "catalog", "revision_io", "fork_io", "revision", "fork", "retry_ui", "shelf_io", "shelf", "usage_io", "usage", "project_io", "project", "screen", "keys"):
        components[part] = (HERE / f"{part}.kn").read_text()
    components.update(composer_parts())
    # Keep ties, very small shares and integer overflow handling identical
    # to the desktop. Both readers use the same five native tables.
    rows = (HERE.parent / "desktop/src/statistics_rows.kn").read_text()
    share = section(rows, "  proc usage_share(", "  proc usage_columns(")
    share = re.sub(r"\bap\b", "page_n", re.sub(r"\bar\b", "page_text", share))
    components["usage"] = share + components["usage"]
    for name, body in components.items():
        marker = "# @" + name + "@"
        assert main.count(marker) == 1
        main = main.replace(marker, body)
    return main


def change(text, marker, replacement):
    if text.count(marker) != 1:
        raise ValueError(f"Review the Rewind composition at {marker!r}")
    return text.replace(marker, replacement)


def rewind_task(root, binary):
    # Keep the desktop composition and its output entirely private to this build.
    # Add the slot guard before replay and bind sync-id inside the store lock.
    spec = spec_from_file_location("branch_build", HERE.parent / "branch/build.py")
    branch = module_from_spec(spec)
    spec.loader.exec_module(branch)
    branch.stage(root, Path(os.environ["KERN_TREE"]))
    plan = root / "branch.kn"
    plan.write_text(change(plan.read_text(), "    br_load();", ""))
    fields, digest = branch.digest_source().split("  proc ", 1)
    state, guard = (HERE / "rewind_guard.kn").read_text().split("  proc ", 1)
    private = (HERE.parent / "recovery/session.kn").read_text()
    send = (HERE.parent / "send/snapshot.kn").read_text()
    snapshot = section(send, "  proc cell(", "  proc num(") + section(send, "  proc scope_check(", "  proc load_text(")
    # The store already defines cell(table,column,row).
    helpers = ['  include "branch.kn"', "  proc " + digest,
               section(private, "  proc safe(", "  proc reserve("),
               snapshot.replace("cell(", "slot_cell("), "  proc " + guard]
    # The shared pane_expect reads the desktop slot guard, zero for rewind.
    fields += "  var parked_slots;\n"
    # The private directory and workspace id follow the displayed pane order.
    for file, name in (("commands", "br_check_tail"), ("panes", "pane_expect")):
        source = (branch.HERE / f"{file}.kn").read_text()
        start = source.index("  proc " + name + "(")
        code = source[start:source.index("\n  }", start)+4]
        helpers.append(change(code, "argc()-8", "argc()-10") if file == "panes" else code)
    layouts, buffers, reader = (HERE.parent / "desktop/rewind_store.kn").read_text().split("# @section@")
    reader = change(reader, "argc()<9 || argc()>12", "argc()<11 || argc()>14")
    reader = change(reader, "    let slot_=number_arg(3);", "    quiet_delivery();\n    let slot_=number_arg(3);")
    reader = change(reader, "    br_load();", "    br_load();\n    quiet_workspace();")
    reader = change(reader, "if confirm==0 { return flush(); }", "if confirm==0 { review_header(); return flush(); }")
    reader = change(reader, "if confirm==1 { n=rewind_proof();", "if confirm!=0 { n=rewind_proof();")
    reader = change(reader, "    scene_render(1,br_thread);",
                    "    if confirm==2 { return terminal_stage(slot_,count,thread,off,size); }\n"
                    "    scene_render(1,br_thread);")
    helpers.append(change(reader, "argc()-8", "argc()-10"))
    helpers.append((HERE / "launch_store.kn").read_text())
    helpers.append((HERE / "shelf_store.kn").read_text())
    profiles = (HERE.parent / "accounts/profiles.kn").read_text()
    helpers.append(section(profiles, "  proc install_schema(", "  proc ensure_schemas("))
    declarations, checks = (HERE.parent / "send/archive.kn").read_text().split("  proc ", 1)
    fields += declarations
    helpers.append("  proc " + checks)
    helpers.append((HERE / "fork_store.kn").read_text())
    task = layouts + branch.STORE.read_text()
    for marker, hook in (
        ("  var dir_n;", fields + state + buffers + "  buf reviewed[790528];"),
        ('  include "forms/native/write.kn"', '  include "branch_state.kn"'),
        ("  proc main() {", "\n".join(helpers)),
        ("    # Decide the command before anything reuses want.", """
    if is(want,c,"fork-view") { return terminal_fork(0); }
    if is(want,c,"fork-confirm") { return terminal_fork(1); }
    if is(want,c,"launch") { return terminal_launch(); }
    if is(want,c,"shelf") { return terminal_shelf(); }
    if is(want,c,"review") { return rewind_read(0); }
    if is(want,c,"confirm") { return rewind_read(1); }
    if is(want,c,"stage") { return rewind_read(2); }
    if argc()>=3 { fail("Expected a rewind request."); }"""),
    ):
        task = change(task, marker, hook + "\n" + marker)
    source = root / "rewind.kn"
    source.write_text(task)
    subprocess.run([os.environ["KERN"], "--json", "build", source, "--include", root,
                    "--io", "--files", "-o", binary], check=True, timeout=90)


def provider_task(root, binary):
    # Use the very same selection, handoff and atomic pane replacement as
    # the desktop. Only this private helper speaks the terminal protocol.
    task = runpy.run_path(str(HERE.parent / "accounts/build.py"))["source"](picker=True)
    fields, logic = (HERE / "provider_store.kn").read_text().split("# @procedures@")
    guard = (HERE / "rewind_guard.kn").read_text()
    fields += guard[:guard.index("  proc quiet_slot(")]
    fields += "  buf revision_input[4194304];\n  var change_project;\n  var change_old;\n  var change_role;\n"
    private = (HERE.parent / "recovery/session.kn").read_text()
    send = (HERE.parent / "send/snapshot.kn").read_text()
    locks = (section(private, "  proc safe(", "  proc reserve(")
             + section(guard, "  proc quiet_slot(", "  proc quiet_workspace("))
    snapshot = section(send, "  proc cell(", "  proc num(") + section(send, "  proc scope_check(", "  proc load_text(")
    task = change(task, "  var dir_n;", fields.replace("metadata", "slot_meta") + "  var dir_n;")
    helper = snapshot.replace("cell(", "slot_cell(") + locks.replace("metadata", "slot_meta")
    at = logic.index("  proc provider_decision(")
    task = change(task, "  proc choice_commit(", helper + logic[:at] + "\n  proc choice_commit(")
    task = change(task, "  proc selection_cmd(", logic[at:] + "\n  proc selection_cmd(")
    # Check the locked source and resolved history body inside the original
    # store planner. Every other caller keeps the ordinary store semantics.
    task = change(task, "  proc selection_cmd(", (HERE / "revision_store.kn").read_text()
                  + "\n  proc selection_cmd(")
    for marker, before in (
        ("    if action==0 { validate_edit(role,n,old); }", """
    if provider_task==3 {
      if integer_at(t,1,r)!=change_project || cl[old]!=change_old ||
         cmpbytes(arena,cv[old],revision_input,n,cl[old])!=0 ||
         (change_role==1 && matches(role,put(want,0,"user"))!=1) ||
         (change_role==2 && matches(role,put(want,0,"assistant"))!=1) {
        fail("Message changed. Reopen it before saving.");
      }
    }"""),
        ("    if cl[old]!=n || cmpbytes(arena,cv[old],arena,off,n)!=0 {", """
    if provider_task==3 && (n!=size_ || cmpbytes(arena,off,revision_input,0,n)!=0) {
      fail("Earlier revision changed.");
    }"""),
        ("    var cmd=0;", """
    if is(want,c,"message-reply") && argc()==9 { return terminal_reply(); }
    if is(want,c,"message-change") && argc()==13 { return terminal_change(); }
    if is(want,c,"provider-view") && argc()==5 {
      if arg(4,workspace_id)!=32 { fail("Invalid workspace."); }
      provider_task=1;
      return selection_cmd(number_arg(3),0);
    }
    if is(want,c,"provider-apply") && argc()>=9 && argc()<=12 {
      quiet_delivery();
      provider_task=2;
      return selection_cmd(number_arg(3),1);
    }"""),
        ("    if save==0 { return choice_display(thread,project,version,a,current,action,last,context); }",
         "    if provider_task!=0 { return provider_decision(t,thread,project,version,a,current,action,last,context); }"),
        ('    tx_row(put(want,0,"provider_choices"),2,thread);',
         "    if provider_task==2 && dest!=thread { picker_replace(dest); }"),
        ("    if t<0 || tab_rows[t]==0 {", "    if provider_task==2 { provider_stage(dest); }"),
        ('    out_n=put(out,0,"thread version");',
         "    if provider_task==2 { head[0]=1; write(1,head,0,1); return 0; }"),
    ):
        task = change(task, marker, before + "\n" + marker)
    path = root / "picker.kn"
    path.write_text(task)
    subprocess.run([os.environ["KERN"], "--json", "build", path, "--include", os.environ["KERN_TREE"],
                    "--io", "--files", "-o", binary], check=True, timeout=90)


def session_task():
    # Extend only this client's worker so private saves share the slot lock.
    source = (HERE.parent / "recovery/session.kn").read_text()
    source = change(source, '  include "forms/native/storage.kn"\n  include "forms/native/pack.kn"',
                    '  include "forms/native/write.kn"\n  include "forms/native/row.kn"')
    edit = (HERE / "shelf_session.kn").read_text()
    fields, methods = edit.split("  proc edit_stem()")
    source = change(source, "  buf workspace_id[32];", fields + "  buf workspace_id[32];")
    source = change(source, "  proc command() {", "  proc edit_stem()" + methods + "\n  proc command() {")
    return change(source, "  proc command() {\n    let n=findbyte(header,0,line_n,32);\n    cursor=n+1;", """  proc command() {
    let n=findbyte(header,0,line_n,32);
    cursor=n+1;
    if is(client_name,client_n,"terminal") {
      if is(header,n,"edit-open") { return edit_open(); }
      if is(header,n,"edit-stage") { return edit_stage(); }
      if is(header,n,"edit-splice") { return edit_splice(); }
      if is(header,n,"edit-park") { return edit_park(); }
      if is(header,n,"edit-check") { return edit_settle(0); }
      if is(header,n,"edit-clear") { return edit_settle(1); }
    }""")


if __name__ == "__main__":
    target = Path(sys.argv[1]) if len(sys.argv) == 2 else HERE / ".build/terminal"
    target.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(dir=os.environ.get("TMPDIR", "/var/tmp")) as folder:
        rewind_task(Path(folder), target.with_name("rewind"))
        provider_task(Path(folder), target.with_name("picker"))
        subprocess.run([sys.executable, "-B", HERE.parent / "projects/build.py",
                        target.with_name("projects")], check=True)
        subprocess.run([sys.executable, "-B", HERE.parent / "statistics/build.py",
                        target.with_name("statistics")], check=True)
        viewer = Path(folder) / "viewer.kn"
        viewer.write_text(viewer_source())
        subprocess.run([os.environ["KERN"], "--json", "build", viewer,
                        "--include", HERE, "--io", "--files", "--spawn", "-o", target.with_name("viewer")], check=True)
        task = Path(folder) / "renderer.kn"
        task.write_text(program())
        subprocess.run([HERE.parent / "watch/build.sh", target.parent.absolute()], check=True)
        subprocess.run([sys.executable, "-B", HERE.parent / "send/build.py", target.with_name("durable")], check=True)
        worker = Path(folder) / "session.kn"
        worker.write_text(session_task())
        for source, binary in ((worker, target.with_name("session")), (task, target)):
            spawn = ["--spawn"] if source == task else []
            subprocess.run([os.environ["KERN"], "--json", "build", source, "--include", os.environ["KERN_TREE"],
                            "--io", "--files", *spawn, "-o", binary], check=True)
