"""Compare the terminal's Usage parser and every rendered page on both Linux targets."""
import os
from pathlib import Path
from struct import pack
import subprocess
import sys
from tempfile import TemporaryDirectory

from build import program, section
from compare import CLEAR, PAGE_DOWN, TAB, frame
from usage_test import HERE, OPEN, REF, RANGES, compare_page, d, drive, fixture, proxy


def probe():
    # Reuse the assembled reader, integer share arithmetic, renderer, text
    # widths and control filter. The test driver supplies the reader output.
    text = program()
    return section(text, "table width0 {", "task {") + """
task {
  buf packet[16];
  buf frame[4194304];
  buf page_text[4194304];
  buf rw_result[922000];
  var page_n;
  var used;
  var screen_w;
  var screen_h;
""" + "".join(section(text, start, stop) for start, stop in (
        ("  buf usage_text[", "  buf form_fields["),
        ("  var step_n;", "  words pattern["),
        ("  proc scalar(i)", "  proc piece(a)"),
        ("  proc csi()", "  proc title(r)"),
        ("  proc usage_line(n)", "  proc usage_receive()"),
        ("  proc usage_share(part,", "  proc usage_refresh(days)"),
        ("  proc usage_print(x,", "  proc form_command("),
    )) + """
  proc main() {
    var i=0;
    while i<16 {
      let got=read(0,packet,i,16-i);
      if got==0 { fail("missing report header"); }
      i=i+got;
    }
    usage_end=load32(packet,0);
    let days=load32(packet,4);
    screen_w=load32(packet,8);
    screen_h=load32(packet,12);
    if days>90 || usage_end>len(usage_text) || screen_w<40 || screen_w>512 ||
       screen_h<8 || screen_h>256 { fail("invalid report header"); }
    i=0;
    while i<usage_end {
      let got=read(0,rw_result,i,usage_end-i);
      if got==0 { fail("short report"); }
      i=i+got;
    }
    if usage_tables(days)==0 { fail("invalid report"); }
    init_width();
    while usage_tab<4 {
      usage_top=0;
      while usage_top==0 || usage_top<usage_count() {
        used=0;
        csi(); used=put(frame,used,"0m");
        csi(); used=put(frame,used,"2J");
        usage_screen();
        write(1,frame,0,used);
        usage_top=usage_top+usage_page();
      }
      usage_tab=usage_tab+1;
    }
    return 0;
  }
}
"""


def build(root):
    path = root / "usage.kn"
    path.write_text(probe())
    compiler = Path(os.environ["KERN"])
    cross = compiler.with_name(compiler.name + "-cross")
    binaries = []
    for tool, flags, runner in ((compiler, [], []), (cross, ["--target", "aarch64"], ["qemu-aarch64-static"])):
        target = root / tool.name
        subprocess.run([tool, "build", path, "--io", *flags, "-o", target], check=True, timeout=60)
        binaries.append([*runner, target])
    return binaries


def expected(send, page, key, width, height):
    yield send(key, width, height)
    for tab, rows in enumerate((14, len(page["by_provider"]), len(page["timeline"]), len(page["by_model"]))):
        if tab:
            yield send(TAB, width, height)
        stride = 1 if not tab or width >= 112 else 2 if tab == 2 else 3
        step = (height - 5) // stride
        for _ in range(step, rows, step):
            yield send(PAGE_DOWN, width, height)


def compare(root, commands):
    store, _ = fixture(root, "cross")
    report = root / "report"
    task = proxy(root / "projection", f"sys.stdout.buffer.write(Path({str(report)!r}).read_bytes())")
    count = 0
    for line in (REF / "cases.txt").read_text().splitlines():
        case, span, clock, zone = line.split()
        key, days = RANGES[span]
        native = subprocess.check_output([d.BIN / "statistics", store, "usage-page", span, clock, zone],
                                         timeout=15)
        page = compare_page((REF / (case+".out")).read_bytes(), native)
        # A cut in the last table must fail before even the first frame.
        truncated = pack("<4I", len(native)-1, days, 120, 22) + native[:-1]
        for cmd in commands:
            refused = subprocess.run(cmd, input=truncated, capture_output=True, timeout=15)
            assert refused.returncode and not refused.stdout and b"invalid report" in refused.stderr, refused
        report.write_bytes(native)
        with drive(store, task=task) as send:
            send()
            send(OPEN)
            for width, height in ((40, 8), (111, 17), (112, 17), (120, 22)):
                packet = pack("<4I", len(native), days, width, height) + native
                left, right = [subprocess.check_output(cmd, input=packet, timeout=15) for cmd in commands]
                assert left == right and left.startswith(CLEAR), (case, width, height)
                parts = left.split(CLEAR)[1:]
                for i, (body, original) in enumerate(zip(parts, expected(send, page, key, width, height), strict=True)):
                    assert frame(CLEAR+body) == original, (case, width, height, i)
                    count += 1
                send(TAB)  # Return to Overview before changing width.
    print(f"Usage: {count} frames on x86-64 and emulated ARM64 matched the terminal, 12 Rust reports and 12 truncations")


if __name__ == "__main__":
    d.BIN = Path(sys.argv[1]).resolve() if len(sys.argv) == 2 else HERE / ".build"
    with TemporaryDirectory() as folder:
        compare(Path(folder), build(Path(folder)))
