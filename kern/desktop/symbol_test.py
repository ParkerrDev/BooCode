"""Compare native control paths with P3 artwork, without opening a window."""
from hashlib import sha256
from io import BytesIO
import os
from pathlib import Path
import re
from struct import iter_unpack, pack
from subprocess import run
from tempfile import TemporaryDirectory
from types import SimpleNamespace
from zlib import decompress

import cairo

from host import HERE, connect, control_path
from paint import control, control_mask, rgb
from artwork_reference import SIDES
from artwork_test import read_strokes, stroke_bank, trace
import gi
gi.require_version("Rsvg", "2.0")
from gi.repository import Rsvg

SOURCE = (HERE.parents[1] / "desktop/src/controls.rs").read_text()
ART = dict(re.findall(r'^    (\w+), "[^"]+", "([^"]+)";', SOURCE, re.M))
KEYS = """ArrowRight queue-next
Up queue-up|turn-previous
Down queue-down|fold|scroll-end|turn-next|pane-1/providers
Edit queue-edit|edit-draft|manage|edit
UndoEdit queue-withdraw
Prompt draft
Trash remove-draft
Sidebar sidebar
Search find|find-in-thread
New new|new-bar
Catalog prompts
Models models|model
Actions actions
Organize organize
Add project
More thread-more
Settings settings|settings-bar
People providers|delegate
Pull upstream|github
Reports inbox
Keyboard help
Branch tree|fork
Git changes|start-Review changes
Refresh reload
Split split|split-full
Panel inspector
Expand maximize
X close
Copy copy
Reply reply
Clip attach
Folder path|bring-history|start-Explore project
SaveFile save-draft
Send send
Devices pair-device
Flask start-Run tests
Chevron account-custom"""
HEADER = """
task {
  buf ar[256];
  buf out[65536];
  words art_s[2];
  words art_n[2];
  words np[2];
  words nkey_s[2];
  words nkey_n[2];
  var op;
"""
DRIVER = """
  proc tab() { out[op] = 9; op = op + 1; return 0; }
  proc flush() { write(1, out, 0, op); op = 0; return 0; }
"""
MAIN = """
  proc main() {
    let request_ = arg(1, ar);
    if is(ar, request_, "all") {
      var id = 1;
      while id < len(symbol_sent) {
        let n = symbol_data(id);
        svg_used = 0;
        if svg_draw(0, n) != 0 { fail("invalid control path"); }
        number(1, svg_used / 28);
        byte(1, 10);
        write(1, svg_ops, 0, svg_used);
        id = id + 1;
      }
      return 0;
    }
    np[1] = 0;
    nkey_s[0] = 0;
    nkey_n[0] = request_;
    art_s[1] = request_;
    art_n[1] = arg(2, symbol_key);
    copybytes(ar, request_, symbol_key, 0, art_n[1]);
    let size_ = symbol_header(1);
    if size_ > 0 { symbol_payload(size_); }
    return flush();
  }
}
"""


def probe(directory):
    source = Path(directory) / "symbols.kn"
    exe = source.with_suffix("")
    library = Path(os.environ["KERN_TREE"]) / "rune/svg"
    parts = ("storage", "draw_storage", "number", "path", "angles", "arc", "draw")
    source.write_text(HEADER + (HERE/"src/symbol_storage.kn").read_text()
                      + "".join((library/f"{part}.kn").read_text() for part in parts)
                      + DRIVER + (HERE/"src/symbol_data.kn").read_text() + (HERE/"src/symbols.kn").read_text() + MAIN)
    run([os.environ["KERN"], "build", source, "--io", "-o", exe], check=True, timeout=20)
    return exe


def vector_control(ctx, node, color):
    x, y, w, h = node.rect
    scale = min(w, h) / 24
    ctx.translate(x + (w - 24 * scale) / 2, y + (h - 24 * scale) / 2)
    ctx.scale(scale, scale)
    ctx.set_source_rgb(*rgb(color))
    ctx.set_line_width(1.65)
    ctx.set_line_cap(cairo.LINE_CAP_ROUND)
    ctx.set_line_join(cairo.LINE_JOIN_ROUND)
    trace(ctx, iter_unpack("<I6f", node.drawing))
    ctx.stroke()


def raster(drawing, source, scale):
    def draw(native):
        size = scale * 24
        surface = cairo.ImageSurface(cairo.FORMAT_A8, size, size)
        context = cairo.Context(surface)
        if native:
            vector_control(context, SimpleNamespace(rect=(0, 0, size, size), drawing=drawing), 0)
        else:
            svg = (f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24">'
                   f'<path d="{source}" fill="none" stroke="black" stroke-width="1.65" '
                   'stroke-linecap="round" stroke-linejoin="round"/></svg>')
            box = Rsvg.Rectangle()
            box.width = box.height = size
            Rsvg.Handle.new_from_data(svg.encode()).render_document(context, box)
        return bytes(surface.get_data())
    before, after = draw(False), draw(True)
    return sum(abs(x-y) for x, y in zip(before, after)) / sum(before)


def coverage(render, drawing, side):
    surface = cairo.ImageSurface(cairo.FORMAT_A8, side, side)
    node = SimpleNamespace(rect=(0, 0, side, side), drawing=drawing)
    render(cairo.Context(surface), node, 0)
    stride = surface.get_stride()
    data = surface.get_data()
    return b"".join(data[j:j+side] for j in range(0, len(data), stride))


def masks(paths):
    reference = BytesIO(decompress((HERE / "reference/controls.a8.z").read_bytes()))
    errors = {size: [0, 0] for size in SIDES}
    count = 0
    for name, drawing in paths.items():
        packed = stroke_bank()[drawing]
        assert set(packed) == set(SIDES[:16])
        for side in SIDES:
            expected = reference.read(side * side)
            old = coverage(vector_control, drawing, side)
            new = coverage(control, drawing, side)
            if side in packed:
                assert packed[side] == new
            before, after = [sum(abs(x-y) for x,y in zip(expected, raw, strict=True)) for raw in (old, new)]
            assert after < 0.22 * sum(expected), (name, side, after)
            errors[side][0] += before
            errors[side][1] += after
            count += 1
    assert not reference.read()
    assert all(new < old for old, new in errors.values()), errors
    assert sum(new for _, new in errors.values()) < 0.6 * sum(old for old, _ in errors.values())
    print("control masks:", count, "Rune comparisons at", len(SIDES), "sizes")


def mask_checks():
    data = (HERE / "build/desktop.strokes").read_bytes()
    for bad in (b"", data[:8], data[:-1], data + b"x", b"P3S0" + data[4:], data[:8] + bytes(8) + data[16:]):
        try:
            read_strokes(bad)
        except ValueError:
            continue
        raise AssertionError("accepted malformed control bank")
    drawing = pack("<I6f", 77, 0, 0, 0, 0, 2, 12) + pack("<I6f", 76, 0, 0, 0, 0, 22, 12)
    for scale in (1, 1.5, 2, 3):
        side = int(16 * scale)
        target = cairo.ImageSurface(cairo.FORMAT_A8, side, side)
        target.set_device_scale(scale, scale)
        control(cairo.Context(target), SimpleNamespace(rect=(0, 0, 16, 16), drawing=drawing), 0)
        assert bytes(target.get_data()) == bytes(control_mask(drawing, side).get_data())


def symbols(exe):
    data = BytesIO(run([exe, "all"], capture_output=True, check=True, timeout=5).stdout)
    paths = {}
    errors = {}
    for i, (name, source) in enumerate(ART.items(), 1):
        drawing = control_path(data, {}, i, int(data.readline()))
        paths[name] = drawing
        errors[name] = max(raster(drawing, source, scale) for scale in (1, 2, 4))
    assert not data.read() and len(paths) == 63
    masks(paths)
    # For Grip, a relative 1.2 at x=8.4 rounds inward in binary32.
    # Rune splits the resulting slightly larger half-turn into three
    # pieces. librsvg uses two. Pin the stream checked against Rune.
    grip = paths["Grip"]
    assert sha256(grip).hexdigest() == "75bf93153956e2ce70da92853720fe7b732937a7fec82fd20a9067dc11989462"
    assert errors["Grip"] < 0.055
    assert all(error < 0.01 for name, error in errors.items() if name != "Grip"), errors

    def check(key, provider, name):
        packet = run([exe, key, provider], capture_output=True, check=True, timeout=5).stdout
        if name is None:
            assert packet == b""
            return
        identity = list(ART).index(name)+1
        expected = paths[name]
        count = len(expected)//28
        prefix = f"\t{identity}\t{count}".encode()
        assert packet.startswith(prefix), (key, provider, name, packet[:10])
        assert control_path(BytesIO(packet[len(prefix):]), {}, identity, count) == expected

    for line in KEYS.splitlines():
        name, labels = line.split(" ", 1)
        for key in labels.split("|"):
            check(key, "", name)
            if "/" not in key and key != "providers" and not key.startswith("account-"):
                check("pane-3/"+key+"-17", "", name)
    check("~", "terminal", "Terminal")
    check("~", "codex", None)
    print("control paths:", len(paths), "icons at three scales, max relative coverage error", max(errors.values()))


def cache_checks():
    with connect("chat-black") as window:
        before = window.paths.copy()
        assert before
        window.send(0)
        for key, path in before.items():
            assert window.paths[key] is path
        assert all(n.drawing for n in window.tree if n.role == 3 and not n.text)
    move = pack("<I6f", 77, 0, 0, 0, 0, 1, 2)
    cache = {}
    original = control_path(BytesIO(move), cache, 1, 1)
    assert original == move
    assert control_path(BytesIO(), cache, 1, 0) is original
    for key, count, raw in ((0, 1, move), (64, 1, move), (2, 0, b""), (2, 1025, b""),
                            (1, 1, move), (2, 1, move[:-1]), (2, 1, bytes(28)),
                            (2, 2, move+bytes(28)), (2, 1, move[:-4]+pack("<f", float("inf")))):
        try:
            control_path(BytesIO(raw), cache, key, count)
        except ValueError:
            continue
        raise AssertionError((key, count))
    assert cache == {1: original}


if __name__ == "__main__":
    with TemporaryDirectory() as directory:
        symbols(probe(directory))
    cache_checks()
    mask_checks()
