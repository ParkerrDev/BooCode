"""Check the joint tree and arena bound and reject an off-by-one mutant."""
from argparse import ArgumentParser
from itertools import product
from pathlib import Path
import os
from struct import pack, unpack
from subprocess import run
from tempfile import TemporaryDirectory

HERE = Path(__file__).parent
DRIVER = """
task {
  buf data[32];
  proc main() {
    var p = 0;
    while p < len(data) {
      let n = read(0,data,p,len(data)-p);
      if n == 0 {
        if p != 0 { fail("short case"); }
        return 0;
      }
      p = p+n;
      if p == len(data) {
        let room = markdown_room(bitcast_i64(load64(data,0)),bitcast_i64(load64(data,8)),
                                 bitcast_i64(load64(data,16)),bitcast_i64(load64(data,24)));
        store32(data,0,room+1);
        write(1,data,0,4);
        p = 0;
      }
    }
    return 0;
  }
}
"""


def reference(room, used, space, needed):
    if not (0 <= used <= room <= 4096 and 0 <= needed <= space <= 1048576):
        return -1
    capacity = min(room, (space-needed)//16)
    return capacity-used if used <= capacity else -1


def main():
    parser = ArgumentParser()
    parser.add_argument("--arm", action="store_true")
    args = parser.parse_args()
    compiler = Path(os.environ["KERN_TREE"])/"kern-cross"
    edge = (-2**63, -1, 0, 1, 2, 2**63-1)
    nodes = (*edge, 127, 128, 4095, 4096, 4097)
    arena = (*edge, 15, 16, 17, 31, 32, 65535, 65536, 1048575, 1048576, 1048577)
    rows = list(product(nodes, nodes, arena, arena))
    for used in range(4097):
        for offset in (-1, 0, 15, 16):
            rows.append((4096, used, 1000+16*used+offset, 1000))
    data = b"".join(pack("<4q", *row) for row in rows)
    expected = [reference(*row)+1 for row in rows]
    rule = (HERE/"src/markdown_room.kn").read_text()
    with TemporaryDirectory() as tmp:
        path = Path(tmp)/"budget.kn"
        source = rule+"\nfn main(r,u,s,n) = markdown_room(r,u,s,n)\n"
        check = [compiler, "check", path, "--strict", "--laws", HERE/"src/markdown_room.laws.kn"]
        path.write_text(source)
        run(check, check=True, timeout=30)
        path.write_text(source.replace("/16", "/15"))
        bad = run(check, capture_output=True, timeout=30)
        assert bad.returncode == 1 and b"E34" in bad.stderr
        path.write_text(rule+DRIVER)
        targets = [("x86_64", [])]
        if args.arm:
            targets.append(("aarch64", ["qemu-aarch64-static"]))
        for target, prefix in targets:
            for profile, flags in (("direct", []), ("optimized", ["--opt"])):
                exe = path.with_suffix("."+target)
                run([compiler, "build", path, "--target", target, "--io", *flags, "-o", exe], check=True, timeout=30)
                out = run([*prefix, exe], input=data, capture_output=True, check=True, timeout=30).stdout
                assert list(unpack(f"<{len(rows)}I", out)) == expected
                print(target, profile, len(rows), "Markdown allocation cases")


if __name__ == "__main__":
    main()
