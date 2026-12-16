"""Build the Kern desktop window: write build/faces.kn, the proc that copies
the frozen faces of reference/fonts.kn into the task's arrays, then compile
desktop.kn, which includes it and the fragments in src/."""

import os
import re
import subprocess
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent


def loader(fonts):
    """A proc that copies the face lists into the task's arrays and map."""
    faces = [int(m.group(1)) for m in re.finditer(r"^  (\d+) \d+ \d+ \d \d+$", fonts, re.M)]
    lists = set(re.findall(r"^list (\w+) ", fonts, re.M))
    lines = ["  proc load_faces() {", "    var i = 0;"]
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
        [kern, "build", "desktop.kn", "--include", ".", "--io", "-o", "build/desktop"],
        cwd=HERE,
        timeout=300,
    )
    sys.exit(done.returncode)


if __name__ == "__main__":
    main()
