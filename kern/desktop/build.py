"""Compile the desktop task and pack its pinned static faces alongside it."""

import argparse
from hashlib import sha256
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
    "rounding",
    "text",
    "chip_view",
    "mixed",
    "tree",
    "emit",
    "symbol_data",
    "symbols",
    "flex",
    "controls",
    "identity",
    "sidebar",
    "toolbar",
    "citation_map",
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
    "thread_pill",
    "input",
    "ime",
    "surrounding",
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
    "signed",
    "bank",
    "vector_shape",
    "citation_paint",
    "pixels",
    "paint",
    "pointer",
    "link_geometry",
    "clipboard",
    "live",
    "blank_window",
    "private_window",
    "discard_window",
    "project_window",
    "native_frame",
    "queue_window",
    "window_pipe",
    "attachment_window",
    "path_window",
    "project_bind",
    "blank_profile",
    "pane_window",
    "blank_bind",
    "dispatch_window",
    "text_input",
    "project_page",
    "first_workspace",
    "project_controls",
    "reference_window",
    "thread_paste",
    "live_window",
    "citation_window",
    "quota_window",
    "native_window",
    "main",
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


def word_fragment(rune, name):
    # Rune resolves nested word imports from rune/. The desktop uses its parent.
    return (rune / "word" / name).read_text().replace('include "word/', 'include "rune/word/')


def font_sources(rune, cached):
    # The control build keeps the unmodified Rune includes. Bind the caches
    # at three lookup sites only. Context, compaction and rounding stay in Rune.
    bindings = {
        "substitute": ("if font_clusters[at].glyph == 0 { used = 1; }",
                       "if skip_lookup(lookup,font_clusters[at].glyph) == 1 { used = 1; }"),
        "normalize": ("font_lookup(c)", "cached_lookup(c)"),
        "measure": ("font_adjust(gid,font_clusters[i+1].glyph)", "cached_adjust(gid,font_clusters[i+1].glyph)"),
    }
    lookups = ("position", "cache", "substitute") if cached else ("substitute", "position")
    for part in ("sfnt", "cmap", "features", *lookups, "measure", "normalize", "marks", "runs"):
        if part == "cache":
            yield (HERE / "src/font_cache.kn").read_text()
        elif cached and part in bindings:
            before, after = bindings[part]
            code = (rune / "font" / f"{part}.kn").read_text()
            if code.count(before) != 1:
                sys.exit(f"review desktop cache binding in Rune {part}")
            yield code.replace(before, after)
        else:
            yield f'include "rune/font/{part}.kn"'


def source(*, cached=True):
    rune = Path(os.environ["KERN_TREE"]) / "rune"
    scan = runpy.run_path(str(HERE.parent / "grapheme_source.py"))["scanner"](rune)

    libraries = [f'include "rune/{part}.kn"' for part in (
        "highlights/auto_data", "text/hit_rules", "paint/srgb", "markdown/close", "markdown/heading", "markdown/margins", "markdown/task_style", "font/hebrew", "font/naskh", "markdown/table_bar", "markdown/table_window", "markdown/table_mount", "markdown/table_precision", "markdown/table_insets", "markdown/table_presets", "markdown/direction_rules", "markdown/missing_layout", "markdown/inline_layout", "markdown/cell_width", "markdown/punctuation", "markdown/emphasis_layout", "markdown/math_layout", "markdown/autolink_layout", "markdown/list_layout", "clipboard/copy", "clipboard/pill", "clipboard/paste", "ime/step", "ime/cursor", "ime/origin", "stick/stick", "field/key", "field/move", "field/pill", "line/layout", "line/rules", "greedy/greedy", "virtual/window",
        "visual/rules", "visual/layout",
        "field/word", "word/data", "word/rules", "word/layout",
        "linebreak/data", "linebreak/rules", "linebreak/layout",
        "font/rules", "font/unicode_rules", "font/compositions", "font/layout",
        "grapheme/properties", "grapheme/rules", "field/cluster", "grapheme/layout",
    )]
    # Keep the palette threshold in fixed point, distinct from paint's binary32 table.
    libraries.append((HERE / "src/path_escape.kn").read_text())
    libraries.append((rune/"color/srgb8.kn").read_text().replace("srgb_linear", "palette_linear"))
    libraries.append((rune/"markdown/task_midpoints.kn").read_text())
    # FontSource and FontGlyph are declared by the Unicode driver itself.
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
    libraries.append((HERE / "src/markdown_room.kn").read_text())
    body = [(HERE / "src" / f"{name}.kn").read_text() for name in FRAGMENTS]
    imports = ['include "rune/highlights/storage.kn"', 'include "rune/highlights/auto_storage.kn"',
               'include "rune/markdown/storage.kn"', 'include "rune/markdown/inline_storage.kn"',
               'include "rune/markdown/emphasis_storage.kn"', 'include "rune/markdown/autolink_storage.kn"',
               'include "rune/markdown/code_url_storage.kn"', 'include "rune/markdown/fence_storage.kn"',
               'include "rune/markdown/quote_storage.kn"', 'include "rune/markdown/stream_storage.kn"',
               'include "rune/markdown/walk_storage.kn"', 'include "rune/markdown/html_text_storage.kn"',
               'include "rune/markdown/sample_storage.kn"', 'include "rune/markdown/isolate_storage.kn"',
               'include "rune/markdown/table_storage.kn"', 'include "rune/markdown/width_storage.kn"', 'include "rune/markdown/list_storage.kn"', (HERE / "src/list_storage.kn").read_text(),
               (HERE / "src/table_storage.kn").read_text(),
               (HERE / "src/symbol_storage.kn").read_text(),
               'include "rune/svg/storage.kn"', 'include "rune/svg/draw_storage.kn"',
               (HERE / "src/rewind_storage.kn").read_text(),
               (HERE / "src/search_storage.kn").read_text(),
               (HERE / "src/ime_storage.kn").read_text(),
               (HERE / "src/preview_storage.kn").read_text(),
               (HERE / "src/citation_storage.kn").read_text(),
               (HERE / "src/editor_storage.kn").read_text(), (HERE / "src/caret_storage.kn").read_text(),
               storage, 'include "rune/font/storage.kn"', 'include "rune/font/unicode_storage.kn"',
               'include "rune/linebreak/storage.kn"', line_atoms,
               "  buf gb_text[2097152];", "  buf gb_stops: GraphemeStops[1];",
               "  buf break_bytes[131072];", "  buf break_flags[131072];", "  words break_size[512];",
               "  buf atom_face[2097153];", "  buf cached_face[131072];",
               'include "rune/visual/storage.kn"',
               word_fragment(rune, "storage.kn"), scan,
               'include "rune/ime/window.kn"', 'include "rune/ime/clauses.kn"',
               'include "rune/line/solve.kn"']
    if cached:
        imports.insert(0, (HERE / "src/font_cache_storage.kn").read_text())
    imports.extend(font_sources(rune, cached))
    imports.extend(('include "rune/linebreak/lookup.kn"', 'include "rune/linebreak/scan.kn"', projection))
    imports.extend(f'include "rune/word/{part}.kn"' for part in (
        "lookup", "decode", "select", "dictionary",
    ))
    if (rune / "word/native.kn").is_file():
        imports.append('include "rune/word/native.kn"')
    imports.extend(('include "rune/word/runs.kn"', word_fragment(rune, "motion.kn")))
    imports.append('include "rune/ime/reconvert.kn"')
    # Kern rejects the vl_prepare parameter named like our global atoms buffer.
    imports.append(re.sub(r"\batoms\b", "vl_atom_count", (rune/"visual/prepare.kn").read_text()))
    imports.extend(f'include "rune/visual/{part}.kn"' for part in ("geometry", "move", "strict"))
    mixed = mixed_sources(rune, libraries)
    cut = mixed.index("  proc ")
    body[0] += (HERE / "src/pixel_storage.kn").read_text()
    # The window runs the same save transitions locally while the session
    # process owns the exclusive lock, validation and atomic publication.
    session = (HERE.parent / "recovery/session.kn").read_text()
    timer = session[session.index("  proc delay("):session.index("  proc autosave()")]
    imports.append(re.sub(r"\b(header|response|delay|wait_time)\b", r"psave_\1", timer))
    body[0] += mixed[:cut]
    kb = (rune / "wayland/keyboard.kn").read_text()
    split = kb.index("  proc ")
    body[0] += kb[:split]
    body[0] += (rune / "wayland/text_storage.kn").read_text()

    imports.extend((kb[split:], 'include "rune/wayland/client.kn"', 'include "rune/wayland/receive.kn"', 'include "rune/wayland/publish.kn"', 'include "rune/wayland/shm.kn"'))
    imports.append('include "rune/wayland/text_input.kn"')
    imports.append(mixed[cut:])
    imports.append('include "rune/text/hit.kn"')
    imports.extend(f'include "rune/color/{part}.kn"' for part in ("contrast", "legible", "multi"))
    body[0] += (rune/"color/multi_storage.kn").read_text()
    body[0] += (rune/"color/legible_storage.kn").read_text()
    imports.extend(f'include "rune/markdown/{part}.kn"' for part in ("run", "display", "blocks", "html_tag", "html", "html_text", "lists", "tables", "sample", "quotes", "rows", "document", "stream", "inline", "entities", "entity", "folds", "references", "fence", "diff", "inline_html", "links", "reference_document", "table_open", "table_estimate", "widths", "prose", "table_fade", "table_rules", "table_hover", "emphasis", "math", "autolink", "code_url", "direction", "isolate"))
    imports.extend(f'include "rune/svg/{part}.kn"' for part in ("number", "path", "angles", "arc", "draw"))
    imports.extend(f'include "rune/highlights/{part}.kn"' for part in (
        "lexer", "ranges", "auto_lookup", "auto_words", "auto_scan", "auto_quotes", "auto"))
    limits = HERE.parent / "limits"
    libraries.append((limits / "records.kn").read_text())
    body[0] += (HERE / "src/binding_storage.kn").read_text()
    body[0] += (limits / "storage.kn").read_text()
    body.insert(FRAGMENTS.index("limits"), (limits / "pools.kn").read_text())
    # Share the bounded thread URL parser with the terminal and core tests.
    core = (HERE.parent / "core/core.kn").read_text()
    def fragment(begin, end):
        start = core.index(begin)
        return core[start:core.index(end, start)]
    names = "inp pre lstart lend lhex lid llab llabend nlinks athex atid labs labe digit joins link_at labelled remember consider link_find"
    def isolate(text):
        return re.sub(r"\b(" + "|".join(names.split()) + r")\b", r"chip_\1", text)
    body[0] += isolate(fragment("  words lstart[64];", "  # Text helpers."))
    parser = fragment("  proc digit(", "  # pull_label:") + fragment("  proc joins(", "  proc emit_link(")
    parser += fragment("  proc labelled(", "    var j=0;") + "    return 0;\n  }\n"
    imports.append(isolate(parser))
    # The desktop needs the transaction writer and the marked label reader.
    # Omit the optional inspection and platform-specific cleanup procedures.
    live = (rune / "a11y/announcement.kn").read_text()
    labels = (rune / "a11y/labels.kn").read_text()
    for name in ("al_mark", "al_clean", "al_strip", "al_request", "al_last"):
        start = labels.index(f"  proc {name}(")
        labels = labels[:start] + labels[labels.index("\n  }", start)+4:]
    imports[0:0] = ['include "rune/a11y/announcement_storage.kn"',
                    'include "rune/a11y/label_storage.kn"']
    imports.extend((live, labels))
    # The same block operation and tree as the release digest. A live
    # preview can contain 2 MiB and saved history can be larger.
    digest=(HERE.parent / "send/digest.kn").read_text().split("  proc send_digest(",1)[0]
    digest=digest.replace("  buf b3_digits[16];","").replace("b3_tree[4128]","b3_tree[1048576]")
    digest=re.sub(r"\bnodes\b","b3_nodes",digest.replace("b3_state,arena,","b3_state,ar,"))
    for part in (digest,(HERE/"src/citation_locate.kn").read_text()):
        fields,procs=part.split("  proc ",1)
        body[0]+=fields
        imports.append("  proc "+procs)
    body[1:1] = imports
    return "\n".join((*libraries, (HERE / "src/typography.kn").read_text(), "task {", *body, "}", ""))


def artwork_source():
    source = (HERE / "artwork.kn").read_text()
    for name in ("symbol_data", "bank", "signed", "vector_shape", "rounding", "card_plan", "text_plan", "vector_plan", "device_plan", "rounded"):
        source = source.replace(f'include "src/{name}.kn"', (HERE / "src" / f"{name}.kn").read_text())
    return source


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
    subprocess.run([kern, "build", HERE.parent / "recovery/session.kn", "--io", "--files",
                    "--include", os.environ["KERN_TREE"], "-o", out / "session"], check=True, timeout=30)
    subprocess.run([sys.executable, "-B", HERE.parent / "projects/build.py", out / "projects"], check=True, timeout=60)
    subprocess.run([HERE.parent/"watch/build.sh", out], env={**os.environ, "SLOP": kern},
                   check=True, timeout=120)
    for script, name in ((HERE.parent/"send/build.py", "durable"), (HERE/"send_build.py", "send")):
        subprocess.run([sys.executable, "-B", script, out/name], check=True, timeout=60)
    subprocess.run([kern, "build", HERE.parent/"terminal/loopback.kn", "--io", "-o", out/"local-echo"],
                   check=True, timeout=30)
    subprocess.run([kern, "build", Path(os.environ["KERN_TREE"]) / "rune/file_dialog/open.kn",
                    "--io", "--spawn", "--include", os.environ["KERN_TREE"], "-o", out / "open-files"],
                   check=True, timeout=30)
    launch = out / "launch.kn"
    launch.write_text((HERE / "launch.kn").read_text().replace("SCENE_NAMES", " ".join(names)))
    subprocess.run([kern, "build", launch, "--io", "--opt", "--include", HERE, "-o", out / "launch"],
                   check=True, timeout=30)
    subprocess.run([kern, "build", HERE / "diagnose.kn", "--io", "--spawn", "-o", out / "diagnose"],
                   check=True, timeout=30)
    subprocess.run([kern, "build", HERE / "wayland.kn", "--io", "--spawn", "--opt",
                    "--include", os.environ["KERN_TREE"], "-o", out / "wayland"], check=True, timeout=30)
    symbols = Path(os.environ["KERN_TREE"]) / "rune/wayland/keysyms.py"
    (out / "wayland.keys").write_bytes(runpy.run_path(str(symbols))["bank"]())
    subprocess.run([sys.executable, "-B", HERE.parent / "accounts/build.py", out / "accounts"],
                   check=True, timeout=100)
    limits = HERE.parent / "limits"
    subprocess.run([kern, "build", limits / "live.kn", "--io", "--spawn", "--include", limits,
                    "-o", out / "limits-live"], check=True, timeout=60)
    subprocess.run([sys.executable, "-B", HERE / "limits_host_build.py", out / "limits-host"],
                   check=True, timeout=90)
    path = out / "desktop.kn"
    subprocess.run([kern, "build", HERE / "keyboard.kn", "--io", "-o", out / "keyboard"],
                   check=True, timeout=30)
    subprocess.run([kern, "build", HERE / "outbox.kn", "--io", "--opt", "--include", HERE,
                    "-o", out / "outbox"], check=True, timeout=30)
    subprocess.run([kern, "build", HERE / "limits_batch.kn", "--io", "--spawn",
                    "-o", out / "limits-batch"], check=True, timeout=30)
    subprocess.run([kern, "build", HERE / "limits_page.kn", "--io", "--opt",
                    "-o", out / "limits-page"], check=True, timeout=30)
    subprocess.run([kern, "build", HERE / "transfer.kn", "--io", "-o", out / "transfer"],
                   check=True, timeout=30)
    compiler = out / "artwork"
    compiler.with_suffix(".kn").write_text(artwork_source())
    subprocess.run([kern, "build", compiler.with_suffix(".kn"), "--io", "--include", os.environ["KERN_TREE"],
                    "-o", compiler], check=True, timeout=30)
    bank = subprocess.check_output([compiler], cwd=HERE.parents[1], timeout=30)
    path.with_suffix(".art").write_bytes(bank)
    masks = subprocess.check_output([compiler, "controls"], timeout=30)
    path.with_suffix(".strokes").write_bytes(masks)
    license_file = Path(os.environ["KERN_TREE"]) / "rune/svg/LICENSE.tiny-skia"
    (out / license_file.name).write_bytes(license_file.read_bytes())
    (out / "LICENSE.rune").write_bytes((Path(os.environ["KERN_TREE"]) / "rune/LICENSE").read_bytes())
    faces = pack_faces()
    path.with_suffix(".faces").write_bytes(faces)
    atlas = Path(os.environ["KERN_TREE"]) / "rune/atlas/glyph_bank.py"
    bank = runpy.run_path(str(atlas))["glyph_bank"](faces)
    extend = runpy.run_path(str(HERE / "emoji_bank.py"))["extend"]
    path.with_suffix(".glyphs").write_bytes(extend(bank, out))
    path.with_suffix(".keys").write_bytes((out / "wayland.keys").read_bytes())
    highlights = Path(os.environ["KERN_TREE"]) / "rune/highlights"
    path.with_suffix(".lex").write_bytes((highlights / "lexer.bin").read_bytes())
    (out / "LICENSE.highlights").write_bytes((highlights / "LICENSE.md").read_bytes())
    path.with_suffix(".workspace").write_bytes((HERE / "workspace.kn").read_bytes())
    path.with_suffix(".scene").write_bytes((HERE / "reference/split-black.kn").read_bytes())
    path.write_text(source())
    done = subprocess.run([kern, "build", str(path), "--io", "--spawn", "--opt", "--include", os.environ["KERN_TREE"],
                           "-o", str(out / "desktop")], timeout=300)
    sys.exit(done.returncode)


if __name__ == "__main__":
    main()
