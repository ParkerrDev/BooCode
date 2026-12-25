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

/// Columns around the text: the edges, a margin and a place for the cursor
/// after a full row.
const SIDES: u16 = 5;
/// On a screen this high there is room for air.
const AIRY: u16 = 20;
/// Lines a long notice may take.
const NOTICE: usize = 3;

/// Rows of text the box may show: with its edges about a third of the screen.
fn most(screen: u16) -> u16 {
    (screen / 3).saturating_sub(2).max(1)
}

fn rows(write: &Write, room: u16) -> Vec<Row> {
    super::wrap::rows(&write.text, usize::from(room))
}

/// A notice that is too long for the edge below, in lines of its own.
fn notice(pane: &Pane, width: u16) -> Vec<String> {
    let words = &pane.notice;
    if columns(words) <= width.saturating_sub(6) {
        return Vec::new();
    }
    let room = usize::from(width.saturating_sub(4));
    let rows = super::rows(words, room).take(NOTICE);
    rows.filter_map(|(from, to)| Some(words.get(from..to)?.trim_end().to_owned()))
        .collect()
}

/// What the box has besides the text.
struct Around {
    files: u16,
    gap: u16,
    notice: Vec<String>,
}

fn around(pane: &Pane, width: u16, screen: u16) -> Around {
    Around {
        files: u16::from(!pane.write.files.is_empty()),
        gap: u16::from(screen >= AIRY),
        notice: notice(pane, width),
    }
}

impl Around {
    fn said(&self) -> u16 {
        u16::try_from(self.notice.len()).unwrap_or_default()
    }

    /// Lines it takes with the tools and the edges.
    fn high(&self) -> u16 {
        let own = self.files.saturating_add(self.gap);
        own.saturating_add(self.said()).saturating_add(3)
    }
}

pub fn height(pane: &Pane, width: u16, screen: u16) -> u16 {
    let count = rows(&pane.write, width.saturating_sub(SIDES)).len();
    let count = u16::try_from(count).unwrap_or(u16::MAX);
    let around = around(pane, width, screen).high();
    count.clamp(1, most(screen)).saturating_add(around)
}

/// Brighter while the keys go here.
pub fn edge(focus: bool, look: &Look) -> Ink {
    Ink::new(if focus { look.muted } else { look.line })
}

pub fn draw(canvas: &mut Canvas, area: Area, pane: &Pane, focus: bool, look: &Look) {
    let edge = edge(focus, look);
    let inner = canvas.frame(area, "", edge).inside(1, 0);
    let around = around(pane, area.w, canvas.area.h);
    if fresh(pane) && pane.queue.is_empty() {
        let top = area.line(0).inside(2, 0);
        super::line::places(canvas, top, pane, look);
    }
    // A box that is cut short keeps the text and the tools.
    let whole = area.h > around.high();
    let extra = |lines: u16| if whole { lines } else { 0 };
    let tools = u16::from(inner.h >= 2);
    let (rest, last) = inner.top(inner.h.saturating_sub(tools));
    super::line::draw(canvas, last.top(tools).0, pane, look);
    let (files, rest) = rest.top(extra(around.files));
    if files.h > 0 {
        super::extras::files(canvas, files, &pane.write.files, look);
    }
    let low = extra(around.gap.saturating_add(around.said()));
    let (place, below) = rest.top(rest.h.saturating_sub(low));
    for (at, words) in (0..below.h).zip(&around.notice) {
        canvas.put(below.line(at), words, Ink::new(look.text));
    }
    let count = text(canvas, place, pane, focus, look);
    let bottom = area.line(area.h.saturating_sub(1)).inside(2, 0);
    let room = if count.is_empty() {
        bottom
    } else {
        let x = canvas.put_right(bottom, &count, Ink::new(look.muted));
        bottom.left(x.saturating_sub(bottom.x)).0
    };
    if !pane.notice.is_empty() && around.notice.is_empty() {
        canvas.put(room, &format!(" {} ", pane.notice), Ink::new(look.text));
    }
}

/// The words, and the cursor in them. Returns which row it is on when not all
/// of them fit.
fn text(canvas: &mut Canvas, place: Area, pane: &Pane, focus: bool, look: &Look) -> String {
    let place = place.left(place.w.saturating_sub(1)).0;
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
    if focus && place.h > 0 {
        let row = rows.get(here).copied().unwrap_or_default();
        let column = column_of(&write.text, row, at).min(usize::from(place.w));
        let x = place.x.saturating_add(u16::try_from(column).unwrap_or(0));
        let line = u16::try_from(here.saturating_sub(top)).unwrap_or(0);
        canvas.cursor = Some((x, place.y.saturating_add(line)));
    }
    if rows.len() > count {
        format!(" {} of {} ", here.saturating_add(1), rows.len())
    } else {
        String::new()
    }
}

/// The first row shown: as before, moved only as far as the cursor needs.
fn top(before: usize, here: usize, (shown, all): (usize, usize)) -> usize {
    let low = here.saturating_add(1).saturating_sub(shown);
    let most = all.saturating_sub(shown);
    before.clamp(low, here.max(low)).min(most)
}

fn hint(pane: &Pane, room: u16) -> &'static str {
    let [long, short] = if working(pane) {
        ["Write a follow-up, it waits for this turn", "Follow up"]
    } else {
        [
            "Ask anything. @ files, $ skills, / commands",
            "Ask anything",
        ]
    };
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
