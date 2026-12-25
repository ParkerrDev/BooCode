//! Tables that fit the width: columns shrink and their words wrap, and where
//! that is too tight every row becomes a short list.
use super::{
    doc::{Doc, Kind, Piece, Show, Style, part, small},
    inline::Inline,
    lines::{self, Line},
    wrap::{Margin, lines as broken, wrap},
};

/// Rows that are read at once. A longer table keeps the columns these need.
pub const MOST: usize = 200;
const COLUMNS: usize = 32;
/// A column is not made narrower than this.
const TIGHT: u16 = 8;
/// Columns between two cells: ` │ `.
const APART: u16 = 3;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Side {
    #[default]
    Left,
    Middle,
    Right,
}

/// The columns of a table that goes on.
#[derive(Clone, Debug)]
pub struct Grid {
    widths: Vec<u16>,
    sides: Vec<Side>,
    head: Vec<Vec<Piece>>,
    /// Rows that wrap have a thin line between them.
    ruled: bool,
    stacked: bool,
}

pub struct Table<'a, 'b> {
    pub doc: &'a mut Doc,
    pub margin: Margin<'b>,
    pub room: u16,
    pub open: Option<usize>,
    pub quoted: bool,
}

/// One line of the source as cells.
struct Cells {
    line: Line,
    cells: Vec<Vec<Piece>>,
}

fn sides(words: &str) -> Vec<Side> {
    let words = words.trim().trim_matches('|');
    let side = |cell: &str| match (cell.trim().starts_with(':'), cell.trim().ends_with(':')) {
        (true, true) => Side::Middle,
        (false, true) => Side::Right,
        _ => Side::Left,
    };
    words.split('|').take(COLUMNS).map(side).collect()
}

/// Where the cells of a line are, without the room around them.
fn split(text: &str, from: usize, to: usize) -> Vec<(usize, usize)> {
    let words = part(text, from, to);
    let bare = words.trim_end();
    let end = from.saturating_add(bare.len());
    let mut out = Vec::new();
    let (skip, _) = lines::indent(bare);
    let mut begin = from.saturating_add(skip);
    if part(text, begin, end).starts_with('|') {
        begin = begin.saturating_add(1);
    }
    let (mut code, mut escaped) = (false, false);
    for (n, b) in part(text, begin, end).bytes().enumerate() {
        let at = begin.saturating_add(n);
        if b == b'`' && !escaped {
            code = !code && part(text, at.saturating_add(1), end).contains('`');
        }
        if b == b'|' && !escaped && !code && out.len() < COLUMNS {
            out.push(at);
        }
        escaped = b == b'\\' && !escaped;
    }
    let mut cells = Vec::new();
    for at in out {
        cells.push((begin, at));
        begin = at.saturating_add(1);
    }
    if begin < end {
        cells.push((begin, end));
    }
    let trim = |(from, to): (usize, usize)| {
        let words = part(text, from, to);
        let left = words.len().saturating_sub(words.trim_start().len());
        let from = from.saturating_add(left);
        (from, from.saturating_add(words.trim().len()))
    };
    cells.into_iter().map(trim).collect()
}

fn natural(text: &str, run: &[Piece]) -> u16 {
    let mut most = 0_u16;
    let mut width = 0_u16;
    for piece in run {
        if piece.show == Show::Break {
            width = 0;
        }
        width = width.saturating_add(piece.width(text));
        most = most.max(width);
    }
    most
}

/// The widest a column may be so that all of them fit.
fn cap(widths: &[u16], room: u16) -> u16 {
    let sum = |cap: u16| {
        let widths = widths.iter().map(|w| u32::from(*w.min(&cap)));
        widths.fold(0_u32, u32::saturating_add)
    };
    let mut best = 1;
    let (mut low, mut high) = (1_u16, room);
    while low <= high {
        let middle = low.midpoint(high);
        if sum(middle) <= u32::from(room) {
            best = middle;
            low = middle.saturating_add(1);
        } else {
            high = middle.saturating_sub(1);
        }
    }
    best
}

impl Table<'_, '_> {
    pub fn lay(&mut self, rows: &[Line], grid: Option<Grid>) -> Grid {
        let (grid, body) = if let Some(grid) = grid {
            (grid, rows)
        } else {
            let (head, rest) = rows
                .split_first()
                .map_or((None, rows), |(h, r)| (Some(h), r));
            let (delimiter, rest) = rest
                .split_first()
                .map_or((None, rest), |(d, r)| (Some(d), r));
            let grid = self.measure(head, delimiter, rest);
            if !grid.stacked {
                self.head(&grid, head, delimiter);
            }
            (grid, rest)
        };
        let more = !self.doc.rows.is_empty() && rows.len() == body.len();
        for (n, line) in body.iter().enumerate() {
            let apart = n > 0 || more;
            let cells = self.cells(line, Style::PLAIN);
            if grid.stacked {
                self.stack(&grid, &cells, apart);
            } else {
                if grid.ruled && apart {
                    self.rule(&grid, None);
                }
                self.row(&grid, &cells);
            }
        }
        grid
    }

    fn cells(&mut self, line: &Line, style: Style) -> Cells {
        let (from, _) = lines::quote(&self.doc.text, line);
        let mut cells = Vec::new();
        for (from, to) in split(&self.doc.text, from, line.to) {
            let mut run = Vec::new();
            let Doc { text, links, .. } = &mut *self.doc;
            Inline {
                text,
                out: &mut run,
                links,
                open: self.open.filter(|end| *end == to),
                quoted: self.quoted,
            }
            .read((from, to), (style, 0), 0);
            cells.push(run);
        }
        Cells { line: *line, cells }
    }

    fn measure(&mut self, head: Option<&Line>, delimiter: Option<&Line>, rest: &[Line]) -> Grid {
        let first = head.map(|line| self.cells(line, Style::BOLD).cells);
        let head = first.unwrap_or_default();
        let sides = delimiter.map_or_else(Vec::new, |line| {
            let (from, _) = lines::quote(&self.doc.text, line);
            sides(part(&self.doc.text, from, line.to))
        });
        let links = self.doc.links.len();
        let mut widths: Vec<u16> = head.iter().map(|c| natural(&self.doc.text, c)).collect();
        for line in rest {
            let cells = self.cells(line, Style::PLAIN).cells;
            for (width, cell) in widths.iter_mut().zip(&cells) {
                *width = natural(&self.doc.text, cell).max(*width);
            }
        }
        // They are read again when they are drawn.
        self.doc.links.truncate(links);
        let count = u16::try_from(widths.len()).unwrap_or(u16::MAX).max(1);
        let apart = count.saturating_sub(1).saturating_mul(APART);
        let room = self.room.saturating_sub(apart);
        let most = cap(&widths, room);
        let ruled = widths.iter().any(|w| *w > most);
        for width in &mut widths {
            *width = (*width).min(most).max(1);
        }
        Grid {
            widths,
            sides,
            head,
            ruled,
            stacked: ruled && count > 1 && (most < TIGHT || self.room <= apart),
        }
    }

    fn head(&mut self, grid: &Grid, head: Option<&Line>, delimiter: Option<&Line>) {
        if let Some(head) = head {
            let cells = Cells {
                line: *head,
                cells: grid.head.clone(),
            };
            self.row(grid, &cells);
        }
        self.rule(grid, delimiter);
    }

    fn rule(&mut self, grid: &Grid, line: Option<&Line>) {
        let mut row = self.margin.rest.to_vec();
        for (n, width) in grid.widths.iter().enumerate() {
            if n > 0 {
                row.push(Piece::fill('─', 1, Style::LINE));
                row.push(Piece::fill('┼', 1, Style::LINE));
                row.push(Piece::fill('─', 1, Style::LINE));
            }
            row.push(Piece::fill('─', *width, Style::LINE));
        }
        self.push(&row, line, false);
    }

    fn push(&mut self, row: &[Piece], line: Option<&Line>, wraps: bool) {
        self.doc.row(row, Kind::Table, wraps);
        if let (Some(row), Some(line)) = (self.doc.rows.last_mut(), line) {
            row.from = small(line.from);
            row.to = small(line.to);
        }
    }

    fn row(&mut self, grid: &Grid, cells: &Cells) {
        let text = &self.doc.text;
        let widths = grid.widths.iter().enumerate();
        let empty = Vec::new();
        let columns: Vec<Vec<Vec<Piece>>> = widths
            .map(|(n, width)| broken(text, cells.cells.get(n).unwrap_or(&empty), *width))
            .collect();
        let high = columns.iter().map(Vec::len).max().unwrap_or(1);
        for at in 0..high {
            let mut row = self.margin.rest.to_vec();
            for (n, (column, width)) in columns.iter().zip(&grid.widths).enumerate() {
                if n > 0 {
                    row.push(Piece::fill(' ', 1, Style::PLAIN));
                    row.push(Piece::fill('│', 1, Style::LINE));
                    row.push(Piece::fill(' ', 1, Style::PLAIN));
                }
                let words = column.get(at).unwrap_or(&empty);
                let taken = natural(&self.doc.text, words);
                let left = width.saturating_sub(taken);
                let before = match grid.sides.get(n) {
                    Some(Side::Right) => left,
                    Some(Side::Middle) => left / 2,
                    _ => 0,
                };
                row.push(Piece::fill(' ', before, Style::PLAIN));
                row.extend_from_slice(words);
                let after = left.saturating_sub(before);
                row.push(Piece::fill(' ', after, Style::PLAIN));
            }
            row.retain(|p| !matches!(p.show, Show::Fill(_, 0)));
            let wraps = at.saturating_add(1) < high;
            self.push(&row, Some(&cells.line), wraps);
        }
    }

    /// A row as a short list: the name of a column, then what is in it.
    fn stack(&mut self, grid: &Grid, cells: &Cells, apart: bool) {
        if apart {
            self.push(self.margin.rest, None, false);
        }
        let mut hang = self.margin.rest.to_vec();
        hang.push(Piece::fill(' ', 2, Style::PLAIN));
        let begin = self.doc.rows.len();
        for (n, cell) in cells.cells.iter().enumerate() {
            let mut run: Vec<Piece> = grid.head.get(n).cloned().unwrap_or_default();
            for piece in &mut run {
                piece.style = Style::MUTED;
            }
            if !run.is_empty() {
                run.push(Piece::fill(':', 1, Style::MUTED));
                run.push(Piece::fill(' ', 1, Style::MUTED));
            }
            run.extend_from_slice(cell);
            let margin = Margin {
                first: self.margin.rest,
                rest: &hang,
            };
            let room = self.room;
            let used = self.margin.rest.iter();
            let used = used.fold(0_u16, |sum, p| sum.saturating_add(p.width(&self.doc.text)));
            wrap(
                self.doc,
                &run,
                margin,
                (room.saturating_add(used), Kind::Table),
            );
        }
        let last = self.doc.rows.len().saturating_sub(1);
        for (n, row) in self.doc.rows.iter_mut().enumerate().skip(begin) {
            row.from = small(cells.line.from);
            row.to = small(cells.line.to);
            row.wraps = n < last;
        }
    }
}
