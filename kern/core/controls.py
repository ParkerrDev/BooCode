"""Each deliberately wrong rule must build, run, and change a frozen answer."""
from pathlib import Path
from struct import pack
from subprocess import run
import sys

from compare import frames

# Rule, original source, mutant. Keep edits unique to the named check.
CONTROLS = [
    ("message_action", "char_end(a,end,72)", "char_end(a,end,71)"),
    ("message_action", "end-1]==13", "end-1]==10"),
    ("message_action", "branch==0 || replaced==1", "branch==0 || replaced==0"),
    ("message_action", "count(3)!=revision", "count(3)<revision"),
    ("message_action", "fits_text(s,n,2097152)", "fits_text(s,n,2097151)"),
    ("message_action", "let stack=8-undo", "let stack=7+undo"),
    ("message_action", "local_command(a,size)==1", "local_command(a,size)==0"),
    ("message_action", "changed==1 && prior==0", "changed==1 && prior==1"),
    ("snapshot_title", "var left=96;", "var left=95;"),
    ("snapshot_title", "if left>1 { chr(43)", "if left>2 { chr(43)"),
    ("send_grace", "elapsed>=3000", "elapsed>3000"),
    ("send_grace", "3000-elapsed", "2999-elapsed"),
    ("send_grace", 'put(lit,0,"escape")', 'put(lit,0,"cancel")'),
    ("send_grace", 'put(lit,0,"submit")', 'put(lit,0,"enter")'),
    ("draft_op", "count(4)>0", "count(4)>=0"),
    ("draft_op", "live>0 && before!=1", "live>0 && before!=2"),
    ("draft_op", "1+2*held", "1+held"),
    ("draft_op", "save==1 && changed==1", "save==1 && changed==0"),
    ("draft_sync", "fl[165]>0", "fl[160]>0"),
    ("draft_sync", "count(b)<=next", "count(b)<next"),
    ("draft_sync", "total>393216", "total>=393216"),
    ("draft_sync", "hex_field(parent,32)", "hex_field(parent,31)"),
    ("draft_sync", "if absent(old+3)==1", "if absent(old+3)==0"),
    ("draft_sync", "if absent(old+4)==0", "if absent(old+4)==1"),
    ("draft_sync", "if import_page()==0", "if import_page()==1"),
    ("draft_pages", "emitted<16", "emitted<15"),
    ("draft_pages", "emitted<32", "emitted<31"),
    ("draft_pages", "seq>mark", "seq>=mark"),
    ("draft_pages", "size>393216", "size>=393216"),
    ("draft_pages", "j!=b && count(j)==1", "j==b && count(j)==1"),
    ("interface_import", "if group<3", "if group<4"),
    ("interface_import", "if cmp==0 { return 0; }", "if cmp==0 { at=mid; }"),
    ("interface_import", "if pref_start[key]>=0", "if pref_start[key]>1048576"),
    ("interface_import", "jws(be,e)!=e-1", "jws(be,e)>e-1"),
    ("interface_import", "if loose==0", "if loose==1"),
    ("interface_import", "ui[0].large=pref_flag(6)", "ui[0].large=pref_flag(7)"),
    ("interface_save", "rev!=count(1)", "rev<count(1)"),
    ("interface_save", "sizes[4]>8", "sizes[4]>=8"),
    ("interface_save", "sizes[2]>256", "sizes[2]>=256"),
    ("interface_save", "sizes[0]>1024", "sizes[0]>=1024"),
    ("interface_save", "ui[0].revision=rev+1", "ui[0].revision=rev"),
    ("interface_save", "if changed {", "if changed || rev==1 {"),
    ("rewind", "fs[6]+fl[6],96)", "fs[6]+fl[6],95)"),
    ("rewind", "count(8)!=count(9)", "count(8)<count(9)"),
    ("rewind", "count(12)!=count(13)", "count(12)>count(13)"),
    ("rewind", "count(5)==0 || stopping==1", "count(5)==0 || stopping==0"),
    ("rewind", "stopping=1; remote=0", "stopping=1; remote=1"),
    ("interface_seed", "if pref_flag(14)==0", "if pref_flag(14)==1"),
    ("interface_seed", "i<e && seen<256", "i<e && seen<255"),
    ("interface_seed", "if g!=3 { seen=seen+1; }", "if g>=0 { seen=seen+1; }"),
    ("interface_seed", "choice_present(1-g,a,n,b,m)", "choice_present(g,a,n,b,m)"),
    ("edit_trace", "if pos<last { chr(49)", "if pos+1<last { chr(49)"),
    ("edit_trace", "last=pos;", "if pos>last { last=pos; }"),
    ("edit_trace", "rev=rev+1;", "rev=rev+2;"),
    ("send_grace", "if n>131072 { o=put", "if n>=131072 { o=put"),
]


def window_limits(exe, refs):
    template, *rows = (refs / "window-limits.txt").read_bytes().splitlines()
    for row in rows:
        size, expected = row.split(b" ", 1)
        n = int(size)
        body = template.replace(b"*", b"x" * (n + 1 - len(template)))
        if len(body) != n:
            raise SystemExit("incorrect window fixture length")
        for rule, fields, answer in (
            ("interface_import", (b"window", body), expected),
            ("interface_seed", (body, b"---", b"", b"", b"", b""), expected.removeprefix(b"1 ")),
        ):
            data = b"".join(pack("<I", len(field)) + field for field in fields)
            result = run([exe, rule], input=data, capture_output=True, timeout=30)
            if result.returncode or result.stderr or list(frames(result.stdout)) != [b"=" + answer]:
                raise SystemExit(f"{rule} at {n} bytes: {result.stderr[:200]!r} {result.stdout[:200]!r}")
    print(f"ok   {2 * len(rows)} window size checks")


def main(compiler, folder, tree):
    work = Path(folder)
    refs = Path(__file__).parent / "reference"
    window_limits(work / "core", refs)
    source = Path(__file__).with_name("core.kn").read_text()
    path = work / "mutant.kn"
    exe = work / "mutant"
    for rule, old, new in CONTROLS:
        if source.count(old) != 1:
            raise SystemExit(f"ambiguous mutation in {rule}: {old}")
        path.write_text(source.replace(old, new))
        run([compiler, "build", path, "--include", tree, "--io", "-o", exe], check=True, timeout=30)
        data = (refs / f"{rule}.in").read_bytes()
        expected = list(frames((refs / f"{rule}.out").read_bytes()))
        result = run([exe, rule], input=data, capture_output=True, check=True, timeout=10)
        actual = list(frames(result.stdout))
        if result.stderr or len(actual) != len(expected) or None in actual:
            raise SystemExit(f"invalid mutant output for {rule}: {new}")
        if actual == expected:
            raise SystemExit(f"survived {rule}: {old} -> {new}")
    print(f"ok   {len(CONTROLS)} negative controls")


if __name__ == "__main__":
    main(*sys.argv[1:])
