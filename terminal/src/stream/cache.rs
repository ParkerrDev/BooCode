//! What a pane remembers between two frames: the layout of every entry that
//! was on the screen, where the view stands, and what is selected.
use super::{
    blocks::{self, Save},
    clean,
    doc::{Doc, Kind, Piece, Press, Show, Style},
    plain,
    select::Choice,
    steps,
};
use crate::model::{Entry, Pane, Step};
use std::{
    collections::{HashMap, HashSet},
    hash::{DefaultHasher, Hash, Hasher},
};

/// Names an entry for as long as it is in the conversation.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Key {
    /// More can be read above.
    Older,
    Said(i64),
    Reply(i64),
    Steps(i64),
    Aside(u64),
    Working,
}

impl Key {
    fn of(entry: &Entry) -> Self {
        let hash = |words: &str| {
            let mut state = DefaultHasher::new();
            words.hash(&mut state);
            state.finish()
        };
        match entry {
            Entry::Said { id, .. } => Self::Said(*id),
            Entry::Reply { id, .. } => Self::Reply(*id),
            Entry::Steps { id, .. } => Self::Steps(*id),
            Entry::Handoff(words) | Entry::Notice { words, .. } => Self::Aside(hash(words)),
        }
    }

    pub fn message(self) -> Option<i64> {
        match self {
            Self::Said(id) | Self::Reply(id) | Self::Steps(id) => Some(id),
            _ => None,
        }
    }
}

/// One entry and its rows. The row after them is the room to the next one.
#[derive(Debug)]
pub struct Slot {
    pub key: Key,
    pub doc: Doc,
    save: Save,
    /// The source, when it is not what `doc.text` holds.
    raw: Option<String>,
    /// Of steps, whether something in them changed.
    print: u64,
    folds: u64,
    live: bool,
    done: bool,
    guess: usize,
}

impl Slot {
    fn new(key: Key, guess: usize) -> Self {
        Self {
            key,
            doc: Doc::default(),
            save: Save::default(),
            raw: None,
            print: 0,
            folds: 0,
            live: false,
            done: false,
            guess,
        }
    }

    /// Rows with the room below, or about how many before they are laid out.
    pub fn height(&self) -> usize {
        if self.done {
            self.doc.rows.len().saturating_add(1)
        } else {
            self.guess
        }
    }

    fn holds(&self, body: &str) -> bool {
        self.done && self.raw.as_deref().unwrap_or(&self.doc.text) == body
    }

    /// Lays out a reply, from where it changed when it only grew.
    fn reply(&mut self, body: &str, width: u16, live: bool) {
        if self.holds(body) && self.live == live {
            return;
        }
        let more = match &self.raw {
            None if self.done => body.strip_prefix(self.doc.text.as_str()),
            _ => None,
        };
        match more.filter(|m| clean::plain(m)) {
            Some(more) => self.doc.text.push_str(more),
            None => self.whole(body),
        }
        self.live = live;
        self.done = true;
        blocks::read(&mut self.doc, &mut self.save, width, live);
    }

    /// Takes in a text that is not the old one with more at its end. What
    /// both begin with stays laid out.
    fn whole(&mut self, body: &str) {
        let text = clean::clean(body);
        self.raw = (text != body).then(|| body.to_owned());
        let kept = self.done && self.save.begins(&self.doc.text, &text);
        if kept {
            self.doc.text = text.into_owned();
        } else {
            self.save = Save::default();
            self.doc = Doc::new(text.into_owned());
        }
    }
}

/// What the person has the keys on.
pub type Target = (Key, Option<usize>);

/// A row of an entry.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Anchor {
    pub slot: usize,
    pub row: usize,
}

/// A row on the screen.
#[derive(Clone, Copy, Debug)]
pub struct Shown {
    pub y: u16,
    /// Where its words begin.
    pub x: u16,
    pub slot: usize,
    pub row: usize,
}

/// The engine keeps one of these for every pane.
#[derive(Debug, Default)]
pub struct Cache {
    pub(super) slots: Vec<Slot>,
    pub(super) width: u16,
    pub(super) high: usize,
    /// The first row of the view; none while it follows the newest one.
    pub(super) top: Option<Anchor>,
    /// The first row of the last frame.
    pub(super) was: Anchor,
    /// `top` was set here and not by a scroll of the engine.
    pub(super) held: bool,
    /// What `draw` returned the last time.
    pub(super) given: usize,
    pub(super) shown: Vec<Shown>,
    /// What came while the view was further up.
    pub(super) fresh: bool,
    pub(super) size: (usize, usize),
    pub(super) at: Option<Target>,
    /// The message that was clicked, which shows what can be done with it.
    pub(crate) pointed: Option<usize>,
    /// Where the pointer rests on this conversation.
    pub(crate) pointer: Option<(u16, u16)>,
    pub(super) choice: Option<Choice>,
    more: HashSet<Target>,
    thread: i64,
}

fn keys(pane: &Pane) -> impl Iterator<Item = (Key, Option<&Entry>)> {
    let older = pane.older.then_some((Key::Older, None));
    let working = pane.started.map(|_| (Key::Working, None));
    let entries = pane.entries.iter().map(|e| (Key::of(e), Some(e)));
    older.into_iter().chain(entries).chain(working)
}

/// About how many rows an entry takes. It is only used far away from what is
/// on the screen.
fn guess(entry: Option<&Entry>, width: u16) -> usize {
    let width = usize::from(width).max(8);
    let rows = |size: usize| size.checked_div(width).unwrap_or_default();
    match entry {
        Some(Entry::Said { body, .. }) => rows(body.len()).min(12).saturating_add(2),
        Some(Entry::Reply { body, .. }) => {
            let rows = rows(body.len());
            rows.saturating_add(rows / 2).saturating_add(3)
        }
        Some(Entry::Steps { steps, open, .. }) if *open => steps.len().saturating_add(2),
        _ => 2,
    }
}

/// What of the steps is open.
fn folds(steps: &[Step], open: bool) -> u64 {
    let mut state = DefaultHasher::new();
    open.hash(&mut state);
    let opened = steps.iter().enumerate().filter(|(_, s)| s.open);
    opened.for_each(|(at, _)| at.hash(&mut state));
    state.finish()
}

fn print(steps: &[Step], open: bool) -> u64 {
    let mut state = DefaultHasher::new();
    open.hash(&mut state);
    for step in steps {
        step.title.hash(&mut state);
        (step.added, step.removed, step.output.len()).hash(&mut state);
        (step.running, step.failed, step.open).hash(&mut state);
        std::mem::discriminant(&step.kind).hash(&mut state);
        if step.open {
            step.output.hash(&mut state);
        }
    }
    state.finish()
}

impl Cache {
    /// Shows all of a long message or output, or only its beginning again.
    /// This is what `Act::More` asks for.
    pub fn more(&mut self, message: i64, step: Option<usize>) {
        let key = match step {
            Some(_) => Key::Steps(message),
            None => Key::Said(message),
        };
        if !self.more.remove(&(key, step)) {
            self.more.insert((key, step));
        }
        self.stay();
        if let Some(slot) = self.slots.iter_mut().find(|s| s.key == key) {
            slot.guess = slot.height();
            slot.done = false;
        }
    }

    /// Opening something in view must not move it away.
    pub(super) fn keep_folds(&mut self, pane: &Pane) {
        let mut slots: Vec<usize> = self.shown.iter().map(|s| s.slot).collect();
        slots.dedup();
        let turned = slots.into_iter().any(|at| {
            let Some(Entry::Steps { steps, open, .. }) = Self::entry(pane, at) else {
                return false;
            };
            let slot = self.slots.get(at);
            slot.is_some_and(|s| s.done && s.folds != folds(steps, *open))
        });
        if turned {
            self.stay();
        }
    }

    /// Keeps the view where it is while something in it opens or folds.
    pub(super) fn stay(&mut self) {
        self.top = Some(self.was);
        self.held = true;
    }

    /// Brings the list of slots in line with the pane.
    pub(super) fn sync(&mut self, pane: &Pane, width: u16) {
        if self.thread != pane.thread {
            *self = Self {
                thread: pane.thread,
                ..Self::default()
            };
        }
        if self.width != width {
            self.resize(width);
        }
        let same = keys(pane)
            .map(|(k, _)| k)
            .eq(self.slots.iter().map(|s| s.key));
        if !same {
            self.arrange(pane);
        }
        let last = pane.entries.last();
        let size = (
            pane.entries.len(),
            match last {
                Some(Entry::Reply { body, .. }) => body.len(),
                Some(Entry::Steps { steps, .. }) => steps.len(),
                _ => 0,
            },
        );
        self.fresh |= size != self.size && self.top.is_some();
        self.size = size;
    }

    fn arrange(&mut self, pane: &Pane) {
        let top = self.key_at(self.top);
        let was = self.key_at(Some(self.was));
        let choice = self.choice.take().and_then(|choice| {
            let (from, to) = choice.slots();
            let key = |slot| self.key_at(Some(Anchor { slot, row: 0 }));
            Some((key(from)?, key(to)?, choice))
        });
        let old = std::mem::take(&mut self.slots);
        let count = old.len();
        let mut old: HashMap<Key, Slot> = old.into_iter().rev().map(|s| (s.key, s)).collect();
        let width = self.width;
        self.slots = keys(pane)
            .map(|(key, entry)| {
                let new = || Slot::new(key, guess(entry, width));
                old.remove(&key).unwrap_or_else(new)
            })
            .collect();
        let choice = choice.and_then(|(from, to, choice)| {
            let (from, to) = (self.find(Some(from))?, self.find(Some(to))?);
            Some(choice.moved_to(from.slot, to.slot))
        });
        self.choice = choice;
        // A reply gets another number when it is done: its place stays.
        let same = |at: Anchor| Anchor {
            slot: self
                .slots
                .len()
                .saturating_sub(count.saturating_sub(at.slot)),
            ..at
        };
        self.top = self.find(top).or(self.top.map(same));
        self.was = self.find(was).unwrap_or(same(self.was));
        self.pointed = None;
    }

    fn key_at(&self, anchor: Option<Anchor>) -> Option<(Key, usize)> {
        let anchor = anchor?;
        self.slots.get(anchor.slot).map(|s| (s.key, anchor.row))
    }

    fn find(&self, place: Option<(Key, usize)>) -> Option<Anchor> {
        let (key, row) = place?;
        let slot = self.slots.iter().position(|s| s.key == key)?;
        Some(Anchor { slot, row })
    }

    /// Another width: everything is laid out again when it is next seen, and
    /// the words at the top stay at the top.
    fn resize(&mut self, width: u16) {
        let first = self.top.and_then(|top| {
            let slot = self.slots.get(top.slot)?;
            slot.doc.start(top.row)
        });
        for (at, slot) in self.slots.iter_mut().enumerate() {
            slot.guess = slot.height();
            slot.done = false;
            slot.save = Save::default();
            let text = std::mem::take(&mut slot.doc.text);
            let top = self.top.is_some_and(|t| t.slot == at);
            if let (true, Some(first), Key::Reply(_)) = (top, first, slot.key) {
                slot.doc = Doc::new(text);
                blocks::read(&mut slot.doc, &mut slot.save, width, slot.live);
                slot.done = true;
                if let Some(top) = &mut self.top {
                    top.row = slot.doc.row_at(first);
                }
            } else {
                slot.doc = Doc::default();
            }
        }
        self.width = width;
        self.choice = None;
    }

    /// Lays an entry out if it is not, or not any more.
    pub(super) fn ready(&mut self, pane: &Pane, at: usize) {
        let first = usize::from(pane.older);
        let entry = at.checked_sub(first).and_then(|n| pane.entries.get(n));
        let live = pane.started.is_some() && at.saturating_add(2) == self.slots.len();
        let Some(slot) = self.slots.get_mut(at) else {
            return;
        };
        let width = self.width;
        match entry {
            Some(Entry::Reply { body, .. }) => slot.reply(body, width, live),
            Some(Entry::Said { body, files, .. }) => {
                if !slot.holds(body) {
                    let whole = self.more.contains(&(slot.key, None));
                    slot.doc = plain::said(body, files, width.saturating_sub(3), whole);
                    slot.raw = Some(body.clone());
                    slot.done = true;
                }
            }
            Some(Entry::Steps { steps, open, .. }) => {
                let print = print(steps, *open);
                if !slot.done || slot.print != print {
                    let more = |step| self.more.contains(&(slot.key, Some(step)));
                    slot.doc = steps::steps(steps, *open, width, &more);
                    slot.print = print;
                    slot.folds = folds(steps, *open);
                    slot.done = true;
                }
            }
            Some(entry) if !slot.done => {
                slot.doc = plain::aside(entry, width);
                slot.done = true;
            }
            None if !slot.done && slot.key == Key::Older => {
                let words = slot.doc.say("↑ Earlier messages", Style::FAINT);
                slot.doc.row(&[words], Kind::Text, false);
                slot.done = true;
            }
            _ => {}
        }
    }

    /// The row that says how long the turn runs.
    pub(super) fn working(&mut self, words: &str) {
        let Some(slot) = self.slots.last_mut().filter(|s| s.key == Key::Working) else {
            return;
        };
        if slot.done && slot.doc.text == words {
            return;
        }
        slot.doc = Doc::default();
        let words = slot.doc.say(words, Style::MUTED);
        let row = [
            Piece {
                show: Show::Spin,
                ..Piece::source(0, 0, Style::ACCENT)
            },
            Piece::fill(' ', 1, Style::PLAIN),
            words,
        ];
        slot.doc.row(&row, Kind::Text, false);
        slot.done = true;
    }

    /// Points at the message that is under the pointer now.
    pub(crate) fn follow(&mut self) {
        let Some((_, y)) = self.pointer else { return };
        let mut shown = self.shown.iter();
        self.pointed = shown.find(|s| s.y == y).map(|s| s.slot);
    }

    /// What a click on this row does.
    pub(super) fn press_at(&self, slot: usize, row: usize) -> Option<(Key, Press)> {
        let slot = self.slots.get(slot)?;
        let mut presses = slot.doc.presses.iter();
        let found = presses.find(|(at, _)| *at == row)?;
        Some((slot.key, found.1))
    }

    pub(super) fn entry(pane: &Pane, slot: usize) -> Option<&Entry> {
        let at = slot.checked_sub(usize::from(pane.older))?;
        pane.entries.get(at)
    }
}
