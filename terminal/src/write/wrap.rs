//! Breaks text into rows of a width, and finds places in them.
use super::text::{before, each, width};

/// One row on the screen: a byte range of the text.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Row {
    pub start: usize,
    pub end: usize,
    /// The text goes on in the next row without a line end.
    pub soft: bool,
}

/// The rows of `text`, broken after a space where there is one. There is
/// always at least one row, and together they hold every byte but the line
/// ends. Spaces at the end of a row may reach over its width.
pub fn rows(text: &str, room: usize) -> Vec<Row> {
    let room = room.max(1);
    let mut out = Vec::new();
    let mut start = 0_usize;
    for line in text.split('\n') {
        break_line(line, start, room, &mut out);
        start = start.saturating_add(line.len()).saturating_add(1);
    }
    out
}

fn break_line(line: &str, offset: usize, room: usize, out: &mut Vec<Row>) {
    let mut row = |from: usize, to: usize, soft| {
        out.push(Row {
            start: offset.saturating_add(from),
            end: offset.saturating_add(to),
            soft,
        });
    };
    let (mut start, mut used) = (0_usize, 0_usize);
    // The place after the last space, and the columns up to it.
    let mut gap: Option<(usize, usize)> = None;
    for (at, c) in each(line) {
        let wide = width(c);
        let space = c.chars().all(char::is_whitespace);
        let over = |used: usize| used.saturating_add(wide) > room && !space;
        if over(used)
            && let Some((cut, done)) = gap.take()
        {
            row(start, cut, true);
            start = cut;
            used = used.saturating_sub(done);
        }
        // A word longer than a row breaks where the row is full.
        if over(used) && at > start {
            row(start, at, true);
            start = at;
            used = 0;
        }
        used = used.saturating_add(wide);
        if space {
            gap = Some((at.saturating_add(c.len()), used));
        }
    }
    row(start, line.len(), false);
}

/// The row `at` is in. A place between two rows of one line is in the second.
pub fn row_of(rows: &[Row], at: usize) -> usize {
    rows.partition_point(|row| row.start <= at)
        .saturating_sub(1)
}

/// Columns before `at` in its row.
pub fn column_of(text: &str, row: Row, at: usize) -> usize {
    width(text.get(row.start..at).unwrap_or_default())
}

/// The place in a row nearest to a column, never past what the row shows.
pub fn at_column(text: &str, row: Row, column: usize) -> usize {
    let line = text.get(row.start..row.end).unwrap_or_default();
    let mut used = 0_usize;
    for (at, c) in each(line) {
        let wide = width(c);
        if used.saturating_add(wide.div_ceil(2)) > column {
            return row.start.saturating_add(at);
        }
        used = used.saturating_add(wide);
    }
    last(text, row)
}

/// The last place that is still shown in this row.
pub fn last(text: &str, row: Row) -> usize {
    if row.soft {
        before(text, row.end).max(row.start)
    } else {
        row.end
    }
}
