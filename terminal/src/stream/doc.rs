//! A text laid out in rows. Rows are made of pieces, and a piece points into
//! the text, so what is copied is what was written and nothing is kept twice.
use unicode_segmentation::UnicodeSegmentation;
use unicode_width::UnicodeWidthStr;

/// What a piece means. `paint` turns it into colors.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Style(u16);

impl Style {
    pub const PLAIN: Self = Self(0);
    pub const BOLD: Self = Self(1);
    pub const ITALIC: Self = Self(1 << 1);
    pub const STRUCK: Self = Self(1 << 2);
    pub const CODE: Self = Self(1 << 3);
    pub const LINK: Self = Self(1 << 4);
    pub const MUTED: Self = Self(1 << 5);
    pub const FAINT: Self = Self(1 << 6);
    pub const GOOD: Self = Self(1 << 7);
    pub const BAD: Self = Self(1 << 8);
    pub const LINE: Self = Self(1 << 9);
    pub const ACCENT: Self = Self(1 << 10);
    /// In code: a word of the language, text in quotes, a number, a name for
    /// a type or a value, and a call.
    pub const KEY: Self = Self(1 << 11);
    pub const STRING: Self = Self(1 << 12);
    pub const NUMBER: Self = Self(1 << 13);
    pub const KIND: Self = Self(1 << 14);
    pub const CALL: Self = Self(1 << 15);

    pub fn and(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    pub fn has(self, other: Self) -> bool {
        self.0 & other.0 != 0
    }
}

/// What a piece puts on the screen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Show {
    /// The text it points at.
    Source,
    /// One character, repeated.
    Fill(char, u16),
    /// The row ends here.
    Break,
    /// Turns while something runs.
    Spin,
}

/// `from..to` is what it stands for in the text; nothing for decoration.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Piece {
    pub from: u32,
    pub to: u32,
    pub show: Show,
    pub style: Style,
    /// One more than the place in `Doc::links`; zero is no link.
    pub link: u32,
}

impl Piece {
    pub fn source(from: usize, to: usize, style: Style) -> Self {
        Self {
            from: small(from),
            to: small(to),
            show: Show::Source,
            style,
            link: 0,
        }
    }

    pub fn fill(symbol: char, count: u16, style: Style) -> Self {
        Self {
            show: Show::Fill(symbol, count),
            ..Self::source(0, 0, style)
        }
    }

    /// Stands for this part of the text.
    pub fn over(mut self, from: usize, to: usize) -> Self {
        self.from = small(from);
        self.to = small(to);
        self
    }

    pub fn words(self, text: &str) -> &str {
        part(text, large(self.from), large(self.to))
    }

    pub fn blank(self) -> bool {
        matches!(self.show, Show::Fill(' ', _))
    }

    /// Columns it takes.
    pub fn width(self, text: &str) -> u16 {
        match self.show {
            Show::Source => columns(self.words(text)),
            Show::Fill(c, count) => {
                let mut room = [0; 4];
                let one = columns(c.encode_utf8(&mut room));
                one.saturating_mul(count)
            }
            Show::Break => 0,
            Show::Spin => 1,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Kind {
    #[default]
    Text,
    Code,
    Table,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Row {
    pub first: u32,
    pub count: u32,
    pub kind: Kind,
    /// The same line of the text goes on in the next row.
    pub wraps: bool,
    /// It is in a box, whose right side is drawn at the end of the row.
    pub boxed: bool,
    /// Only decoration, which is never copied.
    pub edge: bool,
    /// The whole source line, for rows of a table.
    pub from: u32,
    pub to: u32,
}

/// What a click on a row does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Press {
    Fold(Option<usize>),
    More(Option<usize>),
}

/// A block of code in the text.
#[derive(Clone, Copy, Debug, Default)]
pub struct Code {
    /// Its first row, which is the top of its box when it has one.
    pub row: usize,
    pub from: usize,
    pub to: usize,
    /// Columns that belong to the list around it.
    pub indent: usize,
}

#[derive(Debug, Default)]
pub struct Doc {
    pub text: String,
    pub pieces: Vec<Piece>,
    pub rows: Vec<Row>,
    pub links: Vec<String>,
    pub codes: Vec<Code>,
    pub presses: Vec<(usize, Press)>,
    /// Columns up to the end of its boxes, and how far it stands to the right.
    pub wide: u16,
    pub shift: u16,
}

impl Doc {
    pub fn new(text: String) -> Self {
        Self {
            text,
            ..Self::default()
        }
    }

    pub fn row(&mut self, pieces: &[Piece], kind: Kind, wraps: bool) {
        let first = small(self.pieces.len());
        self.pieces.extend_from_slice(pieces);
        self.rows.push(Row {
            first,
            count: small(pieces.len()),
            kind,
            wraps,
            ..Row::default()
        });
    }

    /// The top or the bottom of a box that is `wide` columns, after this
    /// margin and with a name in it.
    pub fn edge(&mut self, margin: &[Piece], name: Option<Piece>, (ends, wide): ([char; 2], u16)) {
        let [left, right] = ends;
        let mut row = margin.to_vec();
        row.push(Piece::fill(left, 1, Style::LINE));
        if let Some(name) = name {
            row.push(Piece::fill('─', 1, Style::LINE));
            row.push(Piece::fill(' ', 1, Style::PLAIN));
            row.push(name);
            row.push(Piece::fill(' ', 1, Style::PLAIN));
        }
        let used = row.iter().map(|p| p.width(&self.text));
        let used = used.fold(1_u16, u16::saturating_add);
        row.push(Piece::fill('─', wide.saturating_sub(used), Style::LINE));
        row.push(Piece::fill(right, 1, Style::LINE));
        self.row(&row, Kind::Text, false);
        if let Some(row) = self.rows.last_mut() {
            row.edge = true;
        }
    }

    /// The rows from here on stand in a box.
    pub fn boxed(&mut self, from: usize) {
        for row in self.rows.iter_mut().skip(from) {
            row.boxed = true;
        }
    }

    pub fn pieces(&self, row: &Row) -> &[Piece] {
        let first = large(row.first);
        let end = first.saturating_add(large(row.count));
        self.pieces.get(first..end).unwrap_or_default()
    }

    /// Adds words to the text and returns the piece that shows them.
    pub fn say(&mut self, words: &str, style: Style) -> Piece {
        let from = self.text.len();
        self.text.push_str(words);
        Piece::source(from, self.text.len(), style)
    }

    /// The code of a block, without the room of the list it is in.
    pub fn code(&self, code: &Code) -> String {
        let words = part(&self.text, code.from, code.to);
        let lines = words.split('\n').map(|line| {
            let room = line.bytes().take(code.indent).take_while(|b| *b == b' ');
            line.get(room.count()..).unwrap_or_default()
        });
        lines.collect::<Vec<_>>().join("\n")
    }

    /// Where the row begins in the text.
    pub fn start(&self, row: usize) -> Option<u32> {
        let row = self.rows.get(row)?;
        let mut pieces = self.pieces(row).iter();
        pieces.find(|p| p.to > p.from).map(|p| p.from)
    }

    /// The row that shows this place of the text.
    pub fn row_at(&self, offset: u32) -> usize {
        let mut found = 0;
        for row in 0..self.rows.len() {
            match self.start(row) {
                Some(from) if from > offset => break,
                Some(_) => found = row,
                None => {}
            }
        }
        found
    }
}

pub fn small(n: usize) -> u32 {
    u32::try_from(n).unwrap_or(u32::MAX)
}

pub fn large(n: u32) -> usize {
    usize::try_from(n).unwrap_or(usize::MAX)
}

pub fn part(text: &str, from: usize, to: usize) -> &str {
    text.get(from..to).unwrap_or_default()
}

/// What a person sees as one character.
#[derive(Clone, Copy, Debug)]
pub struct Glyph {
    pub from: usize,
    pub to: usize,
    pub width: u16,
    pub space: bool,
}

pub struct Glyphs<'a> {
    text: &'a str,
    at: usize,
}

/// The characters of a text with their columns, as the canvas counts them.
/// Plain letters are the fast way through.
pub fn glyphs(text: &str) -> Glyphs<'_> {
    Glyphs { text, at: 0 }
}

impl Iterator for Glyphs<'_> {
    type Item = Glyph;

    fn next(&mut self) -> Option<Glyph> {
        let bytes = self.text.as_bytes();
        let first = *bytes.get(self.at)?;
        let from = self.at;
        let next = from.saturating_add(1);
        if first.is_ascii() && bytes.get(next).is_none_or(u8::is_ascii) {
            self.at = next;
            let space = first.is_ascii_whitespace();
            return Some(Glyph {
                from,
                to: next,
                width: u16::from(space || !first.is_ascii_control()),
                space,
            });
        }
        let cluster = self.text.get(from..)?.graphemes(true).next()?;
        self.at = from.saturating_add(cluster.len());
        let hidden = cluster.chars().any(char::is_control);
        let space = cluster.chars().all(char::is_whitespace);
        let width = u16::try_from(cluster.width().min(2)).unwrap_or(2);
        Some(Glyph {
            from,
            to: self.at,
            width: if space {
                width.max(1)
            } else if hidden {
                0
            } else {
                width
            },
            // A space that must not break keeps its words together.
            space: space && cluster != "\u{a0}",
        })
    }
}

pub fn columns(text: &str) -> u16 {
    glyphs(text).fold(0, |sum, g| sum.saturating_add(g.width))
}
