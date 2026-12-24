//! What a prompt will do, shown in its own words before it is sent. A skill,
//! a slash command and the request to organize threads each become a chip with
//! their icon. Words that run an action take its colour, with its icon beside.

use crate::{Pane, Studio, controls::Icon, theme::Colors};
use rune::{Color, Mark, MarkRange, PillStyle, Span, TextEdit};
use std::{
    collections::{BTreeMap, BTreeSet},
    ops::Range,
};

/// Words read in one draft, and chips made from them.
const WORDS: usize = 4096;
const CHIPS: usize = 64;
const ORGANIZE: &str = "$organize-threads";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Skill,
    Organize,
    Command,
    Goal,
}

/// A word that does something.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Token {
    kind: Kind,
    range: Range<usize>,
    /// Something follows it, so it is no longer being typed.
    done: bool,
}

#[derive(Clone, Default, PartialEq, Eq)]
struct Basis {
    text: String,
    provider: String,
    revision: u64,
    chips: usize,
}

#[derive(Default)]
pub struct State {
    basis: BTreeMap<u8, Basis>,
    /// The known word still being typed in a pane.
    open: BTreeMap<u8, Range<usize>>,
}

impl Kind {
    const fn mark(self) -> &'static str {
        match self {
            Self::Skill => "boocode:skill",
            Self::Organize => "boocode:organize",
            Self::Command => "boocode:command",
            Self::Goal => "boocode:goal",
        }
    }

    fn of(id: &str) -> Option<Self> {
        [Self::Skill, Self::Organize, Self::Command, Self::Goal]
            .into_iter()
            .find(|k| k.mark() == id)
    }

    const fn icon(self) -> Icon {
        match self {
            Self::Skill => Icon::Skill,
            Self::Organize => Icon::Organize,
            Self::Command => Icon::Terminal,
            Self::Goal => Icon::Goal,
        }
    }
}

/// Whether a chip only styles words that are sent as they are.
pub fn styled(id: &str) -> bool {
    Kind::of(id).is_some()
}

pub fn icon(id: &str) -> Option<Icon> {
    Kind::of(id).map(Kind::icon)
}

/// The colour of words that will do something when they are sent.
pub fn acting(c: Colors) -> Color {
    c.accent.mix(c.text, 0.42)
}

/// Words that act stand out more than a link to a thread.
pub fn chip(id: &str, c: Colors) -> PillStyle {
    if styled(id) {
        PillStyle::new().bg(c.accent.alpha(0.2)).fg(acting(c))
    } else {
        PillStyle::new().bg(c.text.alpha(0.08)).fg(c.text)
    }
}

fn kind(
    first: bool,
    word: &str,
    skills: &BTreeSet<&str>,
    commands: &BTreeSet<&str>,
) -> Option<Kind> {
    if first && word == ORGANIZE {
        return Some(Kind::Organize);
    }
    if let Some(name) = word.strip_prefix('$') {
        return skills.contains(name).then_some(Kind::Skill);
    }
    let name = word.strip_prefix('/').filter(|_| first)?;
    if word == omarchycode::goal::COMMAND {
        return Some(Kind::Goal);
    }
    (omarchycode::local_prompt(word) || commands.contains(name)).then_some(Kind::Command)
}

fn tokens(text: &str, skills: &BTreeSet<&str>, commands: &BTreeSet<&str>) -> Vec<Token> {
    let mut found = Vec::new();
    let mut from = 0_usize;
    let mut first = true;
    for piece in text.split_inclusive(char::is_whitespace).take(WORDS) {
        let start = from;
        from = from.saturating_add(piece.len());
        let word = piece
            .trim_end()
            .trim_end_matches([',', '.', ';', ':', '!', '?', ')']);
        if word.is_empty() {
            first &= piece.trim().is_empty();
            continue;
        }
        if let Some(kind) = kind(first, word, skills, commands) {
            let range = start..start.saturating_add(word.len());
            let done = range.end < text.len();
            found.push(Token { kind, range, done });
        }
        first = false;
        if found.len() >= CHIPS {
            break;
        }
    }
    found
}

/// Puts the chips on a draft without touching its words or other chips.
fn dress(draft: &mut TextEdit, tokens: &[Token]) -> bool {
    let theirs = |m: &MarkRange| m.mark.pill_id().is_some_and(styled);
    let before: Vec<MarkRange> = draft
        .marks()
        .iter()
        .filter(|m| theirs(m))
        .cloned()
        .collect();
    let mut kept: Vec<MarkRange> = draft
        .marks()
        .iter()
        .filter(|m| !theirs(m))
        .cloned()
        .collect();
    let free = |r: &Range<usize>| {
        kept.iter()
            .all(|m| m.mark.pill_id().is_none() || m.end <= r.start || r.end <= m.start)
    };
    let after: Vec<MarkRange> = tokens
        .iter()
        .filter(|t| t.done && free(&t.range))
        .map(|t| MarkRange::new(t.range.clone(), Mark::Pill(t.kind.mark().into())))
        .collect();
    if before == after {
        return false;
    }
    kept.extend(after);
    draft.set_marks(kept);
    true
}

impl Studio {
    /// Styles every open draft whose words, provider or known skills changed.
    pub fn style_drafts(&mut self) -> bool {
        let numbers: Vec<u8> = self.panes().map(|p| p.number).collect();
        let mut changed = false;
        for n in numbers.into_iter().take(16) {
            changed |= self.style_draft(n);
        }
        changed
    }

    fn style_draft(&mut self, n: u8) -> bool {
        let Some(pane) = self.pane(n) else {
            return false;
        };
        let revision = self.abilities.revision;
        let chips = pane.draft.pills().filter(|(_, id)| styled(id)).count();
        let same = self.inline.basis.get(&n).is_some_and(|b| {
            (b.revision, b.chips) == (revision, chips)
                && b.provider == pane.provider
                && b.text == pane.draft.text
        });
        if same {
            return false;
        }
        let mut basis = Basis {
            text: pane.draft.text.clone(),
            provider: pane.provider.clone(),
            revision,
            chips: 0,
        };
        if basis.text.contains(['$', '/']) {
            self.ask_abilities(&basis.provider);
        }
        let found = self.draft_tokens(&basis);
        self.inline.open.remove(&n);
        if let Some(open) = found.iter().find(|t| !t.done) {
            self.inline.open.insert(n, open.range.clone());
        }
        let Some(pane) = self.pane_mut(n) else {
            return false;
        };
        let changed = dress(&mut pane.draft, &found);
        basis.chips = pane.draft.pills().filter(|(_, id)| styled(id)).count();
        self.inline.basis.insert(n, basis);
        changed
    }

    fn draft_tokens(&self, basis: &Basis) -> Vec<Token> {
        let none = omarchycode::abilities::Abilities::default();
        let known = self.known_abilities(&basis.provider).unwrap_or(&none);
        let skills = known.skills.iter().map(|s| s.name.as_str()).collect();
        let commands = known.commands.iter().map(|c| c.name.as_str()).collect();
        tokens(&basis.text, &skills, &commands)
    }

    /// The colours words take before they are sent.
    pub fn draft_spans(&self, pane: &Pane) -> Vec<Span> {
        let c = self.data.colors;
        let text = &pane.draft.text;
        if self.runs_action(pane) {
            return vec![Span::new(0, text.len()).color(acting(c))];
        }
        self.inline
            .open
            .get(&pane.number)
            .filter(|r| r.end == text.len() && text.is_char_boundary(r.start))
            .map(|r| Span::new(r.start, r.end).color(acting(c)))
            .into_iter()
            .collect()
    }
}

#[cfg(test)]
mod tests;
