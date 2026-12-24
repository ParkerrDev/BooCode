//! The box itself.
use super::{
    edit::View,
    fresh, keys,
    text::{shown, width},
    working,
    wrap::{Row, column_of, row_of},
};
use crate::{
    draw::{Area, Canvas, Ink, Look, columns},
    model::{Pane, Write},
};

/// Columns around the text: the edges, the sign and a place for the cursor
/// after a full row.
const SIDES: u16 = 6;

/// Rows of text the box may show: with its edges about a third of the screen.
fn most(screen: u16) -> u16 {
    (screen / 3).saturating_sub(2).max(1)
}

fn rows(write: &Write, room: u16) -> Vec<Row> {
    super::wrap::rows(&write.text, usize::from(room))
}

pub fn height(pane: &Pane, width: u16, screen: u16) -> u16 {
    let count = rows(&pane.write, width.saturating_sub(SIDES)).len();
    let count = u16::try_from(count).unwrap_or(u16::MAX);
    count.clamp(1, most(screen)).saturating_add(2)
}

pub fn draw(canvas: &mut Canvas, area: Area, pane: &Pane, focus: bool, look: &Look) {
    let edge = if focus { look.accent } else { look.line };
    let inner = canvas.frame(area, "", Ink::new(edge));
    let (sign, rest) = inner.inside(1, 0).left(2);
    let sign_ink = if focus { look.accent } else { look.muted };
    canvas.put(sign.line(0), "›", Ink::new(sign_ink));
    let place = Area {
        w: area.w.saturating_sub(SIDES),
        ..rest
    };
    let write = &pane.write;
    let rows = rows(write, place.w);
    let at = super::text::settle(&write.text, write.at);
    let here = row_of(&rows, at);
    let count = usize::from(place.h);
    let top = top(write.memory.view.get().top, here, (count, rows.len()));
    write.memory.view.set(View { area: place, top });
    if write.text.is_empty() {
        canvas.put(place.line(0), hint(pane, place.w), Ink::new(look.muted));
    }
    for (line, row) in (0..place.h).zip(rows.iter().skip(top)) {
        row_of_text(canvas, place.line(line), (write, *row), look);
    }
    if rows.len() > count {
        let words = format!(" {} of {} ", here.saturating_add(1), rows.len());
        let bottom = area.line(area.h.saturating_sub(1)).inside(2, 0);
        canvas.put_right(bottom, &words, Ink::new(look.muted));
    }
    if focus && place.h > 0 {
        let row = rows.get(here).copied().unwrap_or_default();
        let column = column_of(&write.text, row, at).min(usize::from(place.w));
        let x = place.x.saturating_add(u16::try_from(column).unwrap_or(0));
        let line = u16::try_from(here.saturating_sub(top)).unwrap_or(0);
        canvas.cursor = Some((x, place.y.saturating_add(line)));
    }
}

/// The first row shown: as before, moved only as far as the cursor needs.
fn top(before: usize, here: usize, (shown, all): (usize, usize)) -> usize {
    let low = here.saturating_add(1).saturating_sub(shown);
    let most = all.saturating_sub(shown);
    before.clamp(low, here.max(low)).min(most)
}

fn hint(pane: &Pane, room: u16) -> &'static str {
    let words = if working(pane) {
        ["Write a follow-up, it waits for this turn", "Follow up"]
    } else if fresh(pane) {
        ["Ask anything, @ for files, / for commands", "Ask anything"]
    } else {
        ["Reply, @ for files, / for commands", "Reply"]
    };
    let [long, short] = words;
    if columns(long) <= room { long } else { short }
}

/// One row, with what is selected and the names of files and skills marked.
fn row_of_text(canvas: &mut Canvas, place: Area, (write, row): (&Write, Row), look: &Look) {
    let chosen = write.chosen().unwrap_or_default();
    let mut at = row.start;
    let mut left = place;
    for end in cuts(write, row, chosen) {
        let Some(words) = write.text.get(at..end) else {
            continue;
        };
        let ink = if at >= chosen.0 && at < chosen.1 {
            Ink::new(look.ground).on(look.text)
        } else if keys::named(&write.text, at) {
            Ink::new(look.accent)
        } else {
            Ink::new(look.text)
        };
        // Spaces at the end of a row may reach over its edge.
        let wide = usize::from(left.w);
        let words = if width(words) > wide {
            words.trim_end()
        } else {
            words
        };
        let next = canvas.put(left, &shown(words), ink);
        left = left.left(next.saturating_sub(left.x)).1;
        at = end;
    }
    let ends = !row.soft && chosen.0 <= row.end && chosen.1 > row.end && left.w > 0;
    if ends {
        // A selected line end is shown as one column.
        canvas.put(left, " ", Ink::new(look.ground).on(look.text));
    }
}

/// Where the look of a row changes, and its end.
fn cuts(write: &Write, row: Row, chosen: (usize, usize)) -> Vec<usize> {
    let mut out = vec![chosen.0, chosen.1, row.end];
    let line = write.text.get(row.start..row.end).unwrap_or_default();
    let mut gap = true;
    // Where the word began to end: a comma after a name is not part of it.
    let mut close = None;
    for (n, c) in line.char_indices() {
        let at = row.start.saturating_add(n);
        if c.is_whitespace() != gap {
            gap = !gap;
            out.push(at);
            out.extend(close.take());
        }
        close = if ".,:;!?)".contains(c) {
            close.or(Some(at))
        } else {
            None
        };
    }
    out.extend(close);
    out.retain(|at| *at > row.start && *at <= row.end);
    out.sort_unstable();
    out.dedup();
    out
}
