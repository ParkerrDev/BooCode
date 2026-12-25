//! Boxes over the screen: the palette, choices, menus, keys and settings. All
//! of them are searched, moved through and chosen from in the same way.
//!
//! `app` opens one with `Sheet::new` or a function of `rows`, and closes it
//! when any act but `Act::Redraw` comes back.
mod draw;
mod find;
mod keys;
mod place;
mod rows;

#[cfg(test)]
mod pictures;
#[cfg(test)]
mod tests;

pub use draw::draw;
pub use keys::{hover, key, paste, wheel};
pub use rows::{access, access_name, commands, keys, menu, queue, rename, shortcut, snooze};

use crate::{
    act::{Act, Over},
    model::Write,
};
use std::cell::Cell;

/// One row to choose from.
#[derive(Clone, Debug)]
pub struct Row {
    pub label: String,
    pub detail: String,
    /// A shortcut or a state, at the right.
    pub hint: String,
    /// Rows of one group stand together under its name.
    pub group: String,
    /// What is chosen now.
    pub on: bool,
    pub act: Act,
}

impl Row {
    pub fn new(label: impl Into<String>, act: Act) -> Self {
        Self {
            label: label.into(),
            detail: String::new(),
            hint: String::new(),
            group: String::new(),
            on: false,
            act,
        }
    }

    pub fn detail(mut self, words: impl Into<String>) -> Self {
        self.detail = words.into();
        self
    }

    pub fn hint(mut self, words: impl Into<String>) -> Self {
        self.hint = words.into();
        self
    }

    pub fn group(mut self, name: impl Into<String>) -> Self {
        self.group = name.into();
        self
    }

    pub fn on(mut self, on: bool) -> Self {
        self.on = on;
        self
    }
}

/// An open box. `app` makes it with the rows it can offer.
#[derive(Clone, Debug)]
pub struct Sheet {
    pub kind: Over,
    pub rows: Vec<Row>,
    /// What was typed. `field` holds the same with its cursor.
    pub find: String,
    /// The chosen row, counted among those that match.
    pub at: usize,
    /// Where it opened, for menus beside what was clicked.
    pub from: Option<(u16, u16)>,
    /// Words at the right of a group's name, such as what is left of its
    /// account: `("Claude", "62% left")`.
    pub notes: Vec<(String, String)>,
    /// The rows are still being read.
    pub busy: bool,
    /// There are more than `rows` holds.
    pub more: bool,
    /// `app` looked for the words itself, so every row matches.
    pub sorted: bool,
    field: Write,
    /// Which rows match, best first, and for how many rows that was found.
    order: Vec<usize>,
    counted: usize,
    spot: Cell<place::Spot>,
}

impl Sheet {
    pub fn new(kind: Over, rows: Vec<Row>) -> Self {
        let mut sheet = Self {
            kind,
            rows: Vec::new(),
            find: String::new(),
            at: 0,
            from: None,
            notes: Vec::new(),
            busy: false,
            more: false,
            sorted: false,
            field: Write::default(),
            order: Vec::new(),
            counted: 0,
            spot: Cell::default(),
        };
        sheet.fill(rows);
        sheet.at = sheet.rows.iter().position(|row| row.on).unwrap_or(0);
        sheet
    }

    pub fn from(mut self, place: Option<(u16, u16)>) -> Self {
        self.from = place;
        self
    }

    #[cfg(test)]
    pub fn notes(mut self, notes: Vec<(String, String)>) -> Self {
        self.notes = notes;
        self
    }

    /// New rows for the same box. The chosen row stays if it is still there.
    pub fn fill(&mut self, rows: Vec<Row>) {
        let before = self.chosen().map(|row| row.act.clone());
        self.rows = rows;
        self.sort();
        let same = |n: &usize| self.rows.get(*n).map(|row| &row.act) == before.as_ref();
        let kept = before
            .as_ref()
            .and_then(|_| self.order.iter().position(same));
        let last = self.order.len().saturating_sub(1);
        self.at = kept.unwrap_or(self.at).min(last);
    }

    /// Finds the rows that match what is typed.
    fn sort(&mut self) {
        self.order = if self.sorted {
            (0..self.rows.len()).collect()
        } else {
            find::order(&self.rows, &self.find)
        };
        self.counted = self.rows.len();
    }

    /// The rows that match, best first.
    fn found(&self) -> impl ExactSizeIterator<Item = &Row> {
        // `rows` can be changed from outside, and then all of them are shown.
        let fits = self.counted == self.rows.len();
        let count = if fits {
            self.order.len()
        } else {
            self.rows.len()
        };
        (0..count).map(move |n| {
            let at = if fits {
                self.order.get(n).copied()
            } else {
                Some(n)
            };
            at.and_then(|at| self.rows.get(at)).unwrap_or(&BLANK)
        })
    }

    pub fn chosen(&self) -> Option<&Row> {
        self.found().nth(self.at)
    }
}

/// Stands in for a row that is gone, which does nothing.
static BLANK: Row = Row {
    label: String::new(),
    detail: String::new(),
    hint: String::new(),
    group: String::new(),
    on: false,
    act: Act::Redraw,
};
