"""Each deliberately wrong rule must build, run, and change a frozen answer."""
from pathlib import Path
from subprocess import run
import sys

from compare import frames

# Rule, original source, mutant. Keep edits unique to the named check.
CONTROLS = [
    ("message_action", "take_chars(a,end,72)", "take_chars(a,end,71)"),
    ("message_action", "end-1]==13", "end-1]==10"),
    ("message_action", "branch==0 || replaced==1", "branch==0 || replaced==0"),
    ("message_action", "count(3)!=revision", "count(3)<revision"),
    ("message_action", "fits_text(s,n,2097152)", "fits_text(s,n,2097151)"),
    ("message_action", "let stack=8-undo", "let stack=7+undo"),
    ("message_action", "local_command(a,size)==1", "local_command(a,size)==0"),
    ("message_action", "changed==1 && prior==0", "changed==1 && prior==1"),
    ("snapshot_title", "fs[1]+fl[1],96)", "fs[1]+fl[1],95)"),
    ("snapshot_title", "if left>1 { chr(43)", "if left>2 { chr(43)"),
    ("send_grace", "elapsed>=3000", "elapsed>3000"),
    ("send_grace", "3000-elapsed", "2999-elapsed"),
    ("send_grace", 'put(lit,0,"escape")', 'put(lit,0,"cancel")'),
    ("send_grace", 'put(lit,0,"submit")', 'put(lit,0,"enter")'),
]


def main(compiler, folder):
    work = Path(folder)
    refs = Path(__file__).parent / "reference"
    source = (work / "core.kn").read_text()
    path = work / "mutant.kn"
    exe = work / "mutant"
    for rule, old, new in CONTROLS:
        if source.count(old) != 1:
            raise SystemExit(f"ambiguous mutation in {rule}: {old}")
        path.write_text(source.replace(old, new))
        run([compiler, "build", path, "--io", "-o", exe], check=True, timeout=30)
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
