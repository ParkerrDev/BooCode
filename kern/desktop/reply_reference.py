"""Compile the product's exact respond method with the locked Rune editor."""
import hashlib
import json
import os
from pathlib import Path
from struct import pack, unpack_from
import subprocess
from tempfile import TemporaryDirectory

from navigation_reference import HERE, PIN, desktop_libraries

# The source and draft are repeated only in memory for the boundary probes.
CASES = (
    ("First\nAnswer", "My question", 1, 11, 0),
    ("\u2003\r\n**bold**\r\n\n> note\t \u3000", "keep é漢", 1, 10, 2),
    ("\u0085\u2028alpha\u2029beta\u202f", "", 1, 0, 0),
    ("a"*599+"😀", "tail", 1, 2, 2),
    ("a"*599+"e\u0301z", "Ω", 1, 0, 2),
    ("😀", "", 601, 0, 0),
    ("א\n", "漢字", 301, 3, 6),
    ("\n  short  \n", "private", 1, 0, 7),
    ("x", "d", 1, 3, 1, 131067),
    ("x", "d", 1, 3, 1, 131068),
)

# Only the surrounding in-memory model and UI effects are stand-ins.
# Keep the actual response lookup, truncation and edit calls intact.
MODEL = r"""
use std::collections::BTreeMap;
use std::io::{self, Read, Write};
use rune_edit::TextEdit;
struct Tx;
struct Target { thread: Option<i64> }
struct Pane { target: Target, draft: TextEdit }
struct Data { histories: BTreeMap<i64, History> }
struct History { messages: Vec<Message> }
struct Message { id: i64, version: i64, role: String, body: String }
struct Studio { active: Pane, data: Data, note: Option<String>, changed: bool, focused: bool }
impl Studio {
    fn draft_changed(&mut self, _tx: &mut Tx) { self.changed = true; }
    fn focus_editor(&mut self, _tx: &mut Tx) { self.focused = true; }
    RESPOND
}

fn number() -> io::Result<usize> {
    let mut bytes = [0; 4];
    io::stdin().read_exact(&mut bytes)?;
    Ok(u32::from_le_bytes(bytes) as usize)
}

fn field() -> io::Result<String> {
    let n = number()?;
    if n > 131_072 { return Err(io::ErrorKind::InvalidData.into()); }
    let mut bytes = vec![0; n];
    io::stdin().read_exact(&mut bytes)?;
    String::from_utf8(bytes).map_err(|_| io::ErrorKind::InvalidData.into())
}

fn emit(value: usize) -> io::Result<()> {
    let n = u32::try_from(value).map_err(|_| io::ErrorKind::InvalidData)?;
    io::stdout().write_all(&n.to_le_bytes())
}

fn snapshot(edit: &TextEdit) -> io::Result<()> {
    emit(edit.anchor)?;
    emit(edit.focus)?;
    emit(edit.text.len())?;
    io::stdout().write_all(edit.text.as_bytes())
}

fn main() -> io::Result<()> {
    let message = Message { id: 7, version: 1, role: "assistant".into(), body: field()? };
    let history = History { messages: vec![message] };
    let data = Data { histories: BTreeMap::from([(2, history)]) };
    let mut draft = TextEdit::new(field()?);
    draft.set_selection(number()?, number()?);
    let active = Pane { target: Target { thread: Some(2) }, draft };
    let mut studio = Studio { active, data, note: None, changed: false, focused: false };
    let version = i64::try_from(number()?).map_err(|_| io::ErrorKind::InvalidData)?;
    studio.respond(7, version, &mut Tx);
    let note = studio.note.as_deref().unwrap_or_default();
    emit(note.len())?;
    io::stdout().write_all(note.as_bytes())?;
    emit(usize::from(studio.changed && studio.focused))?;
    let edit = &mut studio.active.draft;
    snapshot(edit)?;
    edit.undo();
    snapshot(edit)?;
    edit.redo();
    snapshot(edit)
}
"""


def compile_probe(folder):
    root = HERE.parents[1]
    source = (root/"desktop/src/branches.rs").read_text()
    method = source[source.index("    pub fn respond("):source.index("    pub fn open_branch(")]
    limit = (root/"src/send_grace.rs").read_text().splitlines()[0]
    assert limit.startswith("pub const MAX_PROMPT_BYTES:")
    lib, = [p for p in desktop_libraries() if p.name.startswith("librune_edit-")]
    assert PIN[:7] in lib.with_name(lib.stem[3:]+".d").read_text()
    file = folder/"capture.rs"
    file.write_text("mod omarchycode { "+limit+" }\n"+MODEL.replace("RESPOND", method))
    exe = folder/"respond"
    subprocess.run(["rustc", "+stable", "--edition=2024", "--extern", f"rune_edit={lib}",
                    "-L", f"dependency={lib.parent}", file, "-o", exe], check=True, timeout=90)
    return exe


def cases():
    for body, draft, times, a, b, *size in CASES:
        yield body, times, draft, size[0] if size else 1, a, b, 1
    yield "current", 1, "keep", 1, 2, 1, 0


def capture(exe):
    yield "table replies {"
    yield "  body repeat draft copies anchor focus version note changed snapshots"
    for text, times, draft, copies, a, b, version in cases():
        data = bytearray()
        for value in (text*times, draft*copies):
            payload = value.encode()
            data.extend(pack("<I", len(payload)) + payload)
        data.extend(pack("<3I", a, b, version))
        raw = subprocess.check_output([exe], input=data, timeout=10)
        size, = unpack_from("<I", raw)
        note = raw[4:4+size].decode()
        changed, = unpack_from("<I", raw, 4+size)
        at = 8+size
        states = []
        for _ in range(3):
            start, end, n = unpack_from("<3I", raw, at)
            at += 12
            digest = hashlib.sha256(raw[at:at+n]).hexdigest()
            states.append(f"{start} {end} {n} {digest}")
            at += n
        assert at == len(raw)
        yield "  " + " ".join(json.dumps(v, ensure_ascii=False) for v in (
            text, times, draft, copies, a, b, version, note, changed, " ".join(states)))
    yield "}"


if __name__ == "__main__":
    with TemporaryDirectory(dir=os.environ.get("TMPDIR", "/var/tmp")) as directory:
        print("\n".join(capture(compile_probe(Path(directory)))))
