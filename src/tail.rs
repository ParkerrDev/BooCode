//! The last words of a reply while it is written, kept in a small private file
//! so a paired phone can follow a turn that another window runs.
use crate::{Output, Result, Store, ToolState};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::{Read, Write},
    os::unix::fs::{DirBuilderExt, OpenOptionsExt},
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

/// How much of the reply is kept.
const KEPT: usize = 1200;
/// A file longer than this was not written here.
const LIMIT: u64 = 16 * 1024;
const EVERY: Duration = Duration::from_millis(600);

/// What a running turn is doing.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Tail {
    pub turn: String,
    pub text: String,
    /// The reply began before `text` does.
    pub clipped: bool,
    pub tools: u32,
    pub completed: u32,
    pub problems: u32,
    /// The tool used last.
    pub tool: String,
}

/// Writes a turn's [`Tail`] and takes the file away when the turn ends.
pub struct Writer {
    path: PathBuf,
    tail: Tail,
    last: Option<Instant>,
}

fn replace(path: &Path, tail: &Tail) -> Result<()> {
    let next = path.with_extension("next");
    let mut file = fs::File::options()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(0o600)
        .open(&next)?;
    file.write_all(&serde_json::to_vec(tail)?)?;
    fs::rename(next, path)?;
    Ok(())
}

impl Writer {
    /// Nothing is written until the turn says something.
    #[must_use]
    pub fn new(store: &Store, thread: i64, turn: &str) -> Option<Self> {
        let path = store.tail_file(thread);
        fs::DirBuilder::new()
            .mode(0o700)
            .recursive(true)
            .create(path.parent()?)
            .ok()?;
        Some(Self {
            path,
            tail: Tail {
                turn: turn.to_owned(),
                ..Tail::default()
            },
            last: None,
        })
    }

    fn append(&mut self, part: &str) {
        let text = &mut self.tail.text;
        text.push_str(part);
        if let Some(excess) = text.len().checked_sub(KEPT).filter(|n| *n > 0) {
            text.drain(..text.ceil_char_boundary(excess));
            self.tail.clipped = true;
        }
    }

    pub fn observe(&mut self, event: Output<'_>) {
        match event {
            Output::Preview(part) | Output::Text(part) => self.append(part),
            Output::Tool(tool) => {
                let tail = &mut self.tail;
                tail.tools = tail.tools.max(tool.number);
                tail.tool = tool.name.chars().take(200).collect();
                if tool.state == ToolState::Completed {
                    tail.completed = tail.completed.saturating_add(1);
                } else if tool.state.problem() {
                    tail.problems = tail.problems.saturating_add(1);
                }
            }
            _ => return,
        }
        // What was said before a long command is worth reading during it.
        let step = matches!(event, Output::Tool(_));
        if !step && self.last.is_some_and(|at| at.elapsed() < EVERY) {
            return;
        }
        self.last = Some(Instant::now());
        // A missed sample only makes the phone's view a moment older.
        let _missed = replace(&self.path, &self.tail);
    }
}

impl Drop for Writer {
    fn drop(&mut self) {
        let _gone = fs::remove_file(&self.path);
    }
}

impl Store {
    fn tail_file(&self, thread: i64) -> PathBuf {
        self.directory().join("live").join(format!("{thread}.json"))
    }

    /// What this exact turn is doing, if a process on this computer runs it.
    #[must_use]
    pub fn tail(&self, thread: i64, turn: &str) -> Option<Tail> {
        let file = fs::File::open(self.tail_file(thread)).ok()?;
        let mut body = Vec::new();
        file.take(LIMIT).read_to_end(&mut body).ok()?;
        let tail: Tail = serde_json::from_slice(&body).ok()?;
        (tail.turn == turn).then_some(tail)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_tail_follows_one_turn_keeps_its_end_and_leaves_with_it() -> anyhow::Result<()> {
        let dir = tempfile::tempdir()?;
        let store = Store::at(dir.path())?;
        let mut writer = Writer::new(&store, 4, "first").ok_or_else(|| anyhow::anyhow!("none"))?;
        writer.observe(Output::Text("Hello"));
        let seen = store.tail(4, "first").map(|t| (t.text, t.clipped));
        assert_eq!(seen, Some(("Hello".into(), false)));
        assert!(store.tail(4, "second").is_none() && store.tail(5, "first").is_none());
        writer.last = None;
        writer.observe(Output::Text(&"é".repeat(KEPT)));
        let long = store.tail(4, "first");
        assert!(long.is_some_and(|t| t.clipped && t.text.len() <= KEPT && t.text.ends_with('é')));
        drop(writer);
        assert!(store.tail(4, "first").is_none());
        Ok(())
    }
}
