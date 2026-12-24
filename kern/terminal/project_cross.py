"""Run the project editor and confirmation screens on both Linux targets."""
from contextlib import contextmanager
import os
from pathlib import Path
from struct import pack, unpack_from
import subprocess
import sys
from tempfile import TemporaryDirectory

from build import program, section
from compare import CLEAR, PAGE_DOWN, TAB, client, frame
from project_test import ENTER, NEW, OPEN, d, directory
from usage_test import drive


def probe():
    # Use the real field input, escaping, wrapping, review and paging code.
    # The host supplies the complete native plan so this task needs only pipes.
    text = program()
    return section(text, "layout TextEdge", "task {") + """
task {
  buf packet[24];
  buf inserted[131072];
  buf frame[4194304];
  buf page_text[4194304];
  buf digits[16];
  var page_n;
  var used;
  var rw_ack;
  var screen_w;
  var screen_h;
""" + "".join(section(text, start, stop) for start, stop in (
        ("  buf form_fields[", "  var form_created;"),
        ("  var form_name;", "  var saved_turns;"),
        ("  var review_width;", "  var review_armed;"),
        ("  buf starts: TextEdge", "  var rows_n;"),
        ("  var step_n;", "  words pattern["),
        ("  proc scalar(i)", "  proc piece(a)"),
        ("  proc csi()", "  proc title(r)"),
        ("  proc review_scroll(code,", "  proc file_key_scroll("),
        ("  proc review_lines(n)", "  proc review_screen()"),
        ("  proc form_invalid()", "  proc form_remove()"),
        ("  proc form_hint()", "  proc span(total,"),
    )) + """
  proc draw() {
    used=0;
    csi(); used=put(frame,used,"0m");
    csi(); used=put(frame,used,"2J");
    form_screen();
    write(1,frame,0,used);
    return 0;
  }

  proc field(n) {
    var i=0;
    while i<n {
      let got=read(0,inserted,i,n-i);
      if got==0 { fail("short field"); }
      i=i+got;
    }
    form_input(n);
    if form_problem!=0 { fail("invalid field"); }
    return 0;
  }

  proc main() {
    var i=0;
    while i<24 {
      let got=read(0,packet,i,24-i);
      if got==0 { fail("missing header"); }
      i=i+got;
    }
    screen_w=load32(packet,0);
    screen_h=load32(packet,4);
    form_init=load32(packet,8);
    let folders=load32(packet,12);
    let name_n=load32(packet,16);
    let plan_n=load32(packet,20);
    if screen_w<56 || screen_w>512 || screen_h<9 || screen_h>256 ||
       form_init>1 || name_n>128 || folders>131072 || plan_n>len(form_plan) ||
       plan_n<80 { fail("invalid header"); }
    init_width();
    if put(digits,0,"0123456789abcdef")!=16 { fail("digits"); }
    field(folders);
    form_field=1;
    field(name_n);
    form_field=0;
    i=0;
    while i<plan_n {
      let got=read(0,form_plan,i,plan_n-i);
      if got==0 { fail("short plan"); }
      i=i+got;
    }
    let shown=load32(form_plan,20);
    let at=80-32*form_init;
    if load32(form_plan,0)!=plan_n || shown==0 || shown>140000 ||
       shown+at>=plan_n || utf8(form_plan,at,shown)!=at+shown { fail("invalid plan"); }
    draw();
    form_field=1;
    form_follow=1;
    draw();
    form_size=plan_n;
    review_top=0;
    draw();
    while review_end<review_total {
      review_scroll(401,screen_h-5);
      draw();
    }
    return 0;
  }
}
"""


def build(root):
    source = root / "project.kn"
    source.write_text(probe())
    compiler = Path(os.environ["SLOP"])
    for suffix, flags, runner in (("", [], []), ("-cross", ["--target", "aarch64"], ["qemu-aarch64-static"])):
        tool = compiler.with_name(compiler.name + suffix)
        target = root / tool.name
        subprocess.run([tool, "build", source, "--io", *flags, "-o", target], check=True, timeout=60)
        yield [*runner, target]


@contextmanager
def terminal(root, store, initial):
    if initial:
        with client(d.BIN / "terminal", store, NEW) as send:
            yield send
    else:
        with drive(store, root / "drafts") as send:
            send()
            send(OPEN)
            yield send


def rendering(root, store, initial, folders, name, width, height):
    with terminal(root, store, initial) as send:
        send(b"", width, height)
        yield send(d.paste(folders), width, height)
        yield send(TAB+d.paste(name), width, height)
        for page in range(256):
            body = send(PAGE_DOWN if page else ENTER, width, height)
            yield body
            if any("Enter create" in line for _, line in body.values()):
                return
        raise AssertionError("review did not reach the last page")


def compare(root, commands, initial, count):
    if initial:
        store = root / "new"
        action = ["plan-init"]
    else:
        store, _ = d.fixture(root, f"existing-{count}")
        d.command(store, "workspace-id")
        action = ["plan-open", "61", "62"]
        before = d.rows(store, "projects")
    paths = [directory(root / f"folder {int(initial)} {count} {i} π猫 \\") for i in range(count)]
    folders = "\n".join(map(str, paths)).encode()
    name = "work π".encode() if count == 1 else b""
    request = pack("<II", len(name), len(folders))+name+folders
    plan = subprocess.check_output([d.BIN / "projects", store, *action], input=request, timeout=15)
    assert unpack_from("<I", plan)[0] == len(plan)
    total = 0
    for width, height in ((56, 9), (79, 12), (120, 22), (512, 256)):
        header = pack("<6I", width, height, initial, len(folders), len(name), len(plan))
        data = header+folders+name+plan
        left, right = [subprocess.check_output(cmd, input=data, timeout=15) for cmd in commands]
        assert left == right and left.startswith(CLEAR)
        if width == 512:
            assert b"\\u{3c0}" in left and b"\\u{732b}" in left and b"\\\\" in left
        actual = rendering(root, store, initial, folders, name, width, height)
        for body, expected in zip(left.split(CLEAR)[1:], actual, strict=True):
            assert frame(CLEAR+body) == expected, (initial, count, width, total)
            total += 1
    for cmd in commands:
        result = subprocess.run(cmd, input=data[:-1], timeout=15, capture_output=True)
        assert result.returncode and b"short plan" in result.stderr and not result.stdout
    assert all(not list(p.iterdir()) for p in paths)
    if initial:
        assert not store.exists()
    else:
        assert d.rows(store, "projects") == before
    return total


def main(root):
    commands = list(build(root))
    total = sum(compare(root, commands, initial, n) for initial in (True, False) for n in (1, 32))
    print(f"projects: {total} frames matched the terminal on x86-64 and emulated ARM64, four cut plans refused")


if __name__ == "__main__":
    d.BIN = Path(sys.argv[1]).resolve() if len(sys.argv) == 2 else d.HERE / ".build"
    with TemporaryDirectory() as tmp:
        main(Path(tmp))
