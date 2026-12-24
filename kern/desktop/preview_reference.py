"""Freeze Live::apply and Studio::live_messages with an in-memory element recorder."""
import os
from pathlib import Path
import subprocess
import sys
from tempfile import TemporaryDirectory

sys.path.insert(0, os.environ["KERN_TREE"])
from forms.table import Table, encode

ROOT = Path(__file__).resolve().parents[2]
PROBE = r'''
#![allow(dead_code)]
use std::{collections::VecDeque, io::{self, Write}, time::Instant};
mod omarchycode {
    LIMIT
    pub struct Work { pub turn: String }
    pub struct Message { pub role: String, pub body: String, pub work: Option<Work> }
}
#[derive(Clone)]
struct State;
impl State { fn problem(&self) -> bool { false } }
#[derive(Clone)]
pub struct Tool { number: u32, state: State }
APPLY
struct Job { live: Live, input: Input, hold: Option<()>, permission: Option<()> }
impl Job { fn stopping(&self) -> bool { false } }
struct Input { prompt: String }
struct Target { thread: Option<i64> }
struct Pane { target: Target }
struct Find;
enum Row { Prompt }
#[derive(Default)]
struct Marks;
impl Find {
    fn open_in(&self, _: Option<i64>) -> bool { false }
    fn marks(&self, _: Row, _: usize) -> Marks { Marks }
}
#[derive(Default)]
struct El { key: String, text: String }
fn col() -> El { El::default() }
impl El {
    fn w_full(self) -> Self { self }
    fn max_w(self, _: f32) -> Self { self }
    fn gap(self, _: f32) -> Self { self }
    fn key(mut self, key: String) -> Self { self.key = key; self }
    fn child(mut self, child: Self) -> Self {
        if !self.key.is_empty() { self.key.push(' '); }
        self.key.push_str(&child.key);
        self.text.push_str(&child.text);
        self
    }
}
struct Studio { find: Find }
impl Studio {
    fn column_width(&self) -> f32 { 810.0 }
    fn user_bubble(&self, _: &str, _: Marks) -> El { col() }
    fn working(&self, _: i64, _: &Job, _: &Pane) -> El { col().key("work".into()) }
    fn live_marks(&self, _: i64, _: &Job) -> Marks { Marks }
    fn prose(&self, value: &str, _: bool, _: Marks) -> El {
        El { text: value.to_owned(), ..col() }
    }
    fn selectable_stream(body: El, _: &Pane, thread: i64, _: &Job) -> El {
        body.key(format!("live-reply-{thread}"))
    }
    fn decisions(&self, _: i64, _: &()) -> El { col() }
    MESSAGES
}

fn main() -> io::Result<()> {
    let studio = Studio { find: Find };
    let pane = Pane { target: Target { thread: Some(61) } };
    let mut job = Job { live: Live::new(), input: Input { prompt: "ask".into() },
                        hold: None, permission: None };
    let mut saved = omarchycode::Message { role: "user".into(), body: "ask".into(), work: None };
    let mut out = io::stdout().lock();
    job.live.apply(Update::Start("turn".into()));
    for value in ["", "Café ", "雪", " 🦀", " e", "\u{301}", "\nSecond line", ""] {
        let changed = job.live.apply(Update::Text(value.into()));
        let block = studio.live_messages(&pane, &job, Some(&saved), col());
        writeln!(out, "{}\t{}\t{}\t{}", u8::from(changed), block.key,
                 value.replace('\n', "\\n"), block.text.replace('\n', "\\n"))?;
    }
    saved.work = Some(omarchycode::Work { turn: "turn".into() });
    let done = studio.live_messages(&pane, &job, Some(&saved), col());
    writeln!(out, "0\t{}\t\t{}", done.key, done.text)?;
    let n = omarchycode::MAX_REPLY_BYTES.saturating_sub(2);
    job.live.reply = "a".repeat(n);
    job.live.apply(Update::Text("é雪".into()));
    let end = job.live.reply.get(n..).ok_or(io::ErrorKind::InvalidData)?;
    writeln!(out, "1\tlimit\té雪\t{end}")
}
'''


def capture(root):
    work = (ROOT / "desktop/src/work.rs").read_text()
    view = (ROOT / "desktop/src/view.rs").read_text()
    limit, = (s for s in (ROOT / "src/lib.rs").read_text().splitlines()
              if s.startswith("pub const MAX_REPLY_BYTES:"))
    update = work[work.index("pub enum Update"):work.index("fn label")]
    live = work[work.index("pub struct Live"):work.index("    fn tick(")] + "}\n"
    messages = view[view.index("    fn live_messages("):view.index("    fn collect_button(")]
    source = PROBE.replace("LIMIT", limit).replace("APPLY", update + live).replace("MESSAGES", messages)
    path = root / "probe.rs"
    path.write_text(source)
    exe = root / "probe"
    subprocess.run(["rustc", "--edition=2024", "-Dwarnings", path, "-o", exe], check=True, timeout=60)
    rows = []
    for line in subprocess.check_output([exe], timeout=10).decode().split("\n")[:-1]:
        changed, keys, delta, body = line.split("\t")
        rows.append((int(changed), keys, delta.replace("\\n", "\n"), body.replace("\\n", "\n")))
    return encode(Table(("changed", "keys", "delta", "body"), tuple(rows)))


if __name__ == "__main__":
    with TemporaryDirectory(dir=os.environ.get("TMPDIR", "/var/tmp")) as temp:
        print("table preview {")
        print(capture(Path(temp)).rstrip())
        print("}")
