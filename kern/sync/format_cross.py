"""Read frozen draft data through Slop on both Linux targets, without a writable adapter."""
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys
from tempfile import TemporaryDirectory

from build import VALUE_READERS, source, procedure
from cases import WORK, SYNC, call
from compare import exports
from format_test import NEWER, LAYOUT, bound_pair, replaced, tree
from schema_cases import OPTIONAL, future_files, optional, renamed, spans, typed_tables, wrong_last
from pair_test import SCOPE


def probe():
    # Compose the production table reader and exporter, with no lock,
    # write, import or supervisor. Tests use only quiescent private copies.
    code = source()
    globals_ = """
        format_names format_page format_fd format_used format_end format_left format_key format_keys format_specs format_dir format_suffix format_slots format_next format_lengths format_sizes format_widths format_pkeys format_counted format_threads format_retain format_loaded format_touched format_snapshot locked_snapshot locked_threads locked_messages locked_work locked_tickets
        info incident_write_v incident_write_m dir_n out out_n query flags picks head
        log_start log_size log_valid draft_rows draft_links draft_slots pair_last
        peer_keys peer_ids peer_selected peer_order peer_count_keys peer_scope peer_at peer_end
    """
    methods = f"""
        keyed read_up_to slurp format_bucket format_lookup format_frames log_load flush hex {VALUE_READERS} keyed_table side projects_table
        column_kind typed_layout layout integer_at draft_key draft_find draft_index
        same_text check_log_tail char_size whitespace trimmed_start number_arg validate_prompt
        incident_write_rotate incident_write_mix incident_write_digest
        peer_take peer_u32 peer_add peer_catalog peer_manifest peer_select peer_match
        peer_key peer_field peer_export format_file format_fill format_byte format_count
        format_integer format_jump format_skip format_present format_strings format_kind format_values format_columns
        format_layout format_header format_table
        format_register format_registry format_identifier format_entry format_directory format_changes format_log format_scan sync_refuse sync_scan
    """
    # The read-only ARM64 target lacks seek. Drain the identical span with
    # bounded reads. All counts, tags and name comparisons stay native.
    code = code.replace(procedure(code, "format_jump"), """  proc format_jump(n) {
    var remaining=n;
    while remaining>0 {
      var take=remaining;
      if take>len(format_page) { take=len(format_page); }
      let got=read(format_fd,format_page,0,take);
      if got==0 { return 0; }
      format_left=format_left-got;
      remaining=remaining-got;
    }
    return 1;
  }""")
    parts = [code[:code.index("layout DraftChange ")], "task(1) {"]
    for field in globals_.split():
        line, = re.findall(rf"^  (?:words|var|buf) {field}\b.*;$", code, re.M)
        parts.append(line)
    store = (Path(__file__).resolve().parents[1] / "store/store.kn").read_text()
    for field in ("link_complete", "profiles_loaded", "profile_rows", "profile_args",
                  "profile_count"):
        line, = re.findall(rf"^  (?:words|var) {field}\b.*;$", store, re.M)
        parts.append(line)
    parts.append(store[store.index("  buf blob_page["):store.index("  buf head[16]")])
    parts.append('  include "forms/native/log.kn"')
    parts.extend(procedure(code, name) for name in methods.split())
    parts.append(store[store.index("  proc blob_slices("):store.index("  # A pinned descriptor")])
    # Check quiescent copies with the same native relationship code on
    # both CPUs. The cross target cannot acquire the production lock.
    parts.append(procedure(code, "find_key"))
    for name in ("lookup", "regular", "profile_image", "profile_tables", "link_open", "link_load",
                 "link_restore", "link_ascii", "link_compare", "link_order", "link_present",
                 "link_increasing", "link_text_index", "link_unique", "link_ids", "link_row",
                 "link_ref", "link_extra", "link_choices",
                 "link_message", "link_retries", "link_acceptance", "link_tickets",
                 "link_plan", "check_links"):
        body = procedure(store, name)
        if name == "profile_tables":
            # The audit validates definitions without caching UI indexes.
            for marker in ("hidden_profiles=", "      profile_first[r]=a;"):
                assert body.count(marker) == 1
                body = body.replace(marker, "")
        parts.append(body)
    audit = procedure(store, "inspect_links")
    assert audit.count("lock_store(0,1);") == 1
    parts.append(audit.replace("lock_store(0,1);", "if sync_scan(0)!=0 { return 78; }"))
    parts.append("""
  proc main() {
    crc_init();
    if argc()<3 { return 64; }
    dir_n=arg(1,path);
    if dir_n<1 || dir_n+200>len(path) { return 64; }
    if argc()==3 && is(want,arg(2,want),"check-links") { return inspect_links(); }
    if argc()!=4 || !is(want,arg(2,want),"export") { return 64; }
    let sent=number_arg(3);
    if sent<0 { fail("Invalid draft cursor"); }
    peer_end=read_up_to(0,700001);
    if peer_end>700000 { fail("Invalid draft page"); }
    let issue=sync_scan(0);
    if issue!=0 { return sync_refuse(issue); }
    log_load();
    check_log_tail();
    peer_catalog();
    peer_match(0);
    if peer_at!=peer_end { fail("Unexpected projects"); }
    draft_rows=layout(side(put(want,0,"project_drafts")),put(query,0,"seq project draft body"),3);
    draft_links=layout(side(put(want,0,"draft_families")),put(query,0,"rowid draft family"),1);
    draft_index();
    peer_export(sent);
    if pair_last!=0 && pair_last<=sent { fail("Invalid last sequence"); }
    return flush();
  }
}
""")
    return "\n".join(parts)


def compile_probes(root):
    program = root / "export.kn"
    program.write_text(probe())
    compiler = Path(os.environ["SLOP"])
    emulator = shutil.which("qemu-aarch64-static")
    assert emulator, "Need qemu-aarch64-static"
    for arch, runner in (("x86_64", []), ("aarch64", [emulator])):
        target = root / arch
        binary = compiler.with_name(compiler.name + "-cross") if runner else compiler
        flags = ["--target", arch] if runner else []
        subprocess.run([binary, "build", program, "--io", "--include", os.environ["SLOP_TREE"],
                        *flags, "-o", target], check=True, timeout=60)
        yield [*runner, target]


def compare(tools, db, *args, data, error=None):
    values = []
    # Allow only the normal sync executable to create the store lock.
    for index, tool in enumerate(tools):
        before = tree(db)
        result = subprocess.run([*tool, db, *map(str, args)], env={}, input=data,
                                capture_output=True, timeout=6)
        if index or result.returncode == 78:
            assert tree(db) == before
        values.append((result.returncode, result.stdout, result.stderr))
    assert values[0] == values[1] == values[2], [v[0] for v in values]
    code, reply, reason = values[0]
    if error is not None:
        assert code == 2 and not reply and error.encode() in reason
        return reason.rstrip(b"\n")
    if code == 78:
        assert not reply and reason in (NEWER, LAYOUT)
        return reason
    assert not code and not reason
    return reply


def check(tmp):
    tools = [[SYNC], *compile_probes(tmp)]
    tests = Path(__file__).resolve().parents[1] / "store/relations_test.py"
    subprocess.run([sys.executable, "-B", tests, WORK/"store", os.environ["SLOP_TREE"],
                    "--cross", *tools[1], *tools[2]], check=True, timeout=60)
    exports(lambda *args, **kwargs: compare(tools, *args, **kwargs))
    h = bound_pair(tmp)
    db = h.p.a
    def read():
        return compare(tools, db, "export", 0, data=SCOPE)
    reference = call(db, "export", 0, data=SCOPE)
    assert reference.startswith(b"DSC1") and read() == reference
    tables = [f for f in db.glob("*.ktb") if not f.name.startswith("draft-peer-")]
    assert len(tables) == 87
    tables.extend(db / f"{name}.ktb" for name in OPTIONAL)
    fields = dict(typed_tables())
    for path in tables:
        with replaced(path, b"KTB2"):
            assert read() == NEWER
        with replaced(path, b"KTB1\x3f"):
            assert read() == LAYOUT
        raw = path.read_bytes() if path.exists() else optional(path.stem)
        with replaced(path, renamed(raw)):
            assert read() == LAYOUT
        with replaced(path, wrong_last(raw, fields[path.stem])):
            assert read() == LAYOUT
    for i, (name, raw) in enumerate(spans(), start=1):
        path = db / f"{name}.ktb"
        with replaced(path, raw):
            assert read() == reference
        with replaced(path, renamed(raw)):
            assert read() == LAYOUT
    print(f"schema scan: {i} encoded spans and last-column changes compared on both CPUs")
    for target, data in future_files(db):
        with replaced(target, data):
            assert read() == LAYOUT
    with replaced(db / "log.ktl", b"KTL3"):
        assert read() == NEWER
    assert read() == reference
    print("read-only x86-64 and ARM64: 30 exports, 380 incompatible headers, names, types or changes and restored log matched")


if __name__ == "__main__":
    with TemporaryDirectory(dir=WORK) as folder:
        check(Path(folder))
