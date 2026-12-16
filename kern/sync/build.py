"""Compose only the local draft exchange entry points with the store and core."""
from pathlib import Path
import os
import re
import runpy
import subprocess
import sys
import tempfile

HERE = Path(__file__).resolve().parent


def once(source, marker, replacement):
    if source.count(marker) != 1:
        raise ValueError(f"expected one insertion site for {marker!r}")
    return source.replace(marker, replacement)


VALUE_READERS = """cell stored_value stored_size stored_range stored_length stored_label
    stored_values stored_mask stored_schema stored_reset stored_rows stored_problem stored_input
    history_plan history_span merge_history extend_history history_tail apply_image"""


def procedure(source, name):
    marker = f"  proc {name}("
    if source.count(marker) != 1:
        raise ValueError(f"expected one procedure {name}")
    start = source.index(marker)
    end = source.index("\n", start)
    if not source[start:end].endswith(" }"):
        end = source.index("\n  }", end)+4
    return source[start:end]


def merge(core):
    names = ("digit", "alower", "hexval", "hex_field", "equals_field", "remember_draft",
             "prior_draft", "merge_draft")
    # The store uses arena for text and out for the pending reply. Keep
    # merge diagnostics separate until the incoming page has committed.
    source = "\n".join(procedure(core, name) for name in names)
    words = (*names, "nchanges", "changes", "fs", "fl", "absent", "count", "o")
    source = re.sub(r"\b(" + "|".join(words) + r")\b", r"peer_\1", source)
    return source.replace("inp[", "arena[").replace("cmpbytes(inp,s,inp,", "cmpbytes(arena,s,arena,").replace(
        "put(out,peer_o,", "put(query,peer_o,")


def source():
    store = (HERE.parent / "store/store.kn").read_text()
    core = (HERE.parent / "core/core.kn").read_text()
    layout, = (s for s in core.splitlines() if s.startswith("layout DraftChange "))
    keys = (Path(os.environ["KERN_TREE"]) / "forms/native/keys.kn").read_text()
    constants = store[store.index("list incident_write_iv {"):store.index("# Rust char::is_alphanumeric")]
    fields = "format_names format_page format_fd format_used format_end format_left format_key format_keys format_specs format_dir format_suffix format_slots format_next format_lengths format_sizes format_widths format_pkeys format_counted format_threads format_retain format_loaded format_touched format_snapshot locked_snapshot locked_threads locked_messages locked_work locked_tickets info staging incident_write_v incident_write_m dir_n out scene_mode out_n query flags picks head log_start log_size log_valid draft_rows draft_links draft_slots"
    globals_ = []
    for name in fields.split():
        line, = re.findall(rf"^  (?:words|var|buf) {name}\b.*;$", store, re.M)
        globals_.append(line)
    names = f"""read_up_to slurp format_bucket format_lookup format_frames log_load lock_exclusive publish_frame lock_shared
        stage open_stage publish_stage install flush room emit emit_int hex random_id random_hex {VALUE_READERS} keyed_table side projects_table column_kind typed_layout
        layout integer_at draft_key draft_find draft_index same_text check_log_tail
        char_size whitespace trimmed_start number_arg validate_prompt draft_put draft_commit
        incident_write_rotate incident_write_mix incident_write_digest"""
    methods = "\n".join(procedure(store, name) for name in names.split())
    # No local undo or compaction state in the exchange task.
    start = methods.index("    i=0;\n    while i<tab_rows[draft_undo] {")
    methods = methods[:start] + methods[methods.index("    return 0;", start):]
    methods = once(methods, '    replay(draft_undo,put(want,0,"draft_undo"),1);', '')
    # Delay paired publication until the resulting checkpoint fits too.
    methods = once(methods, '    return publish_frame(start,n);', """
    if pair_active==1 { pair_start=start; pair_size=n; return 0; }
    return publish_frame(start,n);""")
    headers = runpy.run_path(str(HERE.parent / "projects/build.py"))["header_source"]()
    digest = runpy.run_path(str(HERE.parent / "send/digest_source.py"))["digest_source"]()
    digest = once(digest, "b3_tree[4128]", "b3_tree[32768]")
    digest = once(digest, "n>131288", "n>1048576")
    digest_fields, digest_code = digest.split("  proc ", 1)
    return "\n".join(['include "text/props/white_space.kn"', constants, layout, "task(1) {",
                      *globals_, digest_fields, (HERE / "pair_state.kn").read_text(),
                      (HERE / "state.kn").read_text(), '  include "forms/native/write.kn"',
                      '  include "forms/native/row.kn"', '  include "forms/native/encode.kn"',
                      procedure(keys, "keyed"), procedure(keys, "find_key"), methods,
                      "  proc " + digest_code,
                      (HERE / "projects.kn").read_text(), merge(core), (HERE / "page.kn").read_text(),
                      (HERE / "pair_files.kn").read_text(), (HERE / "evidence.kn").read_text(),
                      headers, (HERE / "format.kn").read_text(),
                      (HERE / "pin.kn").read_text(), (HERE / "pair.kn").read_text(),
                      (HERE / "run.kn").read_text(), (HERE / "host.kn").read_text(),
                      (HERE / "sync.kn").read_text()])


if __name__ == "__main__":
    with tempfile.TemporaryDirectory(dir=os.environ.get("TMPDIR", "/var/tmp")) as work:
        task = Path(work) / "sync.kn"
        task.write_text(source())
        subprocess.run([os.environ["KERN"], "build", task, "--files", "--io",
                        "--include", os.environ["KERN_TREE"], "-o", sys.argv[1]], check=True)
