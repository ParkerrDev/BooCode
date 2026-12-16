"""Add pane staging to the accounts task in a private desktop build."""
import argparse
import os
from pathlib import Path
import runpy
import subprocess
import tempfile

HERE = Path(__file__).resolve().parent


def source():
    task = runpy.run_path(str(HERE.parent / "accounts/build.py"))["source"](picker=True)
    hooks = [
        ("  var dir_n;", "  var picker_mode;\n  var picker_private;"),
        ("    if size!=pf[3] || cmpbytes(arena,pf[2],source_key,0,size)!=0 { return 0; }",
         """    if picker_mode==2 && size==1 && source_key[0]>=48 && source_key[0]<=57 {
      let mode=transfer_mode();
      if mode>0 && source_key[0]==48+mode { return 1; }
      return 0;
    }"""),
        ("  proc choice_commit(t,thread,version,dest) {", (HERE / "picker_store.kn").read_text()),
        ("    if save==0 { return choice_display(thread,project,version,a,current,action,last,context); }",
         """    if picker_mode==3 {
      return picker_handoff(t,thread,project,version,a,action,last,context);
    }
    if picker_mode==1 {
      return picker_view(thread,project,version,a,current,action,last,context);
    }"""),
        ("    if current!=chosen && action==2 { dest=choice_fork(thread,last,a); }",
         "    if picker_mode==2 { picker_check(thread,current,chosen); }"),
        ('    tx_row(put(want,0,"provider_choices"),2,thread);',
         "    if picker_mode==2 && dest!=thread { picker_replace(dest); }"),
        ("    if t<0 || tab_rows[t]==0 {", "    if picker_mode==2 { picker_preview(dest); }"),
        ('    out_n=put(out,0,"thread version");', "    if picker_mode==2 { return 0; }"),
        ('    if is(want,c,"selection") && argc()==4 { return selection_cmd(number_arg(3),0); }',
         """    if is(want,c,"picker-view") && argc()==6 {
      picker_mode=1;
      return selection_cmd(number_arg(3),0);
    }
    if is(want,c,"picker-handoff") && argc()>=13 && argc()<=16 {
      picker_mode=3;
      return selection_cmd(number_arg(3),0);
    }
    if is(want,c,"picker-assign-private") && argc()>=21 && argc()<=24 {
      picker_mode=2;
      picker_private=1;
      return selection_cmd(number_arg(3),1);
    }
    if is(want,c,"picker-assign") && argc()>=20 && argc()<=23 {
      picker_mode=2;
      return selection_cmd(number_arg(3),1);
    }"""),
    ]
    for marker, code in hooks:
        if task.count(marker) != 1:
            raise ValueError(f"Expected one picker insertion site at {marker!r}")
        task = task.replace(marker, code + "\n" + marker)
    return task


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("output", nargs="?", type=Path, default=HERE / "build/picker")
    args = parser.parse_args()
    with tempfile.TemporaryDirectory(dir=os.environ.get("TMPDIR", "/var/tmp")) as folder:
        path = Path(folder) / "picker.kn"
        path.write_text(source())
        subprocess.run([os.environ["KERN"], "--json", "build", path, "--include", os.environ["KERN_TREE"],
                        "--io", "--files", "-o", args.output], check=True, timeout=90)
