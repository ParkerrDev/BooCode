//! Breaks a run of pieces into rows of a given width.
use super::doc::{Doc, Kind, Piece, Show, Style, glyphs, large, small};

/// A place in a run: a piece, and an offset in the text for source pieces.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Place {
    piece: usize,
    at: usize,
}

/// Where a row ends and the next one begins.
struct Reach {
    end: Place,
    next: Option<Place>,
    /// The line went on, it did not end here.
    wraps: bool,
}

/// What is written before the first row and before the others.
#[derive(Clone, Copy, Default)]
pub struct Margin<'a> {
    pub first: &'a [Piece],
    pub rest: &'a [Piece],
}

/// The scan of one row.
struct Scan {
    begin: Place,
    column: u16,
    room: u16,
    /// Whether a line may only break where it is full.
    code: bool,
    gap: Option<Place>,
    /// The last place a line can break: its end and where the next begins.
    seam: Option<(Place, Place)>,
    /// The two letters before, for words with a hyphen.
    before: (char, char),
    wide: bool,
}

impl Scan {
    /// Takes one character in, or says where the row has to end.
    fn take(&mut self, here: Place, width: u16, first: char, bound: bool) -> Option<Reach> {
        let gap = self.gap.take();
        if let Some(gap) = gap.filter(|gap| *gap != self.begin) {
            self.seam = Some((gap, here));
        }
        let hyphen =
            self.before.1 == '-' && self.before.0.is_alphanumeric() && first.is_alphabetic();
        let wide = width == 2;
        let closes = matches!(
            first,
            '、' | '。' | '，' | '．' | '」' | '』' | '）' | '！' | '？' | 'ー'
        );
        let apart = hyphen || ((wide || self.wide) && !closes);
        // Code breaks after a space when there is one near the end.
        let late =
            u32::from(self.column).saturating_mul(3) > u32::from(self.room).saturating_mul(2);
        if self.code && late && self.before.1 == ' ' && first != ' ' {
            self.seam = Some((here, here));
        }
        if apart && gap.is_none() && !bound && !self.code && here != self.begin {
            self.seam = Some((here, here));
        }
        if self.column.saturating_add(width) > self.room && here != self.begin {
            let (end, next) = self.seam.unwrap_or((here, here));
            return Some(Reach {
                end,
                next: Some(next),
                wraps: true,
            });
        }
        self.column = self.column.saturating_add(width);
        self.before = (self.before.1, first);
        self.wide = wide;
        None
    }

    fn space(&mut self, here: Place, width: u16, tab: char) {
        self.gap.get_or_insert(here);
        self.column = self.column.saturating_add(width);
        self.before = (self.before.1, tab);
        self.wide = false;
    }
}

fn start(run: &[Piece], piece: usize) -> Place {
    let at = run.get(piece).map_or(0, |p| large(p.from));
    Place { piece, at }
}

fn reach(text: &str, run: &[Piece], begin: Place, (room, code): (u16, bool)) -> Reach {
    let mut scan = Scan {
        begin,
        column: 0,
        room: room.max(1),
        code,
        gap: None,
        seam: None,
        before: (' ', ' '),
        wide: false,
    };
    for (index, piece) in run.iter().enumerate().skip(begin.piece) {
        let after = start(run, index.saturating_add(1));
        let whole = start(run, index);
        match piece.show {
            Show::Break => {
                return Reach {
                    end: whole,
                    next: (after.piece < run.len()).then_some(after),
                    wraps: false,
                };
            }
            Show::Source => {
                let from = if index == begin.piece {
                    begin.at
                } else {
                    whole.at
                };
                let words = text.get(from..large(piece.to)).unwrap_or_default();
                let bound = piece.style.has(Style::CODE);
                for g in glyphs(words) {
                    let at = from.saturating_add(g.from);
                    let here = Place { piece: index, at };
                    if g.space && !code {
                        scan.space(here, g.width, ' ');
                        continue;
                    }
                    let first = words.get(g.from..).and_then(|w| w.chars().next());
                    if let Some(end) = scan.take(here, g.width, first.unwrap_or(' '), bound) {
                        return end;
                    }
                }
            }
            Show::Fill(' ', count) if !code => scan.space(whole, count, ' '),
            Show::Fill(..) | Show::Spin => {
                let width = piece.width(text);
                if let Some(end) = scan.take(whole, width, '•', true) {
                    return end;
                }
            }
        }
    }
    Reach {
        end: scan.gap.unwrap_or(start(run, run.len())),
        next: None,
        wraps: false,
    }
}

/// The pieces between two places.
fn cut(run: &[Piece], from: Place, end: Place, out: &mut Vec<Piece>) {
    let last = end.piece.min(run.len().saturating_sub(1));
    for (index, piece) in run.iter().enumerate().skip(from.piece) {
        if index > last {
            break;
        }
        let mut piece = *piece;
        if piece.show == Show::Source {
            if index == from.piece {
                piece.from = small(from.at);
            }
            if index == end.piece {
                piece.to = small(end.at);
            }
            if piece.to <= piece.from {
                continue;
            }
        } else if index == end.piece {
            continue;
        }
        out.push(piece);
    }
}

/// Lays a run out below what the document has.
pub fn wrap(doc: &mut Doc, run: &[Piece], margin: Margin<'_>, (width, kind): (u16, Kind)) {
    let code = kind == Kind::Code;
    let mut before = margin.first;
    let mut from = Some(start(run, 0));
    let mut row = Vec::new();
    // Every row takes at least one character.
    while let Some(begin) = from {
        let used = before
            .iter()
            .fold(0_u16, |sum, p| sum.saturating_add(p.width(&doc.text)));
        let room = width.saturating_sub(used).max(1);
        let found = reach(&doc.text, run, begin, (room, code));
        row.clear();
        row.extend_from_slice(before);
        cut(run, begin, found.end, &mut row);
        doc.row(&row, kind, found.wraps);
        from = found.next.filter(|next| *next != begin);
        before = margin.rest;
    }
}

/// The same as lists of pieces, for the cells of a table.
pub fn lines(text: &str, run: &[Piece], width: u16) -> Vec<Vec<Piece>> {
    let mut out = Vec::new();
    let mut from = Some(start(run, 0));
    while let Some(begin) = from {
        let found = reach(text, run, begin, (width.max(1), false));
        let mut row = Vec::new();
        cut(run, begin, found.end, &mut row);
        out.push(row);
        from = found.next.filter(|next| *next != begin);
    }
    out
}
