//! The box a message is written in, the line under it, and the card that
//! replaces it when the agent asks for something.
//!
//! A key that a part here used gives `Some`: `Act::Redraw` when there is
//! nothing more to do. `None` means the key is free for `app`. What writes in
//! the box gives `Act::Say` when it does not fit.
mod ask;
mod edit;
mod extras;
mod field;
mod keys;
mod line;
mod mouse;
mod paste;
mod text;
mod wrap;

#[cfg(test)]
mod pictures;
#[cfg(test)]
mod tests;

pub use edit::{Full, Memory, Step};
pub use keys::line_key;
pub use mouse::{mouse, wheel, word};
pub use paste::{paste, path};

use crate::{
    act::Act,
    draw::{Area, Canvas, Look},
    model::{Pane, State},
};
use crossterm::event::KeyEvent;

/// Lines it needs at this width on a screen this high.
pub fn height(pane: &Pane, width: u16, screen: u16) -> u16 {
    let width = Area::new(0, 0, width, 1).column().w;
    let foot = line::height(pane, width, screen);
    let above = if pane.ask.is_some() {
        ask::height(pane, width, screen)
    } else {
        field::height(pane, width, screen).saturating_add(extras::height(pane, screen))
    };
    above.saturating_add(foot)
}

pub fn draw(canvas: &mut Canvas, area: Area, pane: &Pane, focus: bool, look: &Look) {
    let screen = canvas.area.h;
    // In line with the conversation above.
    let area = area.column();
    let foot = line::height(pane, area.w, screen).min(area.h);
    let (above, below) = area.top(area.h.saturating_sub(foot));
    if pane.ask.is_some() {
        ask::draw(canvas, above, pane, focus, look);
    } else {
        let (small, field) = above.top(extras::height(pane, screen));
        extras::draw(canvas, small, pane, look);
        field::draw(canvas, field, pane, focus, look);
    }
    line::draw(canvas, below, pane, look);
}

pub fn key(pane: &mut Pane, key: KeyEvent) -> Option<Act> {
    if pane.ask.is_some() {
        ask::key(pane, key)
    } else {
        keys::key(pane, key)
    }
}

/// Whether the person has seen all of what is asked now. `app` checks this
/// before it carries out `Act::Permission` or `Act::Trust`.
pub fn may_allow(pane: &Pane) -> bool {
    ask::may_allow(pane)
}

/// Writes at the cursor, in place of the `@`, `$` or `/` word before it.
#[expect(
    clippy::unnecessary_wraps,
    reason = "every way into the box answers alike"
)]
pub fn put(pane: &mut Pane, words: &str) -> Option<Act> {
    let from = keys::mention(&pane.write).unwrap_or(pane.write.at);
    Some(told(pane.write.replace(from, words)))
}

/// Writes at the cursor. For a pasted path that turned out to be no file.
#[expect(
    clippy::unnecessary_wraps,
    reason = "every way into the box answers alike"
)]
pub fn insert(pane: &mut Pane, words: &str) -> Option<Act> {
    Some(told(pane.write.insert(words)))
}

/// Puts a message above what is written, as a quote to answer.
#[expect(
    clippy::unnecessary_wraps,
    reason = "every way into the box answers alike"
)]
pub fn quote(pane: &mut Pane, words: &str) -> Option<Act> {
    let mut lines: String = words.trim().lines().fold(String::new(), |out, line| {
        out + "> " + line.trim_end() + "\n"
    });
    lines.push('\n');
    pane.write.go(Step::Last, false);
    if !pane.write.text.is_empty() && !pane.write.text.ends_with('\n') {
        lines.insert(0, '\n');
    }
    Some(told(pane.write.insert(&lines)))
}

/// Everything in the box, which is empty afterwards.
pub fn take(pane: &mut Pane) -> (String, Vec<String>) {
    let write = std::mem::take(&mut pane.write);
    // The rows on the screen are the same until the next drawing.
    pane.write.memory.view = write.memory.view;
    (write.text, write.files)
}

fn told(done: Result<(), Full>) -> Act {
    match done {
        Ok(()) => Act::Redraw,
        Err(Full(size)) => Act::Say(format!(
            "That makes {} KB. A message can hold {} KB, so attach it as a file.",
            size.div_ceil(1024),
            omarchycode::MAX_PROMPT_BYTES / 1024
        )),
    }
}

fn working(pane: &Pane) -> bool {
    pane.started.is_some() || pane.card.state == State::Working
}

/// Nothing was said yet, so everything can still be chosen.
fn fresh(pane: &Pane) -> bool {
    pane.entries.is_empty() && !pane.older && !working(pane)
}

/// Where each row of `text` starts and ends at a width.
pub fn rows(text: &str, room: usize) -> impl Iterator<Item = (usize, usize)> {
    wrap::rows(text, room)
        .into_iter()
        .map(|row| (row.start, row.end))
}
