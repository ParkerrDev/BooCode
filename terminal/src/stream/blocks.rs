//! Markdown, block by block. After every block that can not change any more
//! the place is kept, so a reply that grows is only read again from there.
use super::{
    code::{self, Lang},
    doc::{Code, Doc, Kind, Piece, Style, part},
    inline::Inline,
    lines::{self, Line},
    table::{self, Grid},
    wrap::{Margin, wrap},
};

/// A paragraph longer than this is laid out in parts.
const LONGEST: usize = 16_384;
const DEEPEST: usize = 8;
/// Code in less room than this has no box.
const BOX: u16 = 16;

#[derive(Clone, Copy, Debug, Default)]
struct Level {
    /// The column its mark stands in, and the one its words begin in.
    mark: usize,
    inner: usize,
    /// Columns its words are drawn further in.
    drawn: u16,
}

#[derive(Clone, Copy, Debug)]
struct Fence {
    mark: u8,
    count: usize,
    indent: usize,
    lang: Lang,
    boxed: bool,
}

/// A block that is longer than what is read at once.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Carry {
    #[default]
    None,
    Words(Style),
    Code(Style),
}

#[derive(Clone, Debug, Default)]
struct State {
    at: usize,
    /// A blank row comes before the next block.
    gap: bool,
    /// It is there already.
    apart: bool,
    quote: usize,
    levels: [Level; DEEPEST],
    deep: usize,
    /// A list mark that waits for its words.
    mark: Option<Piece>,
    /// The next block begins in the middle of a line.
    within: bool,
    fence: Option<Fence>,
    carry: Carry,
    grid: Option<Grid>,
}

/// Where reading can go on.
#[derive(Debug, Default)]
pub struct Save {
    state: State,
    rows: usize,
    pieces: usize,
    links: usize,
    codes: usize,
}

impl Save {
    /// Whether two texts are the same up to here, so that reading can go on.
    pub fn begins(&self, old: &str, new: &str) -> bool {
        let to = self.state.at;
        to > 0 && old.get(..to).is_some_and(|old| new.get(..to) == Some(old))
    }
}

struct Reader<'a> {
    doc: &'a mut Doc,
    width: u16,
    /// More of the text is on its way.
    live: bool,
    state: State,
    /// How much of the text was looked at.
    seen: usize,
}

/// Lays out the text of the document, from where it can go on.
pub fn read(doc: &mut Doc, save: &mut Save, width: u16, live: bool) {
    doc.rows.truncate(save.rows);
    doc.pieces.truncate(save.pieces);
    doc.links.truncate(save.links);
    doc.codes.truncate(save.codes);
    doc.wide = width;
    let mut reader = Reader {
        doc,
        width: width.max(4),
        live,
        state: save.state.clone(),
        seen: 0,
    };
    let size = reader.doc.text.len();
    let mut still = 0_u8;
    while reader.state.at < size {
        let at = reader.state.at;
        reader.block();
        // A block may end without taking a line, but not time after time.
        still = if reader.state.at > at {
            0
        } else {
            still.saturating_add(1)
        };
        if still > 3 {
            reader.state.at = reader.line(at).next.max(at.saturating_add(1));
        }
        if reader.seen <= size {
            reader.keep(save);
        }
    }
    // The rest of the code is on its way, and its box is drawn anyway.
    reader.close();
}

impl Reader<'_> {
    fn keep(&self, save: &mut Save) {
        save.state.clone_from(&self.state);
        save.rows = self.doc.rows.len();
        save.pieces = self.doc.pieces.len();
        save.links = self.doc.links.len();
        save.codes = self.doc.codes.len();
    }

    /// A block that ends where the text does may get more lines.
    fn may_grow(&mut self, end: usize) {
        if end >= self.doc.text.len() {
            self.seen = usize::MAX;
        }
    }

    fn line(&mut self, at: usize) -> Line {
        let line = lines::line(&self.doc.text, at);
        self.seen = self.seen.max(line.seen);
        line
    }

    fn block(&mut self) {
        let at = self.state.at;
        match self.state.carry {
            Carry::Words(style) => return self.paragraph(at, style),
            Carry::Code(style) => {
                let line = self.line(at);
                return self.code_row(&line, at, style);
            }
            Carry::None => {}
        }
        let line = self.line(at);
        if self.state.fence.is_some() {
            return self.fenced(&line);
        }
        let (from, quote) = if self.state.within {
            (at, self.state.quote)
        } else {
            lines::quote(&self.doc.text, &line)
        };
        let words = part(&self.doc.text, from, line.to);
        if words.trim().is_empty() {
            return self.blank(&line, quote);
        }
        if self.state.grid.is_some() {
            return self.more_table(&line);
        }
        if self.live && !line.whole && lines::unfinished(words) {
            self.state.at = line.next;
            return;
        }
        let begins = self.begins(from, quote, words.len());
        self.open(&line, begins);
    }

    /// Leaves the quotes and lists this line is not in, and returns where its
    /// words begin and how far in.
    fn begins(&mut self, from: usize, quote: usize, size: usize) -> (usize, usize) {
        if quote != self.state.quote {
            // The blank row between has the bars that both sides have.
            self.state.quote = self.state.quote.min(quote);
            self.before(true);
            self.state.quote = quote;
            self.state.apart = true;
            self.state.deep = 0;
        }
        if self.state.within {
            self.state.within = false;
            return (from, self.inner());
        }
        let words = part(&self.doc.text, from, from.saturating_add(size));
        let (skip, indent) = lines::indent(words);
        let first = from.saturating_add(skip);
        let marked = lines::mark(words.get(skip..).unwrap_or_default()).is_some();
        while let Some(level) = self.state.deep.checked_sub(1) {
            let level = self.state.levels.get(level).copied().unwrap_or_default();
            let inside = if marked {
                indent > level.mark.saturating_add(usize::from(level.mark == 0))
                    || indent >= level.inner
            } else {
                indent >= level.inner.min(level.mark.saturating_add(2))
            };
            if inside {
                break;
            }
            self.state.deep = self.state.deep.saturating_sub(1);
        }
        (first, indent)
    }

    fn inner(&self) -> usize {
        let last = self.state.deep.checked_sub(1);
        last.and_then(|n| self.state.levels.get(n))
            .map_or(0, |l| l.inner)
    }

    fn open(&mut self, line: &Line, (from, indent): (usize, usize)) {
        let words = part(&self.doc.text, from, line.to);
        let far = indent.saturating_sub(self.inner()) >= 4;
        if lines::rule(words) {
            let room = self.room();
            self.before(true);
            self.row_of(&[Piece::fill('─', room, Style::LINE)], Kind::Text);
            self.state.gap = true;
            self.state.at = line.next;
        } else if let Some((mark, count, name)) = lines::fence(words) {
            let name = (from.saturating_add(name.0), from.saturating_add(name.1));
            self.fence(line, (mark, count, indent), name);
        } else if let Some(skip) = lines::heading(words) {
            self.heading(line, from.saturating_add(skip));
        } else if let Some(mark) = lines::mark(words).filter(|_| !far || self.state.deep > 0) {
            self.item(line, (from, indent), &mark);
        } else if self.table_here(line, words.contains('|')) {
            self.table(line);
        } else if far && self.state.deep == 0 {
            self.before(false);
            self.code_row(line, from, Style::CODE);
        } else {
            self.before(false);
            self.paragraph(from, Style::PLAIN);
        }
    }

    fn fence(&mut self, line: &Line, open: (u8, usize, usize), name: (usize, usize)) {
        let (mark, count, indent) = open;
        let lang = code::lang(part(&self.doc.text, name.0, name.1));
        self.before(true);
        let boxed = self.room() >= BOX;
        self.state.fence = Some(Fence {
            mark,
            count,
            indent,
            lang,
            boxed,
        });
        self.state.at = line.next;
        self.doc.codes.push(Code {
            row: self.doc.rows.len(),
            from: line.next,
            to: line.next,
            indent,
        });
        if boxed {
            let named = Piece::source(name.0, name.1, Style::MUTED);
            let wide = named.width(&self.doc.text);
            // The button for copying needs its room at the right.
            let fits = wide > 0 && wide.saturating_add(13) <= self.room();
            let (margin, _) = self.margins();
            let ends = (['╭', '╮'], self.width);
            self.doc.edge(&margin, fits.then_some(named), ends);
        }
    }

    /// Ends a block of code, and its box with it.
    fn close(&mut self) {
        if self.state.fence.take().is_some_and(|f| f.boxed) {
            let (margin, _) = self.margins();
            self.doc.edge(&margin, None, (['╰', '╯'], self.width));
        }
    }

    fn heading(&mut self, line: &Line, from: usize) {
        self.before(true);
        let words = part(&self.doc.text, from, line.to).trim_end();
        let to = from.saturating_add(words.len());
        let end = lines::unhashed(&self.doc.text, from, to);
        let open = (self.live && !line.whole).then_some(end);
        self.words((from, end), Style::BOLD, open);
        self.state.at = line.next;
    }

    fn blank(&mut self, line: &Line, quote: usize) {
        if self.state.within {
            // A list mark without words.
            self.state.within = false;
            if self.state.mark.is_some() {
                self.before(false);
                self.row_of(&[], Kind::Text);
            }
        } else {
            self.state.gap = !self.doc.rows.is_empty();
            if quote == 0 && self.state.quote > 0 {
                self.state.quote = 0;
                self.state.deep = 0;
            }
        }
        self.state.grid = None;
        self.state.at = line.next;
    }

    /// The blank row between two blocks. `own` is a block that stands apart
    /// even when the text has no blank line there.
    fn before(&mut self, own: bool) {
        let gap = std::mem::take(&mut self.state.gap);
        if std::mem::take(&mut self.state.apart) {
            return;
        }
        if (gap || own) && self.state.mark.is_none() && !self.doc.rows.is_empty() {
            let bars = self.bars();
            self.doc.row(&bars, Kind::Text, false);
        }
    }

    fn bars(&self) -> Vec<Piece> {
        let quote = u16::try_from(self.state.quote).unwrap_or_default();
        let bar = [
            Piece::fill('│', 1, Style::LINE),
            Piece::fill(' ', 1, Style::PLAIN),
        ];
        (0..quote).flat_map(|_| bar).collect()
    }

    /// What stands before the rows of a block: quote bars, and room or the
    /// mark of a list.
    fn margins(&mut self) -> (Vec<Piece>, Vec<Piece>) {
        let bars = self.bars();
        let levels = self.state.levels.iter().take(self.state.deep);
        let deep = levels.fold(0_u16, |sum, l| sum.saturating_add(l.drawn));
        let deep = deep.min(self.width / 2);
        let mut rest = bars.clone();
        if deep > 0 {
            rest.push(Piece::fill(' ', deep, Style::PLAIN));
        }
        let Some(mark) = self.state.mark.take() else {
            return (rest.clone(), rest);
        };
        let wide = mark.width(&self.doc.text).saturating_add(1);
        let mut first = bars;
        first.push(Piece::fill(' ', deep.saturating_sub(wide), Style::PLAIN));
        first.push(mark);
        first.push(Piece::fill(' ', 1, Style::PLAIN));
        first.retain(|p| p.width(&self.doc.text) > 0);
        (first, rest)
    }

    fn room(&self) -> u16 {
        let levels = self.state.levels.iter().take(self.state.deep);
        let deep = levels.fold(0_u16, |sum, l| sum.saturating_add(l.drawn));
        let bars = u16::try_from(self.state.quote).unwrap_or_default();
        self.width
            .saturating_sub(deep.min(self.width / 2))
            .saturating_sub(bars.saturating_mul(2))
            .max(1)
    }

    fn row_of(&mut self, pieces: &[Piece], kind: Kind) {
        let (mut row, _) = self.margins();
        row.extend_from_slice(pieces);
        self.doc.row(&row, kind, false);
    }

    fn item(&mut self, line: &Line, (from, indent): (usize, usize), mark: &lines::Mark) {
        let end = from.saturating_add(mark.size);
        let mut first = from.saturating_add(mark.words);
        let muted = Style::MUTED;
        let mut piece = if mark.number {
            Piece::source(from, end, muted)
        } else {
            Piece::fill('•', 1, muted).over(from, first.min(line.to))
        };
        if let Some(done) = lines::task(part(&self.doc.text, first, line.to)) {
            first = first.saturating_add(4).min(line.to);
            let (glyph, style) = if done {
                ('✓', Style::GOOD)
            } else {
                ('○', muted)
            };
            piece = Piece::fill(glyph, 1, style).over(from, first);
        }
        let level = Level {
            mark: indent,
            inner: indent.saturating_add(mark.words),
            drawn: piece.width(&self.doc.text).saturating_add(1),
        };
        self.state.deep = self.state.deep.min(DEEPEST.saturating_sub(1));
        if self.state.mark.is_some() {
            // A list that begins in the mark of another one.
            self.before(false);
            self.row_of(&[], Kind::Text);
        } else {
            self.before(false);
        }
        if let Some(slot) = self.state.levels.get_mut(self.state.deep) {
            *slot = level;
        }
        self.state.deep = self.state.deep.saturating_add(1);
        self.state.mark = Some(piece);
        self.state.within = true;
        self.state.at = first;
    }

    /// Reads marks in this part of the text and lays it out.
    fn words(&mut self, (from, to): (usize, usize), style: Style, open: Option<usize>) {
        let mut run = Vec::new();
        let Doc { text, links, .. } = &mut *self.doc;
        Inline {
            text,
            out: &mut run,
            links,
            open,
            quoted: self.state.quote > 0,
        }
        .read((from, to), (style, 0), 0);
        let (first, rest) = self.margins();
        let margin = Margin {
            first: &first,
            rest: &rest,
        };
        wrap(self.doc, &run, margin, (self.width, Kind::Text));
    }

    fn paragraph(&mut self, from: usize, style: Style) {
        let quiet = if self.state.quote > 0 {
            Style::MUTED
        } else {
            style
        };
        let mut line = self.line(from);
        let mut end = line.to;
        let mut title = false;
        while !line.long && end.saturating_sub(from) < LONGEST && line.next < self.doc.text.len() {
            let next = self.line(line.next);
            let (first, quote) = lines::quote(&self.doc.text, &next);
            let words = part(&self.doc.text, first, next.to);
            if quote == self.state.quote && lines::underline(words) {
                title = true;
                line = next;
                break;
            }
            let open = self.live && !next.whole && lines::unfinished(words);
            let ends = words.trim().is_empty()
                || quote > self.state.quote
                || lines::starts(words, self.state.deep > 0);
            let bars = words.contains('|');
            if !open && (ends || self.table_here(&next, bars)) {
                break;
            }
            line = next;
            if !open {
                end = next.to;
            }
        }
        self.may_grow(line.next);
        let long = line.long || end.saturating_sub(from) >= LONGEST;
        self.state.carry = Carry::None;
        self.state.at = line.next;
        let end = from.saturating_add(part(&self.doc.text, from, end).trim_end().len());
        let open = (self.live && !line.whole && !long).then_some(end);
        let style = if title { style.and(Style::BOLD) } else { quiet };
        let rows = self.doc.rows.len();
        self.words((from, end), style, open);
        if long {
            self.again(rows, Carry::Words(style));
        }
    }

    /// Takes the last row back, where the rest of a long block goes on.
    fn again(&mut self, rows: usize, carry: Carry) {
        self.state.carry = carry;
        let last = self.doc.rows.len().saturating_sub(1);
        let start = self.doc.start(last).map(super::doc::large);
        if let Some(start) = start.filter(|_| last > rows) {
            let first = self.doc.rows.get(last).map(|r| super::doc::large(r.first));
            self.doc.pieces.truncate(first.unwrap_or(usize::MAX));
            self.doc.rows.truncate(last);
            self.state.at = start;
        }
    }

    fn table_here(&mut self, line: &Line, bars: bool) -> bool {
        if !bars || line.long {
            return false;
        }
        let words = part(&self.doc.text, line.from, line.to);
        let begins = words.trim_start_matches([' ', '>']).starts_with('|');
        if !line.whole || line.next >= self.doc.text.len() {
            // The line below decides, and it is not there yet.
            self.seen = usize::MAX;
            return self.live && begins;
        }
        let next = self.line(line.next);
        let (from, _) = lines::quote(&self.doc.text, &next);
        let words = part(&self.doc.text, from, next.to);
        lines::delimiter(words) || (self.live && !next.whole && begins && lines::dashes(words))
    }

    fn table(&mut self, head: &Line) {
        self.before(true);
        let mut rows = vec![*head];
        let mut at = head.next;
        while at < self.doc.text.len() && rows.len() < table::MOST {
            let line = self.line(at);
            if !self.table_goes_on(&line, rows.len()) {
                break;
            }
            rows.push(line);
            at = line.next;
        }
        self.may_grow(at);
        self.state.at = at;
        self.state.gap = true;
        let grid = self.grid(&rows, None);
        self.state.grid = (rows.len() >= table::MOST).then_some(grid);
    }

    fn table_goes_on(&mut self, line: &Line, count: usize) -> bool {
        let (from, quote) = lines::quote(&self.doc.text, line);
        let words = part(&self.doc.text, from, line.to);
        quote == self.state.quote && !line.long && (count == 1 || words.contains('|'))
    }

    /// The rest of a table too long to be read at once.
    fn more_table(&mut self, line: &Line) {
        let grid = self.state.grid.take();
        if !self.table_goes_on(line, 2) {
            return;
        }
        let mut rows = vec![*line];
        let mut at = line.next;
        while at < self.doc.text.len() && rows.len() < table::MOST {
            let line = self.line(at);
            if !self.table_goes_on(&line, 2) {
                break;
            }
            rows.push(line);
            at = line.next;
        }
        self.state.at = at;
        self.state.grid = Some(self.grid(&rows, grid));
    }

    fn grid(&mut self, rows: &[Line], grid: Option<Grid>) -> Grid {
        let open = self.live.then_some(self.doc.text.len());
        let (first, rest) = self.margins();
        let room = self.room();
        let margin = Margin {
            first: &first,
            rest: &rest,
        };
        let mut table = table::Table {
            doc: self.doc,
            margin,
            room,
            open,
            quoted: self.state.quote > 0,
        };
        table.lay(rows, grid)
    }

    fn fenced(&mut self, line: &Line) {
        let Some(fence) = self.state.fence else {
            return;
        };
        let (mut from, quote) = lines::quote(&self.doc.text, line);
        if self.state.quote == 0 {
            from = line.from;
        } else if quote == 0 {
            self.close();
            self.state.gap = true;
            return;
        }
        let words = part(&self.doc.text, from, line.to);
        let cut = words
            .bytes()
            .take(fence.indent)
            .take_while(|b| *b == b' ')
            .count();
        let first = from.saturating_add(cut);
        let words = words.trim();
        let same = words.bytes().all(|b| b == fence.mark);
        if same && words.len() >= fence.count {
            self.close();
            self.state.gap = true;
            self.state.at = line.next;
            return;
        }
        if self.live && !line.whole && same && !words.is_empty() {
            self.state.at = line.next;
            return;
        }
        let style = code::whole(words, fence.lang);
        self.code_row(line, first, style);
    }

    /// One line of code, or as much of it as is read at once.
    fn code_row(&mut self, line: &Line, from: usize, style: Style) {
        let carried = self.state.carry != Carry::None;
        self.state.carry = Carry::None;
        self.state.at = line.next;
        if let Some(code) = self.doc.codes.last_mut()
            && self.state.fence.is_some()
        {
            code.to = line.to;
        }
        let boxed = self.state.fence.is_some_and(|f| f.boxed);
        let (mut first, mut rest) = self.margins();
        if boxed {
            let side = [
                Piece::fill('│', 1, Style::LINE),
                Piece::fill(' ', 1, Style::PLAIN),
            ];
            first.extend(side);
            rest.extend(side);
        } else {
            first.push(Piece::fill(' ', 2, Style::PLAIN));
        }
        rest.push(Piece::fill('↳', 1, Style::FAINT));
        rest.push(Piece::fill(' ', 1, Style::PLAIN));
        let mut run = lines::tabs(&self.doc.text, (from, line.to), style);
        if let Some(fence) = self.state.fence.filter(|_| style == Style::PLAIN) {
            run = code::color(&self.doc.text, run, (from, line.to), fence.lang);
        }
        let margin = Margin {
            first: if carried { &rest } else { &first },
            rest: &rest,
        };
        let rows = self.doc.rows.len();
        let room = self.width.saturating_sub(if boxed { 2 } else { 0 });
        wrap(self.doc, &run, margin, (room, Kind::Code));
        if boxed {
            self.doc.boxed(rows);
        }
        if line.long {
            self.again(rows, Carry::Code(style));
        }
    }
}
