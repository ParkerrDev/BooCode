"""Build the Kern desktop window: write build/faces.kn, the proc that copies
the frozen faces of reference/fonts.kn into the task's arrays, then compile
desktop.kn, which includes it and the fragments in src/. With --window, also
compile the GTK 4 host in host/ to build/window."""

import os
import re
import subprocess
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent


def loader(fonts):
    """A proc that copies the face lists into the task's arrays and map,
    and each face's size, weight (thousandths) and mono flag."""
    rows = re.findall(r"^  (\d+) (\d+) (\d+) (\d) \d+$", fonts, re.M)
    faces = [int(r[0]) for r in rows]
    lists = set(re.findall(r"^list (\w+) ", fonts, re.M))
    lines = ["  proc load_faces() {", "    var i = 0;"]
    for f, size, weight, mono in rows:
        lines += [f"    fsize[{f}] = {size};", f"    fweight[{f}] = {weight};", f"    fmono[{f}] = {mono};"]
    for f in faces:
        lines += [
            "    i = 0;",
            f"    while i < len(face_{f}_adv) {{",
            f"      adv[{f * 128} + i] = from_bits32(u64(face_{f}_adv[i]));",
            "      i = i + 1;",
            "    }",
        ]
        k = 0
        while f"face_{f}_pairs_{k}" in lists:
            name = f"face_{f}_pairs_{k}"
            lines += [
                "    i = 0;",
                f"    while i < len({name}) {{",
                f"      let w = {name}[i];",
                f"      put32(pairs, {f * 65536} + shr(w, 32), bit(w, 4294967295));",
                "      i = i + 1;",
                "    }",
            ]
            k += 1
    lines += ["    return 0;", "  }", ""]
    return "\n".join(lines)


def main():
    kern = os.environ.get("KERN")
    if not kern:
        sys.exit("build.py: source ../env.sh first")
    out = HERE / "build"
    out.mkdir(exist_ok=True)
    fonts = (HERE / "reference" / "fonts.kn").read_text()
    (out / "faces.kn").write_text(loader(fonts))
    done = subprocess.run(
        [kern, "build", "desktop.kn", "--include", ".", "--io", "--files", "-o", "build/desktop"],
        cwd=HERE,
        timeout=300,
    )
    if done.returncode == 0 and "--window" in sys.argv[1:]:
        flags = subprocess.run(
            ["pkg-config", "--cflags", "--libs", "gtk4", "fontconfig"],
            capture_output=True, text=True, check=True, timeout=60,
        ).stdout.split()
        cc = ["cc", "-std=c11", "-O2", "-Wall", "-Wextra", "-Werror", "host/window.c", *flags, "-lm"]
        done = subprocess.run([*cc, "-o", "build/window"], cwd=HERE, timeout=300)
    sys.exit(done.returncode)


if __name__ == "__main__":
    main()
