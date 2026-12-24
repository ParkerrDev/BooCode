//! What a single line of Markdown is.
use super::doc::{Piece, Style, glyphs, part};

/// A line is looked at in parts of this many bytes.
const REACH: usize = 4096;
/// Quotes inside quotes go this deep.
const QUOTES: usize = 4;
const TAB: u16 = 4;

#[derive(Clone, Copy, Debug)]
pub struct Line {
    pub from: usize,
    /// Its end without the line break.
    pub to: usize,
    pub next: usize,
    /// It ends in a line break, so nothing can be added to it.
    pub whole: bool,
    /// Only the first part of it.
    pub long: bool,
    /// How far the text was read to know this.
    pub seen: usize,
}

pub fn line(text: &str, from: usize) -> Line {
    let far = text.floor_char_boundary(from.saturating_add(REACH));
    let words = part(text, from, far);
    let found = words.find('\n').map(|n| from.saturating_add(n));
    let next = found.map_or(far, |to| to.saturating_add(1));
    let long = found.is_none() && far < text.len();
    Line {
        from,
        to: found.unwrap_or(far),
        next,
        whole: found.is_some(),
        long,
        seen: if found.is_none() && !long {
            usize::MAX
        } else {
            next
        },
    }
}

/// Where the words after the quote marks begin, and how many there are.
pub fn quote(text: &str, line: &Line) -> (usize, usize) {
    let words = part(text, line.from, line.to);
    let (mut from, mut deep) = (0, 0_usize);
    for _ in 0..QUOTES {
        let rest = words.get(from..).unwrap_or_default();
        let inner = rest.trim_start_matches(' ');
        let skip = rest.len().saturating_sub(inner.len());
        let Some(after) = inner.strip_prefix('>').filter(|_| skip <= 3) else {
            break;
        };
        let after = after.strip_prefix(' ').unwrap_or(after);
        from = words.len().saturating_sub(after.len());
        deep = deep.saturating_add(1);
    }
    (line.from.saturating_add(from), deep)
}

/// Bytes and columns of the room before the words.
pub fn indent(words: &str) -> (usize, usize) {
    let room = words.bytes().take_while(|b| matches!(b, b' ' | b'\t'));
    room.fold((0, 0), |(bytes, columns): (usize, usize), b| {
        let step = if b == b'\t' { 4 } else { 1 };
        (bytes.saturating_add(1), columns.saturating_add(step))
    })
}

pub struct Mark {
    pub number: bool,
    /// Bytes of the mark, and up to its words.
    pub size: usize,
    pub words: usize,
}

/// The mark of a list: `-`, `*`, `+`, `1.` or `1)`.
pub fn mark(words: &str) -> Option<Mark> {
    let digits = words.bytes().take_while(u8::is_ascii_digit).count();
    let number = digits > 0;
    let size = digits.saturating_add(1);
    let sign = words.as_bytes().get(digits)?;
    let right = if number {
        digits <= 9 && matches!(sign, b'.' | b')')
    } else {
        matches!(sign, b'-' | b'*' | b'+')
    };
    let after = words.get(size..).filter(|_| right)?;
    if !after.is_empty() && !after.starts_with([' ', '\t']) {
        return None;
    }
    let (room, _) = indent(after);
    // More room than this is code in the list, which keeps its own.
    let room = if room > 4 { 1 } else { room };
    Some(Mark {
        number,
        size,
        words: size.saturating_add(room),
    })
}

/// `[ ]` or `[x]` before the words of a list item, and whether it is done.
pub fn task(words: &str) -> Option<bool> {
    let done = words.starts_with("[x]") || words.starts_with("[X]");
    let after = words
        .get(3..)
        .filter(|_| done || words.starts_with("[ ]"))?;
    (after.is_empty() || after.starts_with(' ')).then_some(done)
}

/// `---`, `***` or `___`.
pub fn rule(words: &str) -> bool {
    let mut marks = words.bytes().filter(|b| !b.is_ascii_whitespace());
    let Some(first) = marks.next().filter(|b| matches!(b, b'-' | b'*' | b'_')) else {
        return false;
    };
    let mut count = 1_usize;
    let same = marks.all(|b| {
        count = count.saturating_add(1);
        b == first
    });
    same && count >= 3
}

/// The mark and its length that open a block of code, and where in the line
/// the name of the language is.
pub fn fence(words: &str) -> Option<(u8, usize, (usize, usize))> {
    let mark = *words.as_bytes().first()?;
    let count = words.bytes().take_while(|b| *b == mark).count();
    let info = words.get(count..)?;
    if !matches!(mark, b'`' | b'~') || count < 3 || (mark == b'`' && info.contains('`')) {
        return None;
    }
    let skip = info.len().saturating_sub(info.trim_start().len());
    let name = info.trim_start();
    let end = name.find([' ', '{', ',', ':']).unwrap_or(name.len());
    let from = count.saturating_add(skip);
    Some((mark, count, (from, from.saturating_add(end))))
}

/// Where the words of a heading begin.
pub fn heading(words: &str) -> Option<usize> {
    let level = words.bytes().take_while(|b| *b == b'#').count();
    let after = words.get(level..)?;
    let right = (1..=6).contains(&level) && (after.is_empty() || after.starts_with([' ', '\t']));
    let (room, _) = indent(after);
    right.then_some(level.saturating_add(room))
}

/// The end of a heading without the marks that may close it.
pub fn unhashed(text: &str, from: usize, to: usize) -> usize {
    let words = part(text, from, to);
    let bare = words.trim_end_matches('#');
    let size = if bare.is_empty() || bare.ends_with(' ') {
        bare.trim_end().len()
    } else {
        words.len()
    };
    from.saturating_add(size)
}

/// The line under a heading that has no marks of its own.
pub fn underline(words: &str) -> bool {
    let words = words.trim_end();
    let same = |b: u8| words.bytes().all(|c| c == b);
    words.len() >= 3 && (same(b'=') || same(b'-'))
}

/// Whether a line begins a block, and so ends the paragraph above.
pub fn starts(words: &str, list: bool) -> bool {
    let (skip, indent) = indent(words);
    let words = words.get(skip..).unwrap_or_default();
    if indent >= 4 && !list {
        return false;
    }
    let item = mark(words).is_some_and(|m| {
        let first = !m.number || list || words.starts_with("1.") || words.starts_with("1)");
        first && words.len() > m.words
    });
    item || rule(words) || fence(words).is_some() || heading(words).is_some()
}

/// The line between the head of a table and its rows.
pub fn delimiter(words: &str) -> bool {
    words.contains('-') && words.contains('|') && dashes(words)
}

pub fn dashes(words: &str) -> bool {
    let mut bytes = words.bytes();
    bytes.all(|b| matches!(b, b'|' | b'-' | b':' | b' ' | b'\t'))
}

/// A line that is still being written and says nothing yet: the start of a
/// mark, or a number that may become a list.
pub fn unfinished(words: &str) -> bool {
    let words = words.trim();
    let marks = words.bytes().all(|b| b"-*_=#`~|:>+[] ".contains(&b));
    let digits = words.trim_end_matches(['.', ')']);
    let number = digits.len() <= 3 && digits.bytes().all(|b| b.is_ascii_digit());
    marks || number
}

/// How a language writes its remarks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tongue {
    Plain,
    Slash,
    Hash,
    Dash,
    Diff,
}

pub fn tongue(name: &str) -> Tongue {
    match name.to_ascii_lowercase().as_str() {
        "diff" | "patch" => Tongue::Diff,
        "sh" | "bash" | "zsh" | "fish" | "shell" | "console" | "py" | "python" | "rb" | "ruby"
        | "yaml" | "yml" | "toml" | "dockerfile" | "make" | "makefile" | "perl" | "r" | "nix"
        | "conf" | "ini" | "env" => Tongue::Hash,
        "sql" | "lua" | "haskell" | "hs" | "elm" => Tongue::Dash,
        "" | "text" | "txt" | "md" | "markdown" | "json" | "html" | "xml" | "css" => Tongue::Plain,
        _ => Tongue::Slash,
    }
}

/// The color of a line of code: remarks step back, changes stand out.
pub fn shade(words: &str, tongue: Tongue) -> Style {
    let begins = |mark: &str| words.starts_with(mark);
    match tongue {
        Tongue::Diff if begins("+") => Style::GOOD,
        Tongue::Diff if begins("-") => Style::BAD,
        Tongue::Diff if begins("@@") || begins("diff ") || begins("index ") => Style::MUTED,
        Tongue::Diff => Style::PLAIN,
        Tongue::Slash if begins("//") || begins("/*") => Style::MUTED,
        Tongue::Hash if begins("#") => Style::MUTED,
        Tongue::Dash if begins("--") => Style::MUTED,
        _ => Style::CODE,
    }
}

/// A line as it stands, with room for its tabs.
pub fn tabs(text: &str, (from, to): (usize, usize), style: Style) -> Vec<Piece> {
    let words = part(text, from, to);
    if !words.contains('\t') {
        return vec![Piece::source(from, to, style)];
    }
    let mut out = Vec::new();
    let (mut plain, mut column) = (from, 0_u16);
    for g in glyphs(words) {
        let at = from.saturating_add(g.from);
        if words.as_bytes().get(g.from) != Some(&b'\t') {
            column = column.saturating_add(g.width);
            continue;
        }
        if at > plain {
            out.push(Piece::source(plain, at, style));
        }
        plain = at.saturating_add(1);
        let step = TAB.saturating_sub(column % TAB);
        out.push(Piece::fill(' ', step, style).over(at, plain));
        column = column.saturating_add(step);
    }
    if to > plain {
        out.push(Piece::source(plain, to, style));
    }
    out
}
