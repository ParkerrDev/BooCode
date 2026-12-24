//! Steps through text: characters as a person sees them, words and lines.
//! Every offset taken and returned is on a character boundary.
use crate::draw;
use unicode_segmentation::UnicodeSegmentation;

/// A tab takes this many columns in the box.
const TAB: &str = "    ";

/// Columns `text` takes in the box.
pub fn width(text: &str) -> usize {
    let tabs = text.matches('\t').count();
    let wide = usize::from(draw::columns(text));
    // The canvas gives a tab one column.
    wide.saturating_add(tabs.saturating_mul(TAB.len().saturating_sub(1)))
}

/// The text as the canvas can draw it, with the same columns.
pub fn shown(text: &str) -> String {
    text.replace('\t', TAB)
}

/// The first character of `text` as a person counts them, with everything that
/// belongs to it: an accent, a skin tone, the parts of a family, a flag.
pub fn first(text: &str) -> &str {
    text.graphemes(true).next().unwrap_or_default()
}

/// The characters of `text` with where each starts.
pub fn each(text: &str) -> impl DoubleEndedIterator<Item = (usize, &str)> {
    text.grapheme_indices(true)
}

pub fn head(text: &str, at: usize) -> &str {
    text.get(..at).unwrap_or(text)
}

pub fn tail(text: &str, at: usize) -> &str {
    text.get(at..).unwrap_or_default()
}

/// The nearest place at or before `at` where a character starts.
pub fn settle(text: &str, at: usize) -> usize {
    let at = text.floor_char_boundary(at);
    let line = line_start(text, at);
    let inside = text.get(line..).unwrap_or_default();
    let found = each(inside)
        .map(|(start, c)| line.saturating_add(start).saturating_add(c.len()))
        .take_while(|end| *end <= at)
        .last();
    found.unwrap_or(line)
}

pub fn next(text: &str, at: usize) -> usize {
    at.saturating_add(first(tail(text, at)).len())
}

pub fn before(text: &str, at: usize) -> usize {
    if head(text, at).ends_with('\n') {
        return at.saturating_sub(1);
    }
    let line = line_start(text, at);
    let inside = text.get(line..at).unwrap_or_default();
    each(inside)
        .next_back()
        .map_or(line, |(start, _)| line.saturating_add(start))
}

pub fn line_start(text: &str, at: usize) -> usize {
    head(text, at)
        .rfind('\n')
        .map_or(0, |n| n.saturating_add(1))
}

pub fn line_end(text: &str, at: usize) -> usize {
    let found = tail(text, at).find('\n');
    found.map_or(text.len(), |n| at.saturating_add(n))
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Space,
    Letter,
    Mark,
}

fn kind(c: char) -> Kind {
    if c.is_whitespace() {
        Kind::Space
    } else if c.is_alphanumeric() || c == '_' {
        Kind::Letter
    } else {
        Kind::Mark
    }
}

/// The end of the word after `at`, over the spaces before it.
pub fn word_end(text: &str, at: usize) -> usize {
    let rest = tail(text, at);
    let mut found = None;
    for (n, c) in rest.char_indices() {
        let now = kind(c);
        match found {
            None if now != Kind::Space => found = Some(now),
            Some(word) if word != now => {
                return settle(text, at.saturating_add(n)).max(next(text, at));
            }
            _ => {}
        }
    }
    text.len()
}

/// The start of the word before `at`, over the spaces after it.
pub fn word_start(text: &str, at: usize) -> usize {
    let mut found = None;
    for (n, c) in head(text, at).char_indices().rev() {
        let now = kind(c);
        match found {
            None if now != Kind::Space => found = Some(now),
            Some(word) if word != now => {
                let start = n.saturating_add(c.len_utf8());
                return settle(text, start);
            }
            _ => {}
        }
    }
    0
}

/// Back over spaces, then over all that is not a space, as `ctrl+w` in a shell.
pub fn chunk_start(text: &str, at: usize) -> usize {
    let head = head(text, at).trim_end();
    let found = head.char_indices().rev().find(|(_, c)| c.is_whitespace());
    let start = found.map_or(0, |(n, c)| n.saturating_add(c.len_utf8()));
    settle(text, start)
}

/// What a paste may bring: line ends of other systems become `\n`, and what
/// steers a terminal is left out.
pub fn clean(text: &str) -> String {
    let lines = text.replace("\r\n", "\n").replace('\r', "\n");
    lines
        .chars()
        .filter(|c| !c.is_control() || matches!(c, '\n' | '\t'))
        .collect()
}
