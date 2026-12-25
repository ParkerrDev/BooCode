"""Compare native clause selection with the pinned desktop Rune TextEdit."""
from hashlib import sha256
from pathlib import Path
from struct import pack
import subprocess
import sys
from tempfile import TemporaryDirectory
from unittest.mock import Mock

from geometry_test import replace
from gtk_ime import InputMethod
from host import keyboard_router, connect
from ime import clauses, ranges
from ime_test import begin, prompt
from panes_test import fixture

TEXT = "a日🙂x"
PARTS = ((), ((0, 1, 0), (1, 4, 0)), ((1, 4, 1), (4, 9, 1)),
         ((8, 9, 1), (0, 8, 1), (1, 9, 0)), ((0, 1, 1), (2, 4, 0)),
         ((1, 7, 1),), ((8, 8, 0),), ((0, 10, 1),), ((4, 1, 0),))
CURSORS = ((None, None), (0, 0), (1, 3), (3, 1), (0, 4), (0, 2), (2, 4))
DIGEST = "ab43808549ed2b82468e80d4768bee7883362e6ea9055a329269c629b3ca646b"

MODEL = """
use rune_edit::{Clause, Ime, TextEdit};
use std::io::{self, Write};

fn main() -> io::Result<()> {
    let mut out = io::stdout().lock();
    let mut edit = TextEdit::new("");
    for parts in [PARTS] {
        for cursor in [CURSORS] {
            let _ = edit.ime(&Ime::Preedit("TEXT".into(), cursor, parts.clone()));
            let (a,b) = edit.preedit_target().unwrap_or_default();
            write!(out, "{a} {b}")?;
            for clause in edit.preedit_clauses().into_iter().take(16384) {
                let r = clause.range();
                write!(out, " {} {} {}", r.start, r.end, u8::from(clause.is_target()))?;
            }
            writeln!(out)?;
        }
    }
    Ok(())
}
"""


def reference(root):
    from navigation_reference import compile_probe, desktop_libraries

    parts = ["vec![" + ",".join(f"Clause::new({a}..{b})" + (".target()" if t else "")
                                for a, b, t in spans) + "]" for spans in PARTS]
    cursors = ["None" if a is None else f"Some(({len(TEXT[:a].encode())},{len(TEXT[:b].encode())}))"
               for a, b in CURSORS]
    src = root / "clauses.rs"
    src.write_text(MODEL.replace("PARTS", ",".join(parts)).replace("CURSORS", ",".join(cursors))
                   .replace("TEXT", TEXT))
    exe = compile_probe(src, root / "clauses", desktop_libraries())
    return subprocess.check_output([exe], timeout=10)


def replay(w):
    replace(w, "")
    before = w.handover()
    mark = begin(w)
    rows = []
    for parts in PARTS:
        for a, b in CURSORS:
            assert mark.preedit(w, TEXT, a, b, clauses=parts)
            values = [*ranges(w)[2], *(n for span in clauses(w) for n in span)]
            rows.append(" ".join(map(str, values)) + "\n")
    assert mark.preedit(w, TEXT, clauses=PARTS[2])
    for packet in (b"bad", pack("<I", 1), pack("<I", 16385), b"\xff" + pack("<I", 0)):
        w.request(99, mark.ticket, 0, 0, packet)
        assert w.task.stdout.read(4) == bytes(4)
        assert clauses(w) == PARTS[2]
    assert w.handover() == before
    assert mark.preedit(w, "", clauses=PARTS[2]) and not clauses(w)
    many = ((0, 1, 0),) * 16384
    assert mark.preedit(w, "a", clauses=many) and clauses(w) == many
    assert w.geometry(None, 1).underlines is None
    assert mark.cancel(w) and not clauses(w)
    assert not mark.preedit(w, TEXT, clauses=PARTS[2])
    return "".join(rows).encode()


def platform_styles(w):
    from gi.repository import Pango
    from gtk_ime import platform_runs

    replace(w, "")
    before = w.handover()
    mark = begin(w)
    for underline in (Pango.Underline.NONE, Pango.Underline.SINGLE, Pango.Underline.DOUBLE,
                      Pango.Underline.LOW, Pango.Underline.ERROR, Pango.Underline.SINGLE_LINE,
                      Pango.Underline.DOUBLE_LINE, Pango.Underline.ERROR_LINE):
        for background in (False, True):
            attrs = Pango.AttrList()
            line = Pango.attr_underline_new(underline)
            line.start_index = 1
            attrs.insert(line)
            if background:
                highlight = Pango.attr_background_new(1, 2, 3)
                highlight.start_index = 1
                attrs.insert(highlight)
            target = background or underline in (Pango.Underline.DOUBLE, Pango.Underline.DOUBLE_LINE)
            expected = ((1, 9, int(target)),) if background or underline != Pango.Underline.NONE else ()
            assert mark.preedit(w, TEXT, 2, clauses=expected)
            reference = clauses(w), ranges(w)
            assert mark.preedit(w, TEXT, 2, clauses=platform_runs(TEXT, attrs), pango=True)
            assert (clauses(w), ranges(w)) == reference, (underline, background)
    # Reject corrupt styles, reversed or overlapping runs before changing the projection.
    for data in ((0, 1, 16), (4, 1, 2), (1, 1, 2), (0, 4, 1, 1, 9, 2)):
        packet = b"x"*9 + pack("<" + "I"*len(data), *data) + pack("<I", len(data)//3)
        w.request(151, mark.ticket, 0, 0, packet)
        assert w.task.stdout.read(4) == bytes(4)
        assert (clauses(w), ranges(w)) == reference and prompt(w).text == TEXT
    # Maximum wire size, with unstyled gaps compacted over earlier input.
    runs = tuple((i, i+1, 6 if i%2 else 0) for i in range(16384))
    assert mark.preedit(w, "a"*16384, clauses=runs, pango=True)
    assert clauses(w) == tuple((i, i+1, 1) for i in range(1, 16384, 2))
    assert ranges(w)[2] == (1, 2)
    assert w.handover() == before and mark.cancel(w)


def platform(w, router):
    from gi.repository import Pango

    replace(w, "é")
    ctx = Mock()
    attrs = Pango.AttrList()
    for a, b, attr in ((0, 9, Pango.attr_underline_new(Pango.Underline.SINGLE)),
                       (1, 4, Pango.attr_background_new(1, 2, 3)),
                       (4, 8, Pango.attr_weight_new(Pango.Weight.BOLD)),
                       (8, 0xffffffff, Pango.attr_underline_new(Pango.Underline.DOUBLE))):
        attr.start_index, attr.end_index = a, b
        attrs.insert(attr)
    ctx.get_preedit_string.return_value = (TEXT, attrs, 3)
    ime = InputMethod(None, lambda: ctx, Mock(), Mock(), Mock(), router=router)
    ime.focus(w)
    ime.start(ctx)
    ime.changed(ctx)
    assert clauses(w) == ((0, 1, 0), (1, 4, 1), (4, 8, 0), (8, 9, 1)), clauses(w)
    assert ranges(w)[2] == (3, 6)
    ime.focus(None)
    assert not clauses(w)


if __name__ == "__main__":
    with TemporaryDirectory() as tmp:
        root = Path(tmp)
        with connect(fixture(root, "clauses-scene")) as window:
            data = replay(window)
            with keyboard_router() as router:
                platform(window, router)
            platform_styles(window)
        if "--rust" in sys.argv:
            assert data == reference(root)
        assert sha256(data).hexdigest() == DIGEST, sha256(data).hexdigest()
        print(f"clauses: {len(data.splitlines())} Rune states, 16 Pango styles, GTK spans, malformed packets and overflow passed")
