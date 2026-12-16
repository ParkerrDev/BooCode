"""Compile the desktop task and pack its pinned static faces alongside it."""

import argparse
from hashlib import sha256
from struct import pack, unpack
import os
import re
import runpy
import subprocess
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
FRAGMENTS = (
    "store",
    "forms",
    "statistics_state",
    "state",
    "faces",
    "text",
    "mixed",
    "tree",
    "emit",
    "flex",
    "controls",
    "identity",
    "sidebar",
    "toolbar",
    "markdown",
    "harness",
    "activity",
    "messages",
    "minimap",
    "tool_event",
    "preview",
    "history",
    "bindings",
    "outbox",
    "pane",
    "grid",
    "welcome",
    "hit",
    "shelf",
    "project_form",
    "statistics",
    "statistics_rows",
    "reports",
    "search",
    "rewind",
    "picker",
    "limits",
    "limits_profiles",
    "limits_view",
    "window",
    "editor",
    "workspace_keys",
    "geometry",
    "viewport",
    "caret",
    "navigation",
    "input",
    "ime",
    "reply",
    "harness_actions",
    "shelf_actions",
    "statistics_actions",
    "report_actions",
    "rewind_actions",
    "search_actions",
    "picker_actions",
    "limits_actions",
    "activity_actions",
    "workspace",
    "project_actions",
    "editor_transfer",
    "history_transfer",
    "measure",
    "pointer",
    "clipboard",
    "live",
)


def pack_faces():
    sys.dont_write_bytecode = True
    sys.path.insert(0, os.environ["KERN_TREE"])
    from rune.font.fixture import bank, inter
    from rune.rtl.capture import DIGEST, FACE

    checkout = os.environ.get("P3_RUNE_ROOT")
    if checkout:
        root = Path(checkout)
    else:
        root, = (Path.home() / ".cargo/git/checkouts").glob("rune-*/30b9bd6")
    path = Path(os.environ.get("P3_RUNE_MONO", "/usr/share/fonts/liberation/LiberationMono-Regular.ttf"))
    mono = path.read_bytes()
    if sha256(mono).hexdigest() != "47ed5b5fcfe6b3c9228937b05de9c769f5fa55b777d539af0f65172f0a24c90b":
        sys.exit(f"unexpected mono font {path}")
    faces = [*inter(root), mono]
    if FACE.is_file():
        arabic = FACE.read_bytes()
        if sha256(arabic).hexdigest() == DIGEST:
            faces.append(arabic)
    return bank(faces)


def mixed_sources(rune, libraries):
    # The RTL shaper uses a separate two-face bank. Isolate its mutable
    # OpenType scratch so a query cannot disturb a cached desktop run.
    libraries.extend(f'include "rune/{part}.kn"' for part in (
        "bidi/data", "bidi/rules", "bidi/layout", "rtl/data", "rtl/rules", "rtl/layout",
        "bidi_hit/rules", "bidi_hit/layout", "rtl_wrap/rules", "rtl_wrap/layout",
        "rtl_nav/rules", "rtl_nav/layout",
    ))
    parts = (
        "rtl_nav/storage", "bidi/storage", "rtl/scratch", "bidi_hit/storage", "rtl_wrap/storage",
        "bidi/explicit", "bidi/resolve", "bidi/analyze", "bidi/order",
        "font/sfnt", "font/cmap", "font/features", "font/position", "font/substitute",
        "rtl/script", "rtl/glyph", "rtl/mirror", "rtl/components",
        "bidi_hit/index", "bidi_hit/cursor", "bidi_hit/selection",
        "rtl_wrap/metrics", "rtl_wrap/runs", "rtl_wrap/paragraph", "rtl_nav/motion",
    )
    source = "\n".join((rune/f"{part}.kn").read_text() for part in parts)
    owned = set(re.findall(r"\b(?:buf|words|var|proc) (font_\w+)", source))
    return re.sub(r"\bfont_\w+", lambda match: ("m" if match[0] in owned else "")+match[0], source)


def styles():
    # Match the binary32 multiplications in the Rust typography constants.
    def single(x):
        return unpack("<f", pack("<f", x))[0]

    sizes = (12, 14, 14, 20*single(.49), 14, 13, 12, 14, 14*single(.9), 27, 26)
    bits = " ".join(str(unpack("<I", pack("<f", size))[0]) for size in sizes)
    return f"list text_pixels {{ {bits} }}\n" + "list text_weights { 400 400 500 700 600 400 400 670 400 560 620 }"


def word_fragment(rune, name):
    # Rune resolves nested word imports from rune/. The desktop uses its parent.
    return (rune / "word" / name).read_text().replace('include "word/', 'include "rune/word/')


def source():
    rune = Path(os.environ["KERN_TREE"]) / "rune"
    scan = runpy.run_path(str(HERE.parent / "grapheme_source.py"))["scanner"](rune)
    libraries = [f'include "rune/{part}.kn"' for part in (
        "clipboard/copy", "clipboard/paste", "ime/step", "ime/cursor", "stick/stick", "field/key", "field/move", "line/layout", "line/rules", "greedy/greedy", "virtual/window",
        "visual/rules", "visual/layout",
        "field/word", "word/data", "word/rules", "word/layout",
        "linebreak/data", "linebreak/rules", "linebreak/layout",
        "font/rules", "font/unicode_rules", "font/compositions", "font/layout",
        "grapheme/properties", "grapheme/rules", "field/cluster", "grapheme/layout",
    )]
    # FontSource and FontGlyph are declared by the Unicode driver itself.
    libraries.append((rune / "text/hit_rules.kn").read_text().split("fn hit_upper(")[0].rstrip())
    libraries.extend(line for line in (rune / "font/unicode.kn").read_text().splitlines()
                     if line.startswith("layout Font"))
    libraries.extend(f'include "text/{part}.kn"' for part in
                     ("case", "props/alphabetic", "props/numeric", "props/white_space"))
    # The multiline composer only needs vertical reveal.
    offsets = (rune / "field_scroll/offset.kn").read_text()
    libraries.append(offsets[offsets.index("fn field_reveal("):])
    # The line driver reads a packet header. Our caller already has the sizes.
    storage = (rune / "line/storage.kn").read_text()
    storage = re.sub(r"(?m)^  buf line_header:.*$", "", storage)
    # The desktop keeps greedy's per-line extents. Only project the
    # paragraph flags, without the standalone byte-end driver and buffer.
    paragraph = (rune / "linebreak/paragraph.kn").read_text()
    projection = paragraph[:paragraph.index("  proc lb_wrap(")].rstrip()
    line_atoms = (rune / "linebreak/paragraph_storage.kn").read_text()
    line_atoms = line_atoms[:line_atoms.index("  buf lb_ends:")]
    libraries.append((HERE / "src/preview_poll.kn").read_text())
    libraries.append((HERE / "src/queue_position.kn").read_text())
    libraries.append((HERE / "src/queue_cursor.kn").read_text())
    libraries.append((HERE / "src/send_policy.kn").read_text())
    libraries.append((HERE / "src/send_deadline.kn").read_text())
    body = [(HERE / "src" / f"{name}.kn").read_text() for name in FRAGMENTS]
    imports = [(HERE / "src/rewind_storage.kn").read_text(),
               (HERE / "src/search_storage.kn").read_text(),
               (HERE / "src/ime_storage.kn").read_text(),
               (HERE / "src/preview_storage.kn").read_text(),
               (HERE / "src/editor_storage.kn").read_text(), (HERE / "src/caret_storage.kn").read_text(),
               storage, 'include "rune/font/storage.kn"', 'include "rune/font/unicode_storage.kn"',
               'include "rune/linebreak/storage.kn"', line_atoms,
               "  buf gb_text[2097152];", "  buf gb_stops: GraphemeStops[1];",
               "  buf break_bytes[131072];", "  buf break_flags[131072];", "  words break_size[512];",
               "  buf atom_face[2097153];", "  buf cached_face[131072];",
               'include "rune/visual/storage.kn"',
               word_fragment(rune, "storage.kn"), scan,
               'include "rune/line/solve.kn"']
    imports.extend(f'include "rune/font/{part}.kn"' for part in (
        "sfnt", "cmap", "features", "substitute", "position", "measure", "normalize", "marks", "runs",
    ))
    imports.extend(('include "rune/linebreak/lookup.kn"', 'include "rune/linebreak/scan.kn"', projection))
    imports.extend(f'include "rune/word/{part}.kn"' for part in (
        "lookup", "decode", "select", "dictionary",
    ))
    if (rune / "word/native.kn").is_file():
        imports.append('include "rune/word/native.kn"')
    imports.extend(('include "rune/word/runs.kn"', word_fragment(rune, "motion.kn")))
    # Load the word routines before the reconversion helpers and the
    # editor before the surrounding-text operations that record changes.
    origin, context = (HERE / "src/surrounding.kn").read_text().split("  proc ", 1)
    helpers, actions = context.split("  proc context_refuse()", 1)
    libraries.append(origin)
    imports.append("  proc " + helpers)
    body.insert(FRAGMENTS.index("ime")+1, "  proc context_refuse()" + actions)
    # Kern rejects the vl_prepare parameter named like our global atoms buffer.
    imports.append(re.sub(r"\batoms\b", "vl_atom_count", (rune/"visual/prepare.kn").read_text()))
    imports.extend(f'include "rune/visual/{part}.kn"' for part in ("geometry", "move", "strict"))
    # The prompt uses scalar hits. Link spans belong to the Markdown renderer.
    imports.append((rune / "text/hit.kn").read_text().split("  proc text_span(")[0])
    mixed = mixed_sources(rune, libraries)
    cut = mixed.index("  proc ")
    body[0] += (HERE / "src/binding_storage.kn").read_text()
    body[0] += mixed[:cut]
    imports.append(mixed[cut:])
    limits = HERE.parent / "limits"
    libraries.append((limits / "records.kn").read_text())
    body[0] += (limits / "storage.kn").read_text()
    body.insert(FRAGMENTS.index("limits"), (limits / "pools.kn").read_text())
    body[1:1] = imports
    return "\n".join((*libraries, styles(), "task {", *body, "}", ""))


def main():
    kern = os.environ.get("KERN")
    if not kern:
        sys.exit("build.py: source ../env.sh first")
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--out", type=Path, default=HERE / "build")
    out = parser.parse_args().out.absolute()
    out.mkdir(parents=True, exist_ok=True)
    names = sorted(p.name.removesuffix(".boxes.kn") for p in (HERE / "reference").glob("*.boxes.kn"))
    if "split-black" not in names or any(not re.fullmatch("[a-z0-9-]+", n) for n in names):
        raise ValueError("Invalid desktop sample names.")
    launch = out / "launch.kn"
    launch.write_text((HERE / "launch.kn").read_text().replace("SCENE_NAMES", " ".join(names)))
    subprocess.run([kern, "build", launch, "--io", "--opt", "--include", HERE, "-o", out / "launch"],
                   check=True, timeout=30)
    subprocess.run([kern, "build", HERE / "keyboard.kn", "--io", "-o", out / "keyboard"],
                   check=True, timeout=30)
    path = out / "desktop.kn"
    path.with_suffix(".faces").write_bytes(pack_faces())
    path.write_text(source())
    subprocess.run([kern, "build", HERE / "outbox.kn", "--io", "--opt", "--include", HERE,
                    "-o", out / "outbox"], check=True, timeout=30)
    subprocess.run([kern, "build", HERE / "limits_page.kn", "--io", "--opt",
                    "-o", out / "limits-page"], check=True, timeout=30)
    subprocess.run([kern, "build", HERE / "transfer.kn", "--io", "-o", out / "transfer"],
                   check=True, timeout=30)
    done = subprocess.run([kern, "build", str(path), "--io", "--include", os.environ["KERN_TREE"],
                           "-o", str(out / "desktop")], timeout=300)
    sys.exit(done.returncode)


if __name__ == "__main__":
    main()
