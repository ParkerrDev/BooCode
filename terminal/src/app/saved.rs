//! What a window remembers: its panes, and what is unsent in threads that
//! another terminal has. Everything else unsent is with its seat, where the
//! desktop finds it too.
use anyhow::{Result, ensure};
use omarchycode::{
    Client, DeliveryTarget, DraftFile, MAX_FILES, MAX_PROMPT_BYTES, Session, Store,
    seat::{Doubt, Unsent, Waiting},
};
use serde::{Deserialize, Serialize};
use std::{
    cell::RefCell,
    collections::{BTreeMap, VecDeque},
};

pub const MAX_PANES: usize = 4;
const MAX_DRAFTS: usize = 64;
const RECOVERED_BYTES: usize = MAX_PROMPT_BYTES.saturating_mul(2).saturating_add(1);

#[derive(Clone, Serialize, Deserialize)]
struct Pending {
    prompt: String,
    target: Option<DeliveryTarget>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    files: Vec<DraftFile>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    doubt: Option<Doubt>,
}

/// How far back the person reads.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Location {
    /// The oldest page that was open.
    pub before: Option<i64>,
    pub newer: VecDeque<i64>,
    anchor: Option<usize>,
    /// Lines above the newest one.
    pub offset: usize,
}

impl Location {
    pub fn new(before: Option<i64>, newer: VecDeque<i64>, offset: usize) -> Self {
        Self {
            before,
            newer,
            offset,
            ..Self::default()
        }
    }

    fn valid(&self) -> bool {
        self.newer.len() <= 256 && self.before.is_none_or(|id| id > 0)
    }

    pub fn following(&self) -> bool {
        self.before.is_none() && self.anchor.is_none() && self.offset == 0
    }

    /// Pages to read before this place is there again.
    pub fn pages(&self) -> usize {
        let older = usize::from(self.before.is_some());
        self.newer.len().saturating_add(older).saturating_add(1)
    }
}

#[derive(Clone, Default, Serialize, Deserialize)]
struct Entry {
    draft: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    files: Vec<DraftFile>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    outbox: Vec<Pending>,
    #[serde(flatten)]
    at: Location,
}

impl Entry {
    fn written(&self) -> bool {
        !self.draft.is_empty() || !self.files.is_empty() || !self.outbox.is_empty()
    }

    fn unsent(self) -> Unsent {
        let queue = self.outbox.into_iter().map(|item| Waiting {
            prompt: item.prompt,
            files: item.files,
            delivery: item.target,
            doubt: item.doubt,
            ..Waiting::default()
        });
        Unsent {
            draft: self.draft,
            files: self.files,
            queue: queue.collect(),
            ..Unsent::default()
        }
    }

    fn of(kept: Kept) -> Self {
        let unsent = kept.unsent.unwrap_or_default();
        let queue = unsent.queue.into_iter().map(|item| Pending {
            prompt: item.prompt,
            target: item.delivery,
            files: item.files,
            doubt: item.doubt,
        });
        Self {
            draft: unsent.draft,
            files: unsent.files,
            outbox: queue.collect(),
            at: kept.at,
        }
    }
}

#[derive(Clone, Serialize, Deserialize)]
struct Layout {
    order: Vec<i64>,
    focus: i64,
    zoom: bool,
    columns: u16,
    rows: u16,
    /// The list is by time.
    #[serde(default)]
    recent: bool,
    drafts: BTreeMap<i64, Entry>,
}

impl Default for Layout {
    fn default() -> Self {
        Self {
            order: Vec::new(),
            focus: 0,
            zoom: false,
            columns: 50,
            rows: 50,
            recent: false,
            drafts: BTreeMap::new(),
        }
    }
}

impl Layout {
    fn validate(&self) -> Result<()> {
        let fine = |entry: &Entry| {
            let queue = super::queue::Outbox::new(entry.clone().unsent().queue, false);
            entry.draft.len() <= RECOVERED_BYTES
                && entry.at.valid()
                && queue.valid()
                && entry.files.len() <= MAX_FILES
        };
        ensure!(
            self.order.len() <= MAX_PANES
                && self.drafts.len() <= MAX_DRAFTS.saturating_add(MAX_PANES)
                && self.drafts.values().all(fine),
            "Invalid terminal session"
        );
        ensure!(
            self.drafts.values().filter(|d| d.written()).count() <= MAX_DRAFTS,
            "Too many pending drafts. Send or clear a draft first"
        );
        Ok(())
    }
}

/// One thread as this window's file has it.
#[derive(Clone, Default)]
pub struct Kept {
    /// Nothing when a seat keeps it.
    pub unsent: Option<Unsent>,
    pub at: Location,
}

/// How the window looks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Shape {
    pub focus: i64,
    pub zoom: bool,
    pub columns: u16,
    pub rows: u16,
    pub recent: bool,
}

pub struct Saved {
    session: Session,
    layout: Layout,
    /// What the file holds, so nothing is written twice.
    last: RefCell<Vec<u8>>,
}

impl Saved {
    pub fn load(store: &Store) -> Result<Self> {
        let session = Session::reserve(store, Client::Terminal)?;
        let mut layout: Layout = session.load()?.unwrap_or_default();
        layout.validate()?;
        layout.columns = layout.columns.clamp(20, 80);
        layout.rows = layout.rows.clamp(20, 80);
        Ok(Self {
            session,
            layout,
            last: RefCell::default(),
        })
    }

    /// The first window, whose panes the next one opens again.
    pub fn primary(&self) -> bool {
        self.session.primary
    }

    pub fn order(&self) -> &[i64] {
        &self.layout.order
    }

    /// A pane here has something that is nowhere else.
    pub fn written(&self) -> bool {
        let mut order = self.layout.order.iter();
        order.any(|id| self.layout.drafts.get(id).is_some_and(Entry::written))
    }

    pub fn shape(&self) -> Shape {
        Shape {
            focus: self.layout.focus,
            zoom: self.layout.zoom,
            columns: self.layout.columns,
            rows: self.layout.rows,
            recent: self.layout.recent,
        }
    }

    /// Takes a thread out of the file. It stays on disk until the next save.
    pub fn take(&mut self, id: i64) -> Kept {
        let entry = self.layout.drafts.remove(&id).unwrap_or_default();
        let at = entry.at.clone();
        Kept {
            unsent: entry.written().then(|| entry.unsent()),
            at,
        }
    }

    /// Puts a thread away whose pane shows another one now.
    pub fn keep(&mut self, id: i64, kept: Kept) {
        let entry = Entry::of(kept);
        if entry.written() {
            self.layout.drafts.insert(id, entry);
        } else {
            self.layout.drafts.remove(&id);
        }
    }

    pub fn save(&self, shape: Shape, panes: Vec<(i64, Kept)>) -> Result<()> {
        let mut layout = self.layout.clone();
        layout.drafts.retain(|_, entry| entry.written());
        layout.order = panes.iter().map(|(id, _)| *id).collect();
        layout.focus = shape.focus;
        layout.zoom = shape.zoom;
        layout.columns = shape.columns;
        layout.rows = shape.rows;
        layout.recent = shape.recent;
        for (id, kept) in panes {
            let entry = Entry::of(kept);
            if entry.written() || !entry.at.following() {
                layout.drafts.insert(id, entry);
            }
        }
        layout.validate()?;
        let bytes = serde_json::to_vec(&layout)?;
        if *self.last.borrow() == bytes {
            return Ok(());
        }
        self.session.save(&layout)?;
        self.last.replace(bytes);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use anyhow::Context;

    /// As the terminal before this one wrote it.
    const OLD: &str = r#"{"order":[3,1],"focus":1,"zoom":true,"columns":65,"rows":30,"drafts":{
        "1":{"draft":"half a thought","before":40,"newer":[90],"anchor":12,"offset":0},
        "3":{"draft":"","outbox":[{"prompt":"then this","target":null}],
             "before":null,"newer":[],"anchor":null,"offset":4},
        "9":{"draft":"gone thread","before":null,"newer":[],"anchor":null,"offset":0}}}"#;

    #[test]
    fn a_file_of_the_old_terminal_opens_and_keeps_every_draft() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let store = Store::at(dir.path())?;
        std::fs::write(dir.path().join("terminal-1.json"), OLD)?;
        let mut saved = Saved::load(&store)?;
        assert_eq!(saved.order(), [3, 1]);
        assert!(saved.primary() && saved.written());
        let shape = saved.shape();
        assert_eq!((shape.focus, shape.zoom, shape.columns), (1, true, 65));
        let one = saved.take(1);
        assert_eq!(one.at.pages(), 3);
        assert_eq!(one.unsent.context("draft")?.draft, "half a thought");
        let three = saved.take(3);
        let queue = three.unsent.clone().context("queue")?.queue;
        assert_eq!(queue.first().context("message")?.prompt, "then this");
        // A pane that was not opened again loses nothing.
        saved.save(shape, vec![(3, three)])?;
        drop(saved);
        let mut again = Saved::load(&store)?;
        assert_eq!(again.order(), [3]);
        let gone = again.take(9).unsent.context("kept")?;
        assert_eq!(gone.draft, "gone thread");
        Ok(())
    }

    #[test]
    fn the_same_window_is_written_once() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let store = Store::at(dir.path())?;
        let saved = Saved::load(&store)?;
        let file = dir.path().join("terminal-1.json");
        saved.save(saved.shape(), vec![(1, Kept::default())])?;
        std::fs::remove_file(&file)?;
        saved.save(saved.shape(), vec![(1, Kept::default())])?;
        assert!(!file.exists());
        Ok(())
    }

    #[test]
    fn a_damaged_file_is_refused() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let store = Store::at(dir.path())?;
        let many =
            r#"{"order":[1,2,3,4,5],"focus":1,"zoom":false,"columns":50,"rows":50,"drafts":{}}"#;
        std::fs::write(dir.path().join("terminal-1.json"), many)?;
        assert!(Saved::load(&store).is_err());
        Ok(())
    }
}
