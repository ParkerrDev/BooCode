//! What a prompt asks to be completed: `@` a file, `/` a command, `$` or `:`
//! a skill, `#` a pull request. The rules and the ranking follow T3 Code's
//! `composerTrigger` and `searchRanking`.
mod rank;
#[cfg(test)]
mod tests;

pub use rank::{command, entry, pull, skill};

use regex::Regex;
use std::sync::LazyLock;

/// The longest word that is looked at. A pasted blob is no query.
const WORD: usize = 256;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Path,
    Pull,
    Slash,
    Skill,
}

/// The unfinished word before the caret.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Trigger {
    pub kind: Kind,
    /// Where its mark sits in the text.
    pub start: usize,
    /// What follows the mark.
    pub query: String,
    /// Only spaces come before it, so the word can open the message.
    pub opens: bool,
}

/// Marks that end a word without a space, as in `请看，@src`.
const SCRIPT: &str = "，。、；：！？（）「」『』【】《》〈〉〔〕…";

macro_rules! pattern {
    ($name:ident, $source:expr) => {
        static $name: LazyLock<Option<Regex>> = LazyLock::new(|| Regex::new($source).ok());
    };
}

pattern!(
    PULL,
    r"(?:^|[\p{Ps}，。、；：！？）」』】》〉〕…])#([\p{L}\p{N}][\p{L}\p{M}\p{N}_-]*)?$"
);
// `$5`, `$9.99`, `$10k`, `$5-10`, `$1,000+`, `$20/month` and `$3/1M` are money.
pattern!(
    AMOUNT,
    r"^\.?[0-9][0-9,._]*(?:[kK]|[mMbBtT]n?|[eE][0-9]+)?(?:[-–]\p{Sc}?(?:[0-9][0-9,._]*(?:[kK]|[mMbBtT]n?)?)?)?(?:\+[A-Za-z]*|%)?(?:/(?:[0-9]+(?:\.[0-9]+)?)?[A-Za-z]*)*[.,;:!?\p{Pe}*~]*$"
);
// `@table.tsx:266-271` already names its lines.
pattern!(LINES, r"[^:]:\d+(?:-\d+)?[^\w/\\]*$");

fn fits(pattern: &LazyLock<Option<Regex>>, text: &str) -> bool {
    pattern.as_ref().is_some_and(|p| p.is_match(text))
}

/// The word's part after its last full-width mark, and where that starts.
fn part(word: &str) -> (usize, &str) {
    let at = word
        .char_indices()
        .rev()
        .find(|(_, c)| SCRIPT.contains(*c))
        .map_or(0, |(i, c)| i.saturating_add(c.len_utf8()));
    (at, word.get(at..).unwrap_or_default())
}

/// A second slash or backslash makes the whole word a path.
fn is_path(text: &str, start: usize) -> bool {
    text.get(start.saturating_add(1)..)
        .unwrap_or_default()
        .chars()
        .take_while(|c| !c.is_whitespace())
        .take(WORD)
        .any(|c| matches!(c, '/' | '\\'))
}

fn currency(c: char) -> bool {
    "$€£¥₩₹¢₽₿₺₫₴₦₱฿".contains(c)
}

/// A price is no skill.
fn skill_word(word: &str) -> Option<(usize, &str)> {
    let (at, tail) = part(word);
    let mut chars = tail.chars();
    let mark = chars.next()?;
    let query = chars.as_str();
    if mark == ':' {
        let named = query
            .chars()
            .next()
            .is_none_or(|c| c.is_alphanumeric() || matches!(c, '_' | '-'));
        return named.then_some((at, query));
    }
    (currency(mark) && !fits(&AMOUNT, query)).then_some((at, query))
}

fn path_word(word: &str) -> Option<(usize, &str)> {
    let inside = word.starts_with('(');
    let (at, tail) = if inside {
        (1, word.get(1..).unwrap_or_default())
    } else if word.starts_with('@') {
        (0, word)
    } else {
        part(word)
    };
    let query = tail.strip_prefix('@')?;
    let closed = inside && query.matches(')').count() > query.matches('(').count();
    (!closed && !fits(&LINES, query)).then_some((at, query))
}

/// The word that ends at `caret`, when it asks for a suggestion.
#[must_use]
pub fn detect(text: &str, caret: usize) -> Option<Trigger> {
    let before = text.get(..caret)?;
    let start = before
        .char_indices()
        .rev()
        .take(WORD)
        .find(|(_, c)| c.is_whitespace())
        .map_or(0, |(i, c)| i.saturating_add(c.len_utf8()));
    let word = before.get(start..).filter(|w| w.len() <= WORD)?;
    let made = |kind, at: usize, query: &str| Trigger {
        kind,
        start: start.saturating_add(at),
        query: query.to_owned(),
        opens: before
            .get(..start.saturating_add(at))
            .is_none_or(|head| head.trim().is_empty()),
    };
    if let Some(query) = word.strip_prefix('/') {
        return (!is_path(text, start)).then(|| made(Kind::Slash, 0, query));
    }
    if !word.starts_with('@')
        && !word.starts_with(currency)
        && let Some(found) = PULL.as_ref().and_then(|p| p.captures(word))
    {
        let query = found.get(1).map_or("", |m| m.as_str());
        let at = word.len().saturating_sub(query.len().saturating_add(1));
        return Some(made(Kind::Pull, at, query));
    }
    skill_word(word)
        .map(|(at, query)| made(Kind::Skill, at, query))
        .or_else(|| path_word(word).map(|(at, query)| made(Kind::Path, at, query)))
}
