"""Freeze the locked desktop TextEdit and Rune's display caret, without a window."""
import os
from pathlib import Path
import struct
import subprocess
from tempfile import TemporaryDirectory

from navigation_reference import PIN, desktop_libraries
from forms.table import Table, encode

TRACES = (
    ("hé🙂", 3, 1, (("mark", "に"), ("mark", "日本", 0, 3), ("commit", "日本"), ("undo",), ("redo",))),
    ("", 0, 0, (("commit", "か"), ("mark", "な", 3, 3), ("commit", "な"), ("undo",), ("redo",),
                ("commit", "\r\n次\r行"), ("undo",), ("redo",))),
    ("👩‍💻test", 0, 11, (("mark", "é🙂", 7, 3), ("mark", "漢字", 3, 6),
                      ("mark", ""), ("mark", "語"), ("cancel",), ("commit", ""))),
    ("paste", 5, 5, (("commit", "é"), ("mark", "A", 0, 0), ("undo",), ("undo",), ("redo",))),
    ("a", 1, 1, (("mark", "\u0308"), ("commit", "\u0308"), ("undo",), ("redo",))),
    ("a🙂b", 5, 1, (("mark", "仮", 0, 3), ("commit", ""), ("mark", "かな"),
                    ("commit", "語"), ("undo",), ("mark", "別"), ("redo",), ("redo",), ("undo",))),
    ("a雪b", 4, 1, (("mark", "途中", 6, 0), ("commit", "雪"), ("undo",), ("redo",))),
    ("ab", 1, 1, (("mark", "い", 3, 0), ("mark", "い", 0, 3), ("mark", "い", 0, 0),
                  ("commit", "い"), ("undo",), ("redo",))),
    ("ab", 1, 1, (("commit", "x"), ("mark", "y"), ("cancel",), ("commit", "z"), ("undo",), ("redo",))),
    ("abc", 1, 2, (("mark", "xy", 2, 0), ("commit", "x"), ("commit", "y"), ("undo",), ("redo",))),
    ("x🙂y", 1, 5, (("mark", "かき", 6, 3), ("mark", "かき", 3, 6),
                     ("mark", "かき", 3, 3), ("mark", "かき"), ("cancel",))),
)
MODEL = """
use rune_edit::{Ime, TextEdit};
use std::io::{self, Write};
CARET

fn capture(e: &TextEdit) -> io::Result<()> {
    let (shown, mark) = e.display();
    let (lo, hi) = mark.unwrap_or_default();
    let (a, b) = e.preedit_target().unwrap_or_default();
    let mut out = io::stdout().lock();
    for value in [e.anchor, e.focus, caret_index(e, &shown), lo, hi, a, b, e.text.len(), shown.len()] {
        let n = u32::try_from(value).map_err(|_| io::ErrorKind::InvalidData)?;
        out.write_all(&n.to_le_bytes())?;
    }
    out.write_all(e.text.as_bytes())?;
    out.write_all(shown.as_bytes())
}

fn main() -> io::Result<()> {
STEPS
    Ok(())
}
"""


def steps():
    for draft, a, b, events in TRACES:
        yield "begin", draft, a, b
        for op, *args in events:
            yield (op, *args, *("", None, None)[len(args):])


def command(op, value, a, b):
    literal = '"' + value.replace("\r", "\\r").replace("\n", "\\n") + '"'
    if op == "begin":
        return f"let mut e = TextEdit::new({literal}); e.set_selection({a}, {b});"
    if op == "mark":
        cursor = "None" if a is None else f"Some(({a}, {b}))"
        return f"e.ime(&Ime::Preedit({literal}.into(), {cursor}, Vec::new()));"
    if op == "commit":
        return f"e.ime(&Ime::Commit({literal}.into()));"
    return "e.cancel_composition();" if op == "cancel" else f"e.{op}();"


def capture(folder):
    lib, = [p for p in desktop_libraries() if p.name.startswith("librune_edit-")]
    deps = lib.with_name(lib.stem[3:]+".d").read_text()
    assert PIN[:7] in deps
    checkout = Path(deps.split(": ", 1)[1].split(" ", 1)[0]).parents[3]
    layout = (checkout/"crates/rune/src/runtime/commit/text_layout.rs").read_text()
    start = layout.index("pub(crate) fn caret_index(")
    caret = layout[start:layout.index("\n}", start)+2].replace("crate::edit::TextEdit", "TextEdit")
    script = "\n".join(command(*event) + " capture(&e)?;" for event in steps())
    file = folder/"capture.rs"
    file.write_text(MODEL.replace("CARET", caret).replace("STEPS", script))
    exe = folder/"ime"
    subprocess.run(["rustc", "+stable", "--edition=2024", "--extern", f"rune_edit={lib}",
                    "-L", f"dependency={lib.parent}", file, "-o", exe], check=True, timeout=90)
    data = subprocess.check_output([exe], timeout=10)
    for event in steps():
        *fields, n, m = struct.unpack_from("<9I", data)
        yield (*event, *fields, data[36:36+n].decode(), data[36+n:36+n+m].decode())
        data = data[36+n+m:]
    assert not data


if __name__ == "__main__":
    with TemporaryDirectory(dir=os.environ.get("TMPDIR", "/var/tmp")) as root:
        columns = "event input left right anchor focus cursor start stop target end draft shown"
        print("table composition {\n" + encode(Table(tuple(columns.split()), tuple(capture(Path(root))))) + "\n}")
