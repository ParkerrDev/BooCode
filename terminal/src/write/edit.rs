//! Changes to what is being written, and back again.
use super::{
    text::{
        before, chunk_start, clean, head, line_end, line_start, next, settle, tail, word_end,
        word_start,
    },
    wrap::{Row, at_column, column_of, last, row_of, rows},
};
use crate::{draw::Area, model::Write};
use omarchycode::MAX_PROMPT_BYTES;
use std::cell::Cell;

/// Steps that can be undone, and the bytes they may hold together.
const STEPS: usize = 1000;
const HELD: usize = 1024 * 1024;

/// One change: `out` stood at `at` and `put` took its place.
#[derive(Clone, Debug, Default)]
struct Change {
    at: usize,
    out: String,
    put: String,
    cursor: usize,
    mark: Option<usize>,
    /// Single letters that may still grow into a word.
    typed: bool,
}

/// What the last drawing showed, so keys and the mouse can follow the rows a
/// person sees. A drawing only borrows the pane, so it is written in a cell.
#[derive(Clone, Copy, Debug, Default)]
pub struct View {
    /// Where the text is on the screen.
    pub area: Area,
    /// The first row shown.
    pub top: usize,
}

/// How much of a request a person has had before them.
#[derive(Clone, Copy, Debug, Default)]
pub struct Read {
    /// Names the request and the width it was broken at.
    pub key: u64,
    pub top: usize,
    /// Lines shown so far, from the first without a gap.
    pub seen: usize,
    pub lines: usize,
    pub page: usize,
    pub area: Area,
}

/// Undo, and what was last drawn.
#[derive(Clone, Debug, Default)]
pub struct Memory {
    past: Vec<Change>,
    future: Vec<Change>,
    /// The column that up and down keep to.
    column: Option<usize>,
    /// Where a drag began.
    pub drag: Option<usize>,
    pub view: Cell<View>,
    pub read: Cell<Read>,
    /// The answer the keys are on, and the request it is for.
    pub choice: Option<(u64, usize)>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    Left,
    Right,
    WordLeft,
    WordRight,
    /// The row a person sees.
    Home,
    End,
    /// The whole line, however many rows it takes.
    LineStart,
    LineEnd,
    Up,
    Down,
    First,
    Last,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cut {
    Left,
    Right,
    WordLeft,
    WordRight,
    /// Back over all that is not a space.
    Chunk,
    LineStart,
    LineEnd,
}

/// It would be longer than a message may be.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Full(pub usize);

impl Write {
    /// The cursor and the mark on characters of the text, whoever set them.
    pub fn settle(&mut self) {
        self.at = settle(&self.text, self.at);
        self.mark = self.mark.map(|mark| settle(&self.text, mark));
    }

    /// The selected bytes, if any.
    pub fn chosen(&self) -> Option<(usize, usize)> {
        let mark = settle(&self.text, self.mark?);
        let at = settle(&self.text, self.at);
        (mark != at).then_some((mark.min(at), mark.max(at)))
    }

    pub fn chosen_text(&self) -> Option<&str> {
        let (from, to) = self.chosen()?;
        self.text.get(from..to)
    }

    /// Puts `words` in place of a range, as one step that can be undone.
    fn change(&mut self, (from, to): (usize, usize), words: &str, typed: bool) -> Result<(), Full> {
        let out = self.text.get(from..to).unwrap_or_default().to_owned();
        let size = self.text.len().saturating_sub(out.len());
        let size = size.saturating_add(words.len());
        if size > MAX_PROMPT_BYTES && words.len() > out.len() {
            return Err(Full(size));
        }
        if out.is_empty() && words.is_empty() {
            self.mark = None;
            return Ok(());
        }
        let step = Change {
            at: from,
            out,
            put: words.to_owned(),
            cursor: self.at,
            mark: self.mark,
            typed,
        };
        self.text = [head(&self.text, from), words, tail(&self.text, to)].concat();
        self.at = settle(&self.text, from.saturating_add(words.len()));
        self.mark = None;
        self.memory.column = None;
        self.memory.keep(step);
        Ok(())
    }

    /// Writes at the cursor, over what is selected.
    pub fn insert(&mut self, words: &str) -> Result<(), Full> {
        self.settle();
        let place = self.chosen().unwrap_or((self.at, self.at));
        self.change(place, &clean(words), false)
    }

    /// One typed letter. Letters of one word are undone together.
    pub fn letter(&mut self, c: char) -> Result<(), Full> {
        self.settle();
        let chosen = self.chosen();
        let place = chosen.unwrap_or((self.at, self.at));
        self.change(place, c.encode_utf8(&mut [0; 4]), chosen.is_none())
    }

    /// Writes over a range, for a name picked from a list.
    pub fn replace(&mut self, from: usize, words: &str) -> Result<(), Full> {
        self.settle();
        let from = settle(&self.text, from).min(self.at);
        self.change((from, self.at), &clean(words), false)
    }

    pub fn cut(&mut self, what: Cut) {
        self.settle();
        let (text, at) = (&self.text, self.at);
        let place = self.chosen().unwrap_or_else(|| match what {
            Cut::Left => (before(text, at), at),
            Cut::Right => (at, next(text, at)),
            Cut::WordLeft => (word_start(text, at), at),
            Cut::WordRight => (at, word_end(text, at)),
            Cut::Chunk => (chunk_start(text, at), at),
            // At the start of a line it takes the line end, as in most editors.
            Cut::LineStart if line_start(text, at) == at => (before(text, at), at),
            Cut::LineStart => (line_start(text, at), at),
            Cut::LineEnd if line_end(text, at) == at => (at, next(text, at)),
            Cut::LineEnd => (at, line_end(text, at)),
        });
        // Taking text away always fits.
        let _fits = self.change(place, "", false);
    }

    /// Moves the cursor, and takes the selection along when `select`.
    pub fn go(&mut self, step: Step, select: bool) {
        self.settle();
        let chosen = self.chosen();
        let column = self.memory.column.take();
        if select {
            self.mark = self.mark.or(Some(self.at));
        } else {
            self.mark = None;
            // Left and right only leave a selection, at the side they name.
            if let Some((from, to)) = chosen
                && matches!(step, Step::Left | Step::Right)
            {
                self.at = if step == Step::Left { from } else { to };
                return;
            }
        }
        let (text, at) = (&self.text, self.at);
        self.at = match step {
            Step::Left => before(text, at),
            Step::Right => next(text, at),
            Step::WordLeft => word_start(text, at),
            Step::WordRight => word_end(text, at),
            Step::LineStart => line_start(text, at),
            Step::LineEnd => line_end(text, at),
            Step::First => 0,
            Step::Last => text.len(),
            Step::Home | Step::End | Step::Up | Step::Down => return self.go_row(step, column),
        };
    }

    fn go_row(&mut self, step: Step, column: Option<usize>) {
        let rows = self.rows();
        let index = row_of(&rows, self.at);
        let Some(row) = rows.get(index).copied() else {
            return;
        };
        if step == Step::Home {
            self.at = row.start;
            return;
        }
        if step == Step::End {
            self.at = last(&self.text, row);
            return;
        }
        let column = column.unwrap_or_else(|| column_of(&self.text, row, self.at));
        let other = match step {
            Step::Up => index.checked_sub(1),
            _ => index.checked_add(1),
        };
        match other.and_then(|n| rows.get(n)) {
            Some(row) => {
                self.at = at_column(&self.text, *row, column);
                self.memory.column = Some(column);
            }
            None if step == Step::Up => self.at = 0,
            None => self.at = self.text.len(),
        }
    }

    /// The rows as last drawn.
    pub fn rows(&self) -> Vec<Row> {
        let wide = usize::from(self.memory.view.get().area.w);
        rows(&self.text, if wide == 0 { 78 } else { wide })
    }

    pub fn undo(&mut self) -> bool {
        let Some(step) = self.memory.past.pop() else {
            return false;
        };
        let from = (step.at, step.put.as_str());
        if !self.swap(from, &step.out) {
            return self.lost();
        }
        (self.at, self.mark) = (step.cursor, step.mark);
        self.memory.future.push(step);
        true
    }

    pub fn redo(&mut self) -> bool {
        let Some(step) = self.memory.future.pop() else {
            return false;
        };
        if !self.swap((step.at, step.out.as_str()), &step.put) {
            return self.lost();
        }
        self.at = settle(&self.text, step.at.saturating_add(step.put.len()));
        self.mark = None;
        self.memory.past.push(step);
        true
    }

    /// Exchanges words at a place, if they are what is expected there.
    fn swap(&mut self, (at, old): (usize, &str), new: &str) -> bool {
        let end = at.saturating_add(old.len());
        if self.text.get(at..end) != Some(old) {
            return false;
        }
        self.text = [head(&self.text, at), new, tail(&self.text, end)].concat();
        self.memory.column = None;
        if let Some(step) = self.memory.past.last_mut() {
            step.typed = false;
        }
        true
    }

    /// The text was changed from outside, so no step fits it any more.
    fn lost(&mut self) -> bool {
        self.memory.past.clear();
        self.memory.future.clear();
        false
    }
}

impl Memory {
    /// Something was written here since the box was last emptied by sending.
    pub fn known(&self) -> bool {
        !self.past.is_empty() || !self.future.is_empty()
    }

    fn keep(&mut self, step: Change) {
        self.future.clear();
        if let Some(open) = self.past.last_mut()
            && open.grows(&step)
        {
            open.put.push_str(&step.put);
            return;
        }
        self.past.push(step);
        let mut held: usize = self.past.iter().map(Change::size).sum();
        while self.past.len() > STEPS || held > HELD {
            let Some(first) = self.past.first() else {
                return;
            };
            held = held.saturating_sub(first.size());
            self.past.remove(0);
        }
    }
}

impl Change {
    fn size(&self) -> usize {
        self.out.len().saturating_add(self.put.len())
    }

    /// The next letter of the same word, or the space after it.
    fn grows(&self, next: &Self) -> bool {
        let end = self.at.saturating_add(self.put.len());
        let rested = self.put.ends_with(char::is_whitespace);
        self.typed
            && next.typed
            && next.at == end
            && next.cursor == end
            && next.mark.is_none()
            && (!rested || next.put.starts_with(char::is_whitespace))
    }
}
