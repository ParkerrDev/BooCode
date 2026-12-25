//! Selecting by drag. What is copied is the text as it was written: lines
//! that only wrapped are one line, and marks that were drawn are left out.
use super::{
    cache::{Cache, Key, Shown},
    doc::{Doc, Kind, Piece, Row, Show, glyphs, large, part},
};
use crate::{act::Act, model::Pane};

/// A cell of the conversation, wherever it is on the screen now.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct Spot {
    pub slot: usize,
    pub row: usize,
    pub column: u16,
}

/// Both ends, in the order they were made.
#[derive(Clone, Copy, Debug)]
pub struct Choice {
    from: Spot,
    to: Spot,
    /// What the first click took: one cell, a word or a line.
    clicks: u8,
    begun: (Spot, Spot),
}

impl Choice {
    fn ends(&self) -> Option<(Spot, Spot)> {
        let nothing = self.clicks == 1 && self.from == self.to;
        (!nothing).then(|| (self.from.min(self.to), self.from.max(self.to)))
    }

    pub fn slots(&self) -> (usize, usize) {
        (self.from.slot, self.to.slot)
    }

    pub fn moved_to(mut self, from: usize, to: usize) -> Self {
        self.from.slot = from;
        self.to.slot = to;
        self.begun = (self.from, self.to);
        self
    }
}

impl Cache {
    /// The cell under the pointer. Beside or outside the words it is the
    /// nearest one.
    pub fn spot(&self, x: u16, y: u16) -> Option<Spot> {
        let first = self.shown.first()?;
        let shown = self.shown.iter().take_while(|s| s.y <= y).last();
        let column = |s: &Shown| x.saturating_sub(s.x);
        let (shown, column) = match shown {
            Some(s) if s.y == y => (s, column(s)),
            Some(s) => (s, u16::MAX),
            None => (first, 0),
        };
        Some(Spot {
            slot: shown.slot,
            row: shown.row,
            column,
        })
    }

    /// The mouse went down here for the first, second or third time.
    pub fn press(&mut self, x: u16, y: u16, clicks: u8) {
        self.choice = self.spot(x, y).map(|at| {
            let begun = self.around(at, clicks);
            Choice {
                from: begun.0,
                to: begun.1,
                clicks: clicks.max(1),
                begun,
            }
        });
        if let Some(at) = self.choice.map(|c| c.from) {
            self.take(at.slot, at.row);
            self.pointed = Some(at.slot);
        }
    }

    /// The mouse moved with its button down. Above or below the conversation
    /// it also scrolls.
    pub fn drag(&mut self, x: u16, y: u16) -> Option<Act> {
        let at = self.spot(x, y)?;
        let clicks = self.choice?.clicks;
        let (first, last) = self.around(at, clicks);
        let choice = self.choice.as_mut()?;
        let (from, to) = choice.begun;
        (choice.from, choice.to) = if first < from {
            (to, first)
        } else {
            (from, last)
        };
        let above = self.shown.first().is_some_and(|s| y < s.y);
        let below = self.shown.last().is_some_and(|s| y > s.y);
        Some(if above {
            Act::Scroll(1)
        } else if below {
            Act::Scroll(-1)
        } else {
            Act::Redraw
        })
    }

    pub fn clear(&mut self) {
        self.choice = None;
    }

    /// Whether something is selected, so that letting go is not a click.
    pub fn selects(&self) -> bool {
        self.choice.is_some_and(|c| c.ends().is_some())
    }

    /// The selected text.
    pub fn selection(&mut self, pane: &Pane) -> Option<String> {
        let (from, to) = self.choice?.ends()?;
        let words = self.between(pane, from, to);
        (!words.is_empty()).then_some(words)
    }

    /// The columns of a row that are selected.
    pub(super) fn chosen(&self, row: Spot) -> Option<(u16, u16)> {
        let (from, to) = self.choice?.ends()?;
        let place = |s: Spot| (s.slot, s.row);
        let at = place(row);
        if at < place(from) || at > place(to) {
            return None;
        }
        Some((
            if at == place(from) { from.column } else { 0 },
            if at == place(to) {
                to.column.saturating_add(1)
            } else {
                u16::MAX
            },
        ))
    }

    /// The word or the line around a cell.
    fn around(&self, at: Spot, clicks: u8) -> (Spot, Spot) {
        let Some(slot) = self.slots.get(at.slot) else {
            return (at, at);
        };
        match clicks {
            0 | 1 => (at, at),
            2 => word(&slot.doc, at),
            _ => {
                let wraps = |row: usize| slot.doc.rows.get(row).is_some_and(|r| r.wraps);
                let (mut first, mut last) = (at.row, at.row);
                while first.checked_sub(1).is_some_and(wraps) {
                    first = first.saturating_sub(1);
                }
                while wraps(last) {
                    last = last.saturating_add(1);
                }
                let place = |row, column| Spot { row, column, ..at };
                (place(first, 0), place(last, u16::MAX.saturating_sub(1)))
            }
        }
    }

    pub(super) fn between(&mut self, pane: &Pane, from: Spot, to: Spot) -> String {
        let mut out = String::new();
        for at in from.slot..=to.slot {
            self.ready(pane, at);
            let Some(slot) = self.slots.get(at) else {
                break;
            };
            if matches!(slot.key, Key::Older | Key::Working) {
                continue;
            }
            let first = if at == from.slot {
                (from.row, from.column)
            } else {
                (0, 0)
            };
            let last = if at == to.slot {
                (to.row, to.column.saturating_add(1))
            } else {
                (usize::MAX, u16::MAX)
            };
            if !out.is_empty() {
                out.push_str("\n\n");
            }
            taken(&slot.doc, first, last, &mut out);
        }
        out.trim_matches('\n').to_owned()
    }
}

/// The words of a row between two columns.
fn row_words(doc: &Doc, row: &Row, (from, to): (u16, u16), out: &mut String) {
    let mut x = 0_u16;
    let mut room = false;
    let begun = out.len();
    for piece in doc.pieces(row) {
        let width = piece.width(&doc.text);
        let next = x.saturating_add(width);
        let inside = next > from && x < to;
        if piece.show == Show::Source && inside {
            if room && out.len() > begun && !out.ends_with(' ') {
                out.push(' ');
            }
            room = false;
            let words = piece.words(&doc.text);
            let mut at = x;
            for g in glyphs(words) {
                let end = at.saturating_add(g.width);
                if end > from && at < to {
                    out.push_str(part(words, g.from, g.to));
                }
                at = end;
            }
        } else if inside {
            room = copied(doc, *piece, out, room);
        }
        x = next;
    }
}

/// Decoration that stands for something in the text. Says whether there is
/// only room since the last word.
fn copied(doc: &Doc, piece: Piece, out: &mut String, room: bool) -> bool {
    let words = piece.words(&doc.text);
    match piece.show {
        _ if words.is_empty() => return room || piece.blank(),
        Show::Fill(' ', _) if words != "\t" => out.push(' '),
        Show::Fill(c, 1) if words.starts_with('&') => out.push(c),
        _ => out.push_str(words),
    }
    false
}

fn taken(doc: &Doc, first: (usize, u16), last: (usize, u16), out: &mut String) {
    let end = last.0.min(doc.rows.len().saturating_sub(1));
    let table = |row: &Row| row.kind == Kind::Table && row.to > row.from;
    let source = |at: usize| doc.rows.get(at).filter(|r| table(r)).map(|r| r.from);
    let across = source(first.0) != source(end);
    let mut before: Option<(usize, &Row)> = None;
    for at in first.0..=end {
        let Some(row) = doc.rows.get(at) else { break };
        if row.edge {
            continue;
        }
        if across && row.kind == Kind::Table {
            // More than one row of a table: its lines as they were written.
            let new = before.is_none_or(|(_, b)| b.from != row.from || b.kind != Kind::Table);
            if row.to > row.from && new {
                if before.is_some() {
                    out.push('\n');
                }
                out.push_str(part(&doc.text, large(row.from), large(row.to)));
                before = Some((at, row));
            }
            continue;
        }
        if let Some((at, row)) = before {
            out.push_str(joint(doc, at, row));
        }
        let from = if at == first.0 { first.1 } else { 0 };
        let to = if at == last.0 { last.1 } else { u16::MAX };
        row_words(doc, row, (from, to), out);
        before = Some((at, row));
    }
}

/// What was between two rows: nothing in the middle of a long word, a space
/// between two words, and otherwise a line break.
fn joint(doc: &Doc, at: usize, row: &Row) -> &'static str {
    if !row.wraps {
        return "\n";
    }
    let end = doc.pieces(row).iter().rev().find(|p| p.to > p.from);
    let next = doc.start(at.saturating_add(1));
    let (Some(end), Some(next)) = (end, next) else {
        return " ";
    };
    let gap = part(&doc.text, large(end.to), large(next));
    if gap.contains(char::is_whitespace) {
        " "
    } else {
        ""
    }
}

fn word(doc: &Doc, at: Spot) -> (Spot, Spot) {
    let Some(row) = doc.rows.get(at.row) else {
        return (at, at);
    };
    let part_of = |c: char| c.is_alphanumeric() || matches!(c, '_' | '-' | '.' | '/' | '~' | '@');
    let (mut x, mut begin, mut end) = (0_u16, 0_u16, 0_u16);
    // The last letter of the word, without a full stop after it.
    let mut last = None;
    for piece in doc.pieces(row) {
        let source = piece.show == Show::Source;
        let words = if source { piece.words(&doc.text) } else { "" };
        if !source {
            if x > at.column {
                break;
            }
            x = x.saturating_add(piece.width(&doc.text));
            (begin, last) = (x, None);
            continue;
        }
        for g in glyphs(words) {
            let c = part(words, g.from, g.to).chars().next().unwrap_or(' ');
            let next = x.saturating_add(g.width);
            if part_of(c) {
                last = if c == '.' { last } else { Some(x) };
                end = next;
            } else if x > at.column {
                break;
            } else {
                (begin, last) = (next, None);
            }
            x = next;
        }
        if x > at.column && end < x {
            break;
        }
    }
    match last {
        Some(last) if begin <= at.column && at.column <= last.max(end.saturating_sub(1)) => (
            Spot {
                column: begin,
                ..at
            },
            Spot { column: last, ..at },
        ),
        _ => (at, at),
    }
}
