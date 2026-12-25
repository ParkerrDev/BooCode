//! Pages that take the whole screen: usage and changes.
mod chart;
mod diff;
mod digits;
#[path = "../../assets/figures.rs"]
mod figures;
mod review;
#[cfg(test)]
mod tests;
mod usage;

use crate::{
    act::Act,
    draw::{Area, Canvas, Ink, Look, columns},
    model::Page,
};
use crossterm::event::KeyCode;
use std::cell::Cell;

/// What was used in the last days, as `Store::usage_statistics` counts it.
#[derive(Clone, Debug, Default)]
pub struct Usage {
    /// 1, 7, 30 or 90. Zero until it was read.
    pub days: u32,
    /// `Statistics::periods` as they are: `2026-12-13` or `2026-12-13 14:00`.
    pub periods: Vec<String>,
    /// By program: `ProviderTotals`.
    pub programs: Vec<Used>,
    /// By model: `ModelTotals`.
    pub models: Vec<Used>,
    pub threads: u64,
    pub replies: u64,
    /// `Statistics::tokens`, by kind.
    pub kinds: Kinds,
    pub meters: Vec<crate::model::Meter>,
    /// What else is known of an account: `("Codex", "Offline")`.
    pub notes: Vec<(String, String)>,
    /// Tokens instead of cost. The page changes this itself, and the rest.
    pub tokens: bool,
    /// The day the keys are on, counted from the newest.
    pub at: Option<usize>,
    pub top: usize,
    /// Lines below what fits, when it was last drawn.
    pub below: Cell<u16>,
}

#[derive(Clone, Debug, Default)]
pub struct Used {
    /// `Claude Code`, or the model's name with its number.
    pub name: String,
    /// The program it belongs to, which gives it its color.
    pub program: String,
    /// Nothing when no price was reported.
    pub cost: Option<f64>,
    pub tokens: u64,
    /// Cost and tokens, in the order of `Usage::periods`.
    pub series: Vec<(f64, u64)>,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Kinds {
    pub input: u64,
    pub cached: u64,
    pub written: u64,
    pub output: u64,
}

/// A diff to read.
#[derive(Clone, Debug, Default)]
pub struct Changes {
    pub title: String,
    pub files: Vec<crate::model::Changed>,
    pub diff: String,
    /// The file that is read, in the order of `files`.
    pub at: usize,
    pub top: usize,
    /// Lines the diff had when it was last drawn, and how many of them fit.
    pub high: Cell<(usize, usize)>,
}

pub use review::{draw as draw_changes, key as changes_key};
pub use usage::{draw as draw_usage, key as usage_key};

/// A key and what it does, which can be clicked too.
struct Hint(&'static str, &'static str, Option<KeyCode>);

/// The keys of a page along its last line, as many as there is room for.
fn hints(canvas: &mut Canvas, line: Area, all: &[Hint], look: &Look) {
    let mut room = line;
    for Hint(key, words, code) in all {
        let need = columns(key)
            .saturating_add(columns(words))
            .saturating_add(1);
        if need > room.w {
            break;
        }
        let (own, rest) = room.left(need);
        let end = canvas.put(own, key, Ink::new(look.text));
        let after = own.left(end.saturating_sub(own.x).saturating_add(1)).1;
        canvas.put(after, words, Ink::new(look.muted));
        if let Some(code) = code {
            canvas.zone(own, Act::Press(*code));
        }
        room = rest.left(3).1;
    }
}

/// One of a few choices that stand side by side. Returns what is right of it.
fn choice(canvas: &mut Canvas, room: Area, (words, on): (&str, bool), look: &Look) -> Area {
    let (own, rest) = room.left(columns(words).saturating_add(2));
    let ink = Ink::new(if on { look.text } else { look.muted });
    let ink = if on { ink.bold().under() } else { ink };
    canvas.put(own.left(1).1, words, ink);
    rest
}

/// The way back and the name of the page. Returns what is right of them.
fn back(canvas: &mut Canvas, line: Area, name: &str, look: &Look) -> Area {
    canvas.put(line, "‹", Ink::new(look.muted));
    let words = line.left(2).1;
    let end = canvas.put(words, name, Ink::new(look.text).bold());
    let (own, rest) = line.left(end.saturating_sub(line.x));
    canvas.zone(own, Act::Page(Page::Threads));
    rest
}

/// The outline of a card, with its name in the upper edge.
fn card(canvas: &mut Canvas, area: Area, name: &str, look: &Look) {
    canvas.frame(area, "", Ink::new(look.line));
    if !name.is_empty() && area.h > 1 {
        let edge = area.line(0).inside(2, 0);
        canvas.put(edge, &format!(" {name} "), Ink::new(look.text).bold());
    }
}
