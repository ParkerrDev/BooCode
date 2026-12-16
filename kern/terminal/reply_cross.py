"""Replay the in-memory portion of Reply on both Linux targets without file I/O."""
from hashlib import sha256
import os
from pathlib import Path
from struct import pack, unpack_from
import subprocess
from tempfile import TemporaryDirectory

from build import program, section
from reply_test import capture


def probe():
    # Slice the assembled terminal so this exercises the actual adapters
    # around the shared Slop formatter and history, including pane offsets.
    source = program()
    fields = section(source, "  buf reply_quote[", "  var insert_n;")
    scalar = section(source, "  proc scalar(i)", "  proc unsafe_char(")
    history = section(source, "  proc trim_shadow(", "  proc undo_apply(")
    quote = section(source, "  proc reply_start(", "  proc reply_check(")
    return """include "text/props/white_space.kn"
task {
  buf packet[16];
  buf page_text[2097152];
  buf gb_text[524288];
  words sizes[4];
  words carets[4];
  var step_n;
  var queue_edit;
""" + fields + scalar + history + quote + """
  proc emit(a,b,n) {
    if n<0 || n>131072 { fail("invalid restored length"); }
    store32(packet,0,a);
    store32(packet,4,b);
    store32(packet,8,n);
    write(1,packet,0,12);
    write(1,undo_text,0,n);
    return 0;
  }

  proc main() {
    var i=0;
    while i<16 {
      let got=read(0,packet,i,16-i);
      if got==0 { fail("missing header"); }
      i=i+got;
    }
    let length=load32(packet,0);
    let size=load32(packet,4);
    let a=load32(packet,8);
    let b=load32(packet,12);
    if length>len(page_text) || size>131072 || a>size || b>size { fail("bad header"); }
    i=0;
    while i<length {
      let got=read(0,page_text,i,length-i);
      if got==0 { fail("short message"); }
      i=i+got;
    }
    let base=3*131072;
    i=0;
    while i<size {
      let got=read(0,gb_text,base+i,size-i);
      if got==0 { fail("short draft"); }
      i=i+got;
    }
    let n=reply_prefix(0,length);
    if n==0 || n+size>131072 {
      copybytes(undo_text,0,gb_text,base,size);
      emit(a,b,size);
      emit(a,b,size);
      return emit(a,b,size);
    }
    clear_edits(3);
    sizes[3]=size;
    undo_begin(3,0,0,size,0,0);
    copybytes(gb_text,base+n,gb_text,base,size);
    copybytes(gb_text,base,reply_quote,0,n);
    sizes[3]=size+n;
    carets[3]=n;
    undo_flush();
    if edit_count[3]!=1 { fail("missing change"); }
    let at=change_at[3*129];
    copybytes(undo_text,0,gb_text,base,size+n);
    emit(size+n,size+n,size+n);
    validate_edits(3,size+n);
    if edit_count[3]!=1 { fail("missing draft guard"); }
    let old=patch_edit(at,size+n,0);
    remember_edit(3,old);
    emit(load32(draft_changes,at+16),load32(draft_changes,at+20),old);
    let caret=load32(draft_changes,at+24);
    let restored=patch_edit(at,old,1);
    remember_edit(3,restored);
    emit(caret,caret,restored);
    # Closing the previous pane must preserve the whole draft guard.
    shift_edits(2);
    validate_edits(2,restored);
    if edit_count[2]!=1 { fail("lost history on pane close"); }
    if size>0 {
      # The original suffix is outside the newly inserted quote.
      undo_text[n]=255-undo_text[n];
      validate_edits(2,restored);
      if edit_count[2]!=0 || edit_count[3]!=1 { fail("stale pane history"); }
    }
    return 0;
  }
}
"""


def snapshots(data):
    values = []
    i = 0
    for _ in range(3):
        a, b, size = unpack_from("<III", data, i)
        i += 12
        assert i+size <= len(data)
        values.append(f"{a} {b} {size} {sha256(data[i:i+size]).hexdigest()}")
        i += size
    assert i == len(data)
    return " ".join(values)


def run(program_path, compiler, runner):
    target = program_path.with_name(compiler)
    tree = Path(os.environ.get("SLOP_TREE") or os.environ["KERN_TREE"])
    flags = ["--target", "aarch64"] if runner else []
    subprocess.run([tree / compiler, "build", program_path, "--include", tree, "--io",
                    *flags, "-o", target], check=True, timeout=60)
    count = 0
    for body, repeat, draft, copies, a, b, version, _, _, expected in capture("reply/actions.kn"):
        if not version:
            continue  # The stale version test requires the real store.
        old, text = draft.encode()*copies, body.encode()*repeat
        packet = pack("<IIII", len(text), len(old), a, b) + text + old
        raw = subprocess.run([*runner, target], input=packet, stdout=subprocess.PIPE,
                             check=True, timeout=15).stdout
        assert snapshots(raw) == expected, (compiler, count)
        count += 1
    assert count == 10
    print(compiler, "Reply, Undo and Redo matched 30 captured states in pane four")


if __name__ == "__main__":
    with TemporaryDirectory(dir=os.environ.get("TMPDIR", "/var/tmp")) as temp:
        test = Path(temp) / "quote.kn"
        test.write_text(probe())
        compiler = Path(os.environ.get("SLOP") or os.environ["KERN"]).name
        run(test, compiler, [])
        run(test, compiler + "-cross", ["qemu-aarch64-static"])
