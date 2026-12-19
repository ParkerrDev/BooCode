"""Exercise the Metal history attachment adapter against the offline workspace store."""
from pathlib import Path
import os
import re
import subprocess
import sys
import tempfile

from send_window_test import fixture
from forms.storage import decode, encode
from forms.table import Table


SRC = Path(__file__).resolve().parent / "src"

# The scene supplies these bindings in a window. Keep the actual store pipe,
# picker response handler and attachment adapter unchanged in this test.
BINDINGS = """
  buf path[4096];
  buf out[1048576];
  buf name[64];
  words tb_rows[1];
  words ca[1];
  var st_panes;
  var st_window;
  var im_ticket;
  var selected;
  proc column(t,n) { return t+n; }
  proc int_cell(t,r,n) { return 3+t+0*r+0*n; }
  proc cell_at(t,r,n) { return t+r+0*n; }
  proc pane_number(r) { return r+1; }
  proc pane_thread(r) { return r+61; }
  proc editor_parent(r) { return 0*r; }
  proc active_row() { return selected; }
  proc refresh() { if ca[0]>0 { selected=ca[0]-1; } return 0; }
  proc psave_changed() { return 0; }
  proc psave_warn() { return 0; }
  proc psave_flush() { return 1; }
  proc lesser(x,y) { if x<y { return x; } return y; }
  proc greater(x,y) { if x>y { return x; } return y; }
"""

DRIVER = """
  proc main() {
    psave_slot=1; project_recovery=3; px_native=7; ds_enabled=1;
    tb_rows[0]=2;
    if arg(4,project_identity)!=32 { return 1; }
    let n=arg(1,path);
    let action=parse64(path,0,n);
    af_restore();
    if action==0 { return af_open(0); }
    if af_reload(0)==0 || af_archive_counts(0)==0 || aa_total[0]!=1 ||
       aa_keys[0]!=1200 || aa_lengths[0]!=2 { return 2; }
    if af_archive_counts(1)==0 || aa_total[1]!=0 || af_archive_load(1,1200)!=0 { return 3; }
    if af_archive_load(0,1200)==0 || aa_count[0]!=2 || aa_thread[0]!=61 ||
       aa_message[0]!=1200 || aa_bytes[0]!=4 || aa_id[0]!=51 ||
       aa_ready[0]!=1 || aa_ready[1]!=0 || aa_id[1]!=52 ||
       aa_size[0]!=6 || !is(aa_mime,aa_mime_size[0],"text/plain") { return 4; }
    if action<=4 {
      var index=0;
      if action==2 { aa_id[0]=53; }
      if action==3 { index=1; }
      if action==4 { af_digest[0]=71; }
      if af_archive_reuse(0,1200,index)!=1 { return 5; }
      if action==1 {
        if af_problem!=0 || af_count[0]!=1 || af_size[0]!=6 || cmpbytes(af_name,0,aa_name,0,6)!=0 { return 6; }
      } else { if af_problem!=5 { return 7; } }
      return 0;
    }
    if af_archive_save(0,1200,0)!=1 || af_pid==0 { return 8; }
    if action==7 { aa_cursor[0]=1; }
    if action==10 { selected=1; }
    if action==11 { aa_name[0]=65; }
    var steps=0;
    while af_pid>0 && steps<128 {
      psave_poll[0]=af_child[2];
      try let ready=waitfds(psave_poll,1,0,5000) else { return 9; }
      if ready!=1 { return 9; }
      af_receive();
      steps=steps+1;
    }
    if px_dirty!=1 || af_pid!=0 || aa_saving!=0 || ap_pending!=0 { return 10; }
    var expected=6;
    if action==5 { expected=7; }
    if action==7 || action==11 { expected=5; }
    if action==8 { expected=0; }
    if action==10 { expected=4; }
    if af_problem!=expected { return 20+af_problem; }
    return 0;
  }
}
"""


def build(root):
    storage = (SRC/"pixel_storage.kn").read_text()
    private = (SRC/"private_window.kn").read_text()
    code = (BINDINGS
            + private[:private.index("  proc psave_start(")]
            + private[private.index("  proc psave_drop("):private.index("  proc psave_stop(")]
            + private[private.index("  proc psave_wait("):private.index("  proc psave_read_line(")]
            + (SRC/"window_pipe.kn").read_text() + (SRC/"attachment_window.kn").read_text() + DRIVER)
    used = set(re.findall(r"\b\w+\b", code))
    declarations = "".join(line for line in storage.splitlines(True)
                           if (match := re.match(r"  (?:var|buf|words) (\w+)", line))
                           and match[1] in used)
    code = "task {\n"+declarations+code
    source = root/"adapter.kn"
    source.write_text(code)
    subprocess.run([os.environ["KERN"], "build", source, "--io", "--spawn", "--opt",
                    "-o", root/"adapter"], check=True, timeout=60)


def append(db, name, rows):
    path = db/(name+".ktb")
    table = decode(path.read_bytes())
    path.write_bytes(encode(Table(table.columns, (*table.rows, *rows))))


def run(program, root):
    build(root)
    (root/"store").symlink_to(program.with_name("store"))
    picker = root/"open-files"
    picker.write_text("""#!/usr/bin/python3
import pathlib, sys
assert sys.argv[1:] == ['save']
sys.stdout.buffer.write(pathlib.Path(__file__).with_name('selection').read_bytes())
""")
    picker.chmod(0o700)
    db, args = fixture(program, root)
    append(db, "messages", [(1200, 61, "user", "test", None)])
    append(db, "attachments", [(51, 1200, "fixture", "π.txt", "text/plain", 4, b"good"),
                               (52, 1200, "other", "gone.txt", "text/plain", 8, None)])
    identity = subprocess.check_output([root/"store", db, "workspace-id"], timeout=15).decode().strip()
    private = args[3]
    private.mkdir(mode=0o700)
    draft = private/f"{identity}.desktop.1.files.61.ktb"

    def check(action, selection=b""):
        (root/"selection").write_bytes(selection)
        result = subprocess.run([root/"adapter", str(action), db, private, identity], timeout=25)
        assert result.returncode == 0, (action, result.returncode)

    check(1)
    saved = draft.read_bytes()
    assert b"good" in saved and "π.txt".encode() in saved
    for action in (2, 3, 4):
        check(action)
        assert draft.read_bytes() == saved
    print("PASS message counts, thread scope, metadata, reuse, stale and unavailable rows")

    destination = root/"résumé.txt"
    path = os.fsencode(destination)
    for action in (7, 10, 11):
        check(action, path)
    check(8)
    check(9, path+b"\0"+path)
    check(9, b"relative.txt")
    assert not destination.exists()
    print("PASS stale selection, switched pane, changed metadata, cancel and malformed replies")

    check(5, path)
    assert destination.read_bytes() == b"good"
    destination.write_bytes(b"keep")
    check(6, path)
    link = root/"linked"
    link.symlink_to(destination)
    check(6, os.fsencode(link))
    assert destination.read_bytes() == b"keep" and link.is_symlink()
    assert draft.read_bytes() == saved
    print("PASS exact export, existing target and symlink refusal, draft unchanged")


if __name__ == "__main__":
    with tempfile.TemporaryDirectory() as folder:
        run(Path(sys.argv[1]).absolute(), Path(folder))
