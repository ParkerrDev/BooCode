"""Build the Kern desktop window: join the fragments in src/ into one task
with the frozen faces from reference/fonts.kn, then compile it."""

import os
import re
import subprocess
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
FRAGMENTS = (
    "store",
    "forms",
    "state",
    "text",
    "tree",
    "emit",
    "flex",
    "controls",
    "identity",
    "sidebar",
    "toolbar",
    "markdown",
    "messages",
    "minimap",
    "pane",
    "grid",
    "welcome",
    "hit",
    "window",
    "input",
    "live",
)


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


def source():
    fonts = (HERE / "reference" / "fonts.kn").read_text()
    rune = Path(os.environ["KERN_TREE"]) / "rune"
    stick = (rune / "stick/stick.kn").read_text()
    # Kern rejects unused functions. This task restores settled offsets
    # and checks the tail gap. It has no preceding frame to anchor yet.
    stick = "\n".join(part for part in re.split(r"(?m)(?=^fn )", stick)
                      if not part.startswith("fn stick_candidate("))
    libraries = [f'include "rune/{part}.kn"' for part in (
        "field/key", "field/move", "line/layout", "line/rules", "greedy/greedy", "virtual/window",
    )]
    libraries.extend(f'include "text/{part}.kn"' for part in
                     ("case", "props/alphabetic", "props/numeric"))
    # The multiline composer only needs vertical reveal.
    offsets = (rune / "field_scroll/offset.kn").read_text()
    libraries.append(offsets[offsets.index("fn field_reveal("):])
    # The line driver reads a packet header. Our caller already has the sizes.
    storage = (rune / "line/storage.kn").read_text()
    storage = re.sub(r"(?m)^  buf line_header:.*$", "", storage)
    body = [(HERE / "src" / f"{name}.kn").read_text() for name in FRAGMENTS]
    body[1:1] = [storage, 'include "rune/line/solve.kn"', loader(fonts)]
    return "\n".join((stick, *libraries, fonts, "task {", *body, "}", ""))


def main():
    kern = os.environ.get("KERN")
    if not kern:
        sys.exit("build.py: source ../env.sh first")
    out = HERE / "build"
    out.mkdir(exist_ok=True)
    path = out / "desktop.kn"
    path.write_text(source())
    done = subprocess.run([kern, "build", str(path), "--io", "--include", os.environ["KERN_TREE"],
                           "-o", str(out / "desktop")], timeout=300)
    sys.exit(done.returncode)


if __name__ == "__main__":
    main()
