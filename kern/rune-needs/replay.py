"""Compare the shared layout tasks to Rune and the Rust desktop's frozen boxes."""
import argparse
from hashlib import sha256
import json
import os
from pathlib import Path
from struct import iter_unpack
import subprocess
import sys
import tomllib
from tempfile import TemporaryDirectory

from desktop.compare import milli, rune_boxes
from fonts import MONO, check_fonts
from rune.grapheme.cases import verify_rust as verify_graphemes
from rune.harness import ROOT, TARGETS
from rune.line.cases import encode, rows
from rune.line.test_line import DIGEST, source
from rune.linebreak.cases import verify_rust as verify_lines
from rune.rtl.capture import FACE as RTL_FACE
from rune.word.generate import ICU
from rune.word.lexicon import lexicon

HERE = Path(__file__).resolve().parent
RUNE = ROOT / "rune"
PIN = "30b9bd61eef04f10d510a97c65446ed38aa895b8"
PANES = HERE / "reference/panes.kn"


def output(*cmd, data=b""):
    return subprocess.run(cmd, input=data, capture_output=True, check=True, timeout=60).stdout


def pane_rows():
    # grid.rs multiplies the share by 100. The limits below are synthetic.
    for width in (240, 680, 1154, 1420):
        for shares in ((25, 50, 25), (10, 20, 30, 40), (1, 99)):
            items = [(160*64, 80*64, (300 if i == 0 else 1200)*64, share*1024, 1024, 0, 0)
                     for i, share in enumerate(shares)]
            yield encode(width*64, 6*64, items)


def frozen_panes(binary):
    lines = ["table panes {", "  sample child extent_bits origin_bits"]
    for case, data in enumerate(pane_rows()):
        for i, (width, x) in enumerate(iter_unpack("<II", output(binary, data=data))):
            lines.append(f"  {case} {i} {width} {x}")
    return "\n".join([*lines, "}", ""])


def scene_rows(scene):
    reference = HERE.parent / "desktop/reference"
    boxes, _ = rune_boxes(reference / f"{scene}.boxes.kn")
    state = (reference / f"{scene}.kn").read_text().split("table window {")[1]
    width, _, rail, _, sidebar = map(int, state.splitlines()[2].split()[:5])
    def fixed(w):
        return (w, 0, -1, 0, 0, 0, 0)

    fill = (0, 0, -1, 1024, 1024, 0, 0)
    show = sidebar and width >= 900000
    children = [("workspace/main", fill)]
    if show:
        children.insert(0, ("workspace/project-sidebar", fixed(rail*64//1000)))
    yield boxes, 0, width*64//1000, 0, children
    if show:
        base = "workspace/project-sidebar/rail/"
        title = base + "rail-title/"
        actions = base + "#2/"
        brand = sum(round(36*w*64/146) for w in (176, 183))
        button = fixed(32*64)
        inner = rail*64//1000 - (5+24)*64
        yield boxes, 18, inner-12*64, 9, [
            (title+"#0", fixed(brand)), (title+"#1", fill), (title+"sidebar", button)]
        yield boxes, 12, inner, 4, [
            (actions+"new", fill), (actions+"prompts", button), (actions+"models", button)]


def desktop(command):
    count = 0
    for scene in ("chat-black", "chat-light", "compact-black"):
        for boxes, origin, width, gap, children in scene_rows(scene):
            raw = encode(width, gap*64, [child for _, child in children])
            result = subprocess.run(command, input=raw, capture_output=True, check=True, timeout=5)
            assert not result.stderr
            for (path, _), (w, x) in zip(children, iter_unpack("<ff", result.stdout), strict=True):
                _, left, _, size, _ = boxes[path]
                actual = milli(round((origin+x)*64)), milli(round(w*64))
                if actual != (left, size):
                    raise AssertionError((scene, path, actual, (left, size)))
                count += 1
    return count


def cross_compiler():
    for name in ("slop-cross", "kern-cross"):
        path = ROOT/name
        if path.is_file() and os.access(path, os.X_OK):
            return path
    raise SystemExit(f"Build slop-cross or kern-cross in {ROOT}")


def check_desktop(folder):
    src = folder / "desktop_line.kn"
    src.write_text(source())
    for fixture in (PANES, RUNE/"greedy/reference.kn", RUNE/"virtual/reference.kn"):
        output(cross_compiler(), "check", fixture)
    expected = [tuple(map(int, line.split()[2:])) for line in PANES.read_text().splitlines()[2:-1]]
    assert len(expected) == 36
    data = b"".join(pane_rows())
    for arch, runner in TARGETS:
        binary = folder / arch
        subprocess.run([cross_compiler(), "build", src, "--target", arch, "--io",
                        "-o", binary], check=True, timeout=30)
        actual = output(*runner, binary, data=data)
        assert list(iter_unpack("<II", actual)) == expected
        count = desktop([*runner, binary])
        assert count == 17
        print(arch, count, "desktop boxes and", len(expected), "pane boxes", flush=True)


def desktop_libraries():
    # Only Cargo knows which hashes belong to this build in a reused target.
    if deps := os.environ.get("P3_DESKTOP_DEPS"):
        return list(Path(deps).glob("lib*.rlib"))
    result = subprocess.run(
        ["cargo", "test", "--locked", "--offline", "-p", "omarchycode-desktop",
         "--no-run", "--message-format=json-render-diagnostics"],
        cwd=HERE.parents[1], stdout=subprocess.PIPE, check=True)
    records = (json.loads(line) for line in result.stdout.splitlines())
    return [Path(name) for record in records if record["reason"] == "compiler-artifact"
            for name in record["filenames"] if name.endswith(".rlib")]


def check_words(folder, probe, artifacts):
    """Use the same ICU library and corpus as the desktop word capture."""
    command = [sys.executable, "-B", RUNE/"word/test_word.py"]
    if probe:
        word = probe("word", ["rune_edit"])
        properties = probe("word_data", ["icu_segmenter"], RUNE/"word/properties.rs")
        assert sha256(output(properties)).hexdigest() == ICU
        dictionary = probe("dictionary", ["icu_segmenter", "icu_provider"],
                           RUNE/"word/dictionary.rs")
        words = folder/"lexicon"
        words.write_bytes(lexicon(dictionary))
        lib, = [path for path in artifacts if path.name.startswith("libicu_segmenter-")]
        depinfo = lib.with_name(lib.stem[3:]+".d")
        source = depinfo.read_text().split(": ",1)[1].split(" ",1)[0]
        corpus = Path(source).parents[1]/"tests/testdata"
        command.extend(["--rust18",word,"--lexicon",words,"--corpus",corpus])
    subprocess.run(command, cwd=ROOT, check=True)


def verify_rust(folder, checkout):
    artifacts = desktop_libraries()

    def probe(area, names, src=None):
        flags = []
        directories = set()
        for name in names:
            libraries = [lib for lib in artifacts if lib.name.startswith(f"lib{name}-")]
            if len(libraries) != 1:
                raise ValueError(f"expected one {name} build, got {len(libraries)}")
            lib, = libraries
            directories.add(lib.parent)
            depinfo = lib.with_name(lib.stem[3:] + ".d")
            if name == "parley_engine" and str(checkout/"vendor/parley_engine") not in depinfo.read_text():
                raise ValueError(f"wrong Parley engine build in {depinfo}")
            if name == "icu_properties" and "/icu_properties-2.4.0/" not in depinfo.read_text():
                raise ValueError(f"wrong bracket properties in {depinfo}")
            if name == "unicode_segmentation" and "/unicode-segmentation-1.14.0/" not in depinfo.read_text():
                raise ValueError(f"wrong grapheme rules in {depinfo}")
            if name == "icu_segmenter" and "/icu_segmenter-2.4.0/" not in depinfo.read_text():
                raise ValueError(f"wrong line segmenter build in {depinfo}")
            if name.startswith("rune_") and str(checkout/"crates") not in depinfo.read_text():
                raise ValueError(f"wrong Rune build in {depinfo}")
            if name == "taffy" and "/taffy-0.15.1/" not in depinfo.read_text():
                raise ValueError(f"wrong Taffy build in {depinfo}")
            flags.extend(["--extern", f"{name}={lib}"])
        for directory in sorted(directories):
            flags.extend(["-L", f"dependency={directory}"])
        exe = folder / area
        subprocess.run(["rustc", "+stable", "--edition=2024",
                        *flags, src or RUNE/area/"oracle.rs", "-o", exe],
                       env=dict(os.environ, RUNE_ASSETS=str(checkout/"crates/rune/assets"),
                                RUNE_RTL_FACE=str(RTL_FACE.resolve()),
                                RUNE_MONO=str(MONO.resolve())), check=True, timeout=90)
        return exe

    check_words(folder, probe, artifacts)
    probe("bidi", ["rune_text", "rune_core", "parley_engine", "icu_properties",
                   "unicode_segmentation"])
    probe("bidi_hit", ["rune_text", "rune_core", "parley"])
    probe("rtl", ["rune_text", "rune_core", "icu_properties"])
    probe("visual", ["rune_edit", "rune_core", "rune_text", "parley"])
    line = probe("line", ["rune_taffy", "taffy"])
    assert frozen_panes(line) == PANES.read_text()
    assert sha256(output(line, data=b"".join(encode(*r) for r in rows()))).hexdigest() == DIGEST
    greedy = probe("greedy", ["rune_text", "rune_core", "parley"])
    fresh = output(sys.executable, RUNE/"greedy/freeze.py", data=output(greedy))
    assert fresh == (RUNE/"greedy/reference.kn").read_bytes()
    lines = probe("linebreak", ["rune_text", "rune_core", "parley", "parley_engine", "icu_segmenter"])
    verify_lines(lines)
    print("Line data, 122867 soft flags and 1044 wrapped layouts match", flush=True)
    for area in ("field_scroll", "virtual"):
        fresh = output(sys.executable, RUNE/area/"capture.py", checkout)
        assert fresh == (RUNE/area/"reference.kn").read_bytes()
    edit = probe("grapheme", ["rune_edit", "rune_text"])
    verify_graphemes(edit, 18)
    print("Unicode 18 caret, editing and pictograph references match", flush=True)
    font = probe("font", ["rune_text", "rune_core", "parley"])
    assert output(font) == (RUNE/"font/reference.kn").read_bytes()
    unicode_font = probe("unicode_font", ["rune_text", "rune_core", "parley"],
                         RUNE/"font/unicode_oracle.rs")
    assert output(unicode_font) == (RUNE/"font/unicode_reference.kn").read_bytes()
    desktop = probe("desktop_fonts", ["rune_text", "rune_core"], HERE/"desktop_fonts.rs")
    live = subprocess.run([desktop], stdout=subprocess.PIPE, check=True, timeout=180).stdout
    assert len(live) == 108900*4
    print("Rust references match", PIN, flush=True)
    return live


def check_hard(folder, checkout):
    # Rune receives the original UTF-8. Only Kern needs the hard-break flag.
    result = subprocess.run(
        [sys.executable, "-B", "-m", "rune.rtl_nav.test_hard",
         "--rust18", folder/"bidi_hit", folder/"visual"],
        cwd=ROOT, check=True, env=dict(os.environ, RUNE_ROOT=str(checkout)),
        stdout=subprocess.PIPE, text=True)
    print(result.stdout, end="", flush=True)
    # Older runners ignore arguments and can pass on frozen records alone.
    if not any(line.startswith("18 live ") for line in result.stdout.splitlines()):
        raise RuntimeError("Hard breaks need live profile 18 support from Kern becc818 or later")


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--rust", action="store_true")
    parser.add_argument("--rtl-stress", action="store_true",
                        help="compare additional wrapped fields, punctuation and key sequences with the desktop Rust pin")
    args = parser.parse_args()
    if args.rtl_stress and not args.rust:
        parser.error("--rtl-stress requires --rust for fresh Rune layouts")
    if not __debug__:
        raise SystemExit("checks require Python assertions")
    packages = tomllib.loads((HERE.parents[1]/"Cargo.lock").read_text())["package"]
    rune, = [pkg for pkg in packages if pkg["name"] == "rune"]
    if not rune["source"].endswith("#" + PIN):
        raise SystemExit("check the desktop Rune revision")
    versions = {(p["name"], p["version"]) for p in packages
                if p["name"] in {"unicode-segmentation", "icu_properties"}}
    if versions != {("unicode-segmentation", "1.14.0"), ("icu_properties", "2.4.0")}:
        raise SystemExit("recheck the desktop grapheme and pictograph data")
    segments = {(p["name"], p["version"]) for p in packages
                if p["name"] in {"icu_segmenter", "icu_segmenter_data"}}
    if segments != {("icu_segmenter", "2.4.0"), ("icu_segmenter_data", "2.4.0")}:
        raise SystemExit("recheck the desktop line segmentation data")
    checkout, = (Path.home()/".cargo/git/checkouts").glob(f"rune-*/{PIN[:7]}")
    if output("git", "-C", checkout, "rev-parse", "HEAD").decode().strip() != PIN:
        raise ValueError("wrong Rune checkout")
    inventory = output(sys.executable, "-B", HERE/"survey.py", checkout)
    if inventory != (HERE/"usage.txt").read_bytes():
        raise SystemExit("Desktop Rune inventory changed. Review the output of "
                         f"python3 -B {HERE/'survey.py'} {checkout} against {HERE/'usage.txt'}.")
    with TemporaryDirectory() as tmp:
        folder = Path(tmp)
        live = verify_rust(folder, checkout) if args.rust else None
        if not args.rust:
            check_words(folder, None, ())
        bidi = [sys.executable, "-B", RUNE/"bidi/test_bidi.py"]
        if args.rust:
            bidi.extend(["--rust18", folder/"bidi"])
        subprocess.run(bidi, cwd=ROOT, check=True)
        hits = [sys.executable, "-B", RUNE/"bidi_hit/test_hit.py"]
        if args.rust:
            hits.extend(["--rust18", folder/"bidi_hit"])
        subprocess.run(hits, cwd=ROOT, check=True)
        rtl = [sys.executable, "-B", RUNE/"rtl/test_rtl.py"]
        if args.rust:
            rtl.extend(["--rust18", folder/"rtl"])
        subprocess.run(rtl, cwd=ROOT, check=True,
                       env=dict(os.environ, RUNE_ROOT=str(checkout)))
        accents = [sys.executable, "-B", "-m", "rune.rtl_nav.test_accents"]
        if args.rust:
            accents.extend(["--rust18", folder/"bidi_hit", folder/"visual"])
        if args.rtl_stress:
            accents.append("--pairs")
        subprocess.run(accents, cwd=ROOT, check=True,
                       env=dict(os.environ, RUNE_ROOT=str(checkout)))
        wrapped = [sys.executable, "-B", RUNE/"rtl_wrap/test_wrap.py"]
        if args.rust:
            wrapped.extend(["--rust18", folder/"bidi_hit"])
        if args.rtl_stress:
            wrapped.append("--stress")
        subprocess.run(wrapped, cwd=ROOT, check=True,
                       env=dict(os.environ, RUNE_ROOT=str(checkout)))
        mixed = [sys.executable, "-B", RUNE/"rtl_nav/test_nav.py"]
        if args.rust:
            mixed.extend(["--rust18", folder/"visual"])
        if args.rtl_stress:
            mixed.append("--stress")
        subprocess.run(mixed, cwd=ROOT, check=True,
                       env=dict(os.environ, RUNE_ROOT=str(checkout)))
        if args.rtl_stress:
            check_hard(folder, checkout)
        navigation = [sys.executable, "-B", RUNE/"visual/test_visual.py"]
        if args.rust:
            navigation.extend(["--rust18", folder/"visual"])
        subprocess.run(navigation, cwd=ROOT, check=True,
                       env=dict(os.environ, RUNE_ROOT=str(checkout)))
        for test in ("line/test_line", "greedy/test_greedy", "field_scroll/test_offset",
                     "virtual/test_virtual", "grapheme/test_grapheme"):
            subprocess.run([sys.executable, "-B", RUNE/f"{test}.py"], cwd=ROOT, check=True)
        subprocess.run([sys.executable, "-B", RUNE/"linebreak/test_linebreak.py"], cwd=ROOT,
                       env=dict(os.environ, RUNE_ROOT=str(checkout)), check=True)
        output(cross_compiler(), "check", RUNE/"font/reference.kn")
        subprocess.run([sys.executable, "-B", RUNE/"font/test_font.py"], cwd=ROOT,
                       env=dict(os.environ, RUNE_ROOT=str(checkout)), check=True)
        output(cross_compiler(), "check", RUNE/"font/unicode_reference.kn")
        subprocess.run([sys.executable, "-B", RUNE/"font/test_unicode.py"], cwd=ROOT,
                       env=dict(os.environ, RUNE_ROOT=str(checkout)), check=True)
        check_fonts(folder, checkout, live)
        check_desktop(folder)


if __name__ == "__main__":
    main()
