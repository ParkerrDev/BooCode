"""Freeze the desktop Rune pin's actual TextEdit and TextFlow transitions."""
import json
import os
from pathlib import Path
from struct import iter_unpack, pack, unpack_from
import subprocess
import sys
from tempfile import TemporaryDirectory

HERE = Path(__file__).resolve().parent
TREE = Path(os.environ["KERN_TREE"])
sys.path[:0] = [str(HERE.parent/"rune-needs"), str(HERE.parent), str(TREE)]
from replay import desktop_libraries, PIN
from rune.visual.cases import SEQUENCES

# A split prompt is Inter Regular 14 at scale one with 22 point lines.
WIDTH = 780
SAMPLES = (
    ("", 0),
    ("wide thin\nx\nwide thin", 8),
    ("A\n\nB\n", 2),
    ("zero\r\none\rtwo\u2028three\u2029", 7),
    ("A\u0308BCD\ne\u0301 e\u0301\nf", 3),
    ("東京漢字\n世界\nΩμέγα\nПривет", 9),
    ("  one   \n  two  \n   ", 8),
    ("ii\nW\niiiii\n\nWW", 5),
    ("AV office affine " * 20, 0),
    ("abcdefgh" * 58, 105),
    ("middle words and a space " * 21, 218),
    ("漢字、" * 144, 252),
    ("iiiWWW" * 48 + "\ni\n" + "iiiWWW" * 36, 42),
)


def probe(folder):
    # Keep the shared oracle unchanged on disk. Only the desktop style differs.
    source = (TREE/"rune/visual/oracle.rs").read_text()
    # The RTL-capable oracle takes its size from the request in mixed
    # mode. The ordinary capture uses its fixed default, as before.
    style = "TextStyle::new(f32::from(pixels), 400.0)"
    if style in source:
        default = "let mut pixels = 16;"
        assert source.count(default) == 1 and source.count(style) == 1
        source = source.replace(default, "let mut pixels = 14;").replace(style, style + ".lh(22.0)")
    else:
        style = "TextStyle::new(16.0, 400.0)"
        assert source.count(style) == 1
        source = source.replace(style, "TextStyle::new(14.0, 400.0).lh(22.0)")
    file = folder/"capture.rs"
    file.write_text(source)
    return compile_probe(file, folder/"capture", desktop_libraries())


def compile_probe(file, exe, libraries):
    flags = []
    for name in ("rune_edit", "rune_core", "rune_text", "parley"):
        lib, = [path for path in libraries if path.name.startswith(f"lib{name}-")]
        depinfo = lib.with_name(lib.stem[3:]+".d").read_text()
        assert (PIN[:7] if name.startswith("rune_") else "parley-0.12.0") in depinfo
        flags.extend(["--extern", f"{name}={lib}", "-L", f"dependency={lib.parent}"])
    subprocess.run(["rustc", "+stable", "--edition=2024", *flags, file, "-o", exe],
                   check=True, timeout=90)
    return exe


def traces(text, start):
    for seq in SEQUENCES:
        yield start, start, 0, seq
    size = len(text.encode())
    for a, b in ((0, size), (size, 0)):
        yield a, b, 0, ((2, 1), (3, 1), (4, 1), (5, 0), (3, 0))
    yield 0, 0, 0, ((5, 0), (4, 0), (3, 0), (3, 0), (2, 1), (2, 1), (2, 1))

    # Byte 99 is shared by the first two lines. Hit the preceding
    # trailing edge with both a caret and a reversed selection.
    if text == "abcdefgh" * 58:
        for anchor in (99, 105):
            for key in (2, 3, 4, 5):
                yield anchor, 99, 1, ((key, 1), (3, 1), (2, 0), (5, 0))


def capture(exe):
    request = bytearray(pack("<i", len(SAMPLES)))
    for text, start in SAMPLES:
        data = text.encode()
        cases = list(traces(text, start))
        request.extend(pack("<4i", len(data), WIDTH, 1, len(cases)) + data)
        for a, b, side, seq in cases:
            request.extend(pack("<4i", a, b, side, len(seq)))
            for key, mods in seq:
                request.extend(pack("<ii", key, mods))
    raw = subprocess.check_output([exe], input=request, timeout=30)
    p = 0
    yield "table navigation {"
    yield "  text anchor focus side actions snapshots"
    for text, start in SAMPLES:
        count, = unpack_from("<i", raw, p)
        assert 1 <= count <= 4097
        p += 4 + 8*count
        while unpack_from("<i", raw, p)[0]:
            p += 8
        p += 4
        for a, b, side, seq in traces(text, start):
            end = p + 48*len(seq)
            actions = " ".join(f"{key} {mods}" for key, mods in seq)
            snaps = " ".join(str(v) for v, in iter_unpack("<i", raw[p:end]))
            yield f'  {json.dumps(text, ensure_ascii=False)} {a} {b} {side} "{actions}" "{snaps}"'
            p = end
    assert p == len(raw)
    yield "}"


if __name__ == "__main__":
    with TemporaryDirectory(dir=os.environ.get("TMPDIR", "/var/tmp")) as folder:
        print("\n".join(capture(probe(Path(folder)))))
