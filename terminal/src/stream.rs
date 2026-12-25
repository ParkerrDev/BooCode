//! One conversation: its title line, messages, folded tool calls and the turn
//! that runs.
//!
//! The engine keeps a `Cache` for every pane. After each frame it writes what
//! `draw` returned to `pane.back`, and it carries out:
//! - `Act::Scroll(rows)`: adds them to `pane.back`, up is positive;
//! - `Act::Latest`: sets `pane.back` to zero;
//! - `Act::More`: calls `Cache::more`;
//! - the mouse: `press`, `drag`, then `selects` tells a drag from a click.
mod blocks;
mod cache;
mod clean;
mod code;
mod doc;
mod empty;
mod inline;
mod keys;
mod lines;
mod paint;
mod plain;
mod scroll;
mod select;
mod steps;
mod table;
#[cfg(test)]
mod tests;
mod title;
mod wrap;

pub use cache::Cache;
pub use keys::key;

use crate::{
    draw::{Area, Canvas, Look},
    model::Pane,
};
use std::time::Instant;

/// What a frame is drawn from.
pub struct View<'a> {
    pub pane: &'a Pane,
    pub look: &'a Look,
    pub beat: usize,
    /// The time, for how long the turn runs.
    pub now: Option<Instant>,
    /// The keys go to this conversation.
    pub focused: bool,
    /// The list at the left and the panel at the right can be seen.
    pub sides: (bool, bool),
}

/// Draws the conversation and returns how many rows are below the view.
pub fn draw(canvas: &mut Canvas, area: Area, view: &View<'_>, cache: &mut Cache) -> usize {
    let inner = area.column();
    title::draw(canvas, area.line(0), view);
    let (_, body) = inner.top(if area.h >= 10 { 2 } else { 1 });
    if body.w == 0 || body.h == 0 {
        return view.pane.back;
    }
    cache.sync(view.pane, body.w);
    cache.working(&working(view));
    cache.keep_folds(view.pane);
    if empty::draw(canvas, body, view) {
        cache.shown.clear();
        return 0;
    }
    let back = cache.place(view.pane, usize::from(body.h));
    paint::rows(canvas, body, view, cache);
    paint::codes(canvas, body, view.look, cache);
    if back > 0 {
        paint::latest(canvas, body, view.look, cache.fresh);
    }
    back
}

/// `Working 1m 12s`, or that it waits for the person.
fn working(view: &View<'_>) -> String {
    if view.pane.ask.is_some() {
        return "Waiting for your answer".to_owned();
    }
    let seconds = match (view.now, view.pane.started) {
        (Some(now), Some(started)) => now.saturating_duration_since(started).as_secs(),
        _ => 0,
    };
    let (minutes, rest) = (seconds / 60, seconds % 60);
    match minutes {
        0 => format!("Working {rest}s"),
        1..=59 => format!("Working {minutes}m {rest}s"),
        _ => format!("Working {}h {}m", minutes / 60, minutes % 60),
    }
}
