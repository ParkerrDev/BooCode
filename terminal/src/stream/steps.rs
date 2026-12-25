//! Tool calls: folded into one line, open as a list, and each with what it
//! wrote.
use super::{
    clean, code,
    doc::{Doc, Kind, Piece, Press, Show, Style, columns, glyphs},
    lines, plain,
    wrap::{Margin, wrap},
};
use crate::{
    draw::Icon,
    model::{Step, StepKind},
};
use std::collections::BTreeSet;

/// Lines of an output that show before all of it is asked for.
const SHORT: usize = 12;
/// Lines that show then. More than this belongs in a file.
const MOST: usize = 2000;
/// Steps that run at the same time and are each named under the folded line.
const AT_ONCE: usize = 3;

fn counted(count: usize, one: &str, more: &str) -> String {
    format!("{count} {}", if count == 1 { one } else { more })
}

/// `Ran 3 commands, changed 1 file and 1 more step`. What does not fit is
/// counted with the other steps.
pub fn summary<'a>(steps: &(impl Iterator<Item = &'a Step> + Clone), room: u16) -> String {
    let of = |kind: StepKind| steps.clone().filter(move |s| s.kind == kind);
    let files = |kind| {
        of(kind)
            .map(|s| s.title.as_str())
            .collect::<BTreeSet<_>>()
            .len()
    };
    let count = |kind| of(kind).count();
    let kinds = [
        (
            "ran",
            StepKind::Command,
            count(StepKind::Command),
            ("command", "commands"),
        ),
        (
            "changed",
            StepKind::Change,
            files(StepKind::Change),
            ("file", "files"),
        ),
        (
            "read",
            StepKind::Read,
            files(StepKind::Read),
            ("file", "files"),
        ),
        (
            "searched",
            StepKind::Search,
            count(StepKind::Search),
            ("time", "times"),
        ),
        (
            "started",
            StepKind::Agent,
            count(StepKind::Agent),
            ("agent", "agents"),
        ),
    ];
    let mut others = count(StepKind::Other);
    let kinds = kinds.iter().filter(|(_, _, count, _)| *count > 0);
    let mut words: Vec<(String, usize)> = kinds
        .map(|(verb, kind, shown, (one, more))| {
            (
                format!("{verb} {}", counted(*shown, one, more)),
                count(*kind),
            )
        })
        .collect();
    let mut out = sentence(&words, others);
    while columns(&out) > room && !words.is_empty() {
        let taken = words.pop().map_or(0, |(_, count)| count);
        others = others.saturating_add(taken);
        out = sentence(&words, others);
    }
    out
}

fn sentence(words: &[(String, usize)], others: usize) -> String {
    let mut words: Vec<String> = words.iter().map(|(w, _)| w.clone()).collect();
    if others > 0 {
        let alone = words.is_empty();
        words.push(if alone {
            counted(others, "step", "steps")
        } else {
            counted(others, "more step", "more steps")
        });
    }
    let last = words.pop().unwrap_or_default();
    let mut out = words.join(", ");
    if !out.is_empty() {
        out.push_str(" and ");
    }
    out.push_str(&last);
    let mut chars = out.chars();
    let first = chars.next().map(|c| c.to_ascii_uppercase());
    first.into_iter().chain(chars).collect()
}

/// What stands before the title.
fn verb(step: &Step) -> &'static str {
    match (step.kind, step.running) {
        (StepKind::Command, false) => "Ran",
        (StepKind::Command, true) => "Running",
        (StepKind::Read, false) => "Read",
        (StepKind::Read, true) => "Reading",
        (StepKind::Change, false) if step.failed => "Edit",
        (StepKind::Change, false) => "Edited",
        (StepKind::Change, true) => "Editing",
        (StepKind::Search, false) => "Searched",
        (StepKind::Search, true) => "Searching",
        (StepKind::Agent, _) => "Agent",
        (StepKind::Other, _) => "",
    }
}

fn icon(kind: StepKind) -> char {
    let icon = match kind {
        StepKind::Command => Icon::Command,
        StepKind::Read => Icon::Read,
        StepKind::Change => Icon::Edit,
        StepKind::Search => Icon::Search,
        StepKind::Agent => Icon::Agent,
        StepKind::Other => return '·',
    };
    icon.words().chars().next().unwrap_or('·')
}

struct List<'a> {
    doc: Doc,
    steps: &'a [Step],
    width: u16,
    more: &'a dyn Fn(usize) -> bool,
}

/// Lays out the steps between two messages. `more` says of which one the
/// whole output shows.
pub fn steps(steps: &[Step], open: bool, width: u16, more: &dyn Fn(usize) -> bool) -> Doc {
    let mut list = List {
        doc: Doc::default(),
        steps,
        width,
        more,
    };
    if steps.len() == 1 {
        list.step(0);
        return list.doc;
    }
    let done = steps.iter().filter(|s| !s.running);
    if open {
        list.head(&steps.iter(), true);
        list.rule();
        for at in 0..steps.len() {
            list.step(at);
        }
        return list.doc;
    }
    if done.clone().next().is_some() {
        list.head(&done, false);
    }
    let running = steps.iter().enumerate().filter(|(_, s)| s.running);
    for (at, _) in running.take(AT_ONCE) {
        list.step(at);
    }
    list.doc
}

impl List<'_> {
    fn arrow(open: bool) -> Piece {
        let icon = if open { Icon::Open } else { Icon::Closed };
        let icon = icon.words().chars().next().unwrap_or('▸');
        Piece::fill(icon, 1, Style::FAINT)
    }

    /// Between the line of all steps and the steps.
    fn rule(&mut self) {
        let line = [Piece::fill('─', self.width, Style::LINE)];
        self.doc.row(&line, Kind::Text, false);
        if let Some(row) = self.doc.rows.last_mut() {
            row.edge = true;
        }
    }

    /// The one line all steps fold into.
    fn head<'a>(&mut self, steps: &(impl Iterator<Item = &'a Step> + Clone), open: bool) {
        let sum = |of: fn(&Step) -> usize| steps.clone().map(of).fold(0, usize::saturating_add);
        let failed = steps.clone().filter(|s| s.failed).count();
        let mut tail = vec![Self::arrow(open)];
        tail.extend(self.changed(sum(|s| s.added), sum(|s| s.removed)));
        if failed > 0 {
            tail.push(self.doc.say(&format!("{failed} failed"), Style::BAD));
        }
        let end = self.ends(&tail);
        let room = self.width.saturating_sub(end).saturating_sub(2);
        let title = self.doc.say(&summary(steps, room), Style::MUTED);
        self.doc
            .presses
            .push((self.doc.rows.len(), Press::Fold(None)));
        self.line(None, &[title], &tail);
    }

    fn changed(&mut self, added: usize, removed: usize) -> Vec<Piece> {
        let mut out = Vec::new();
        if added > 0 || removed > 0 {
            out.push(self.doc.say(&format!("+{added}"), Style::GOOD));
            out.push(self.doc.say(&format!("-{removed}"), Style::BAD));
        }
        out
    }

    /// Columns the end of a line takes, with the room before each part.
    fn ends(&self, tail: &[Piece]) -> u16 {
        let widths = tail
            .iter()
            .map(|p| p.width(&self.doc.text).saturating_add(2));
        widths.fold(0_u16, u16::saturating_add)
    }

    /// A row with a mark, words that are cut to fit, and an end that is not.
    fn line(&mut self, mark: Option<Piece>, words: &[Piece], tail: &[Piece]) {
        // Where it is too tight for both, the words are what counts.
        let tight = self.ends(tail).saturating_add(12) > self.width;
        let arrow = tail.first().is_some_and(|p| p.show != Show::Source);
        let kept = if tight {
            usize::from(arrow)
        } else {
            tail.len()
        };
        let tail = tail.get(..kept).unwrap_or_default();
        let end = self.ends(tail);
        let text = &self.doc.text;
        let marks = if mark.is_some() { 3 } else { 0 };
        let mut room = self.width.saturating_sub(marks).saturating_sub(end).max(4);
        let mut row = Vec::new();
        if let Some(mark) = mark {
            row.extend([mark, Piece::fill(' ', 2, Style::PLAIN)]);
        }
        for (n, word) in words.iter().enumerate() {
            if n > 0 {
                row.push(Piece::fill(' ', 1, Style::PLAIN));
            }
            let cut = shorten(text, *word, room);
            room = room.saturating_sub(cut.width(text)).saturating_sub(1);
            row.push(cut);
            if cut != *word {
                row.push(Piece::fill('…', 1, word.style));
                break;
            }
        }
        for (n, piece) in tail.iter().enumerate() {
            // `+2 -1` belongs together, and the arrow to its words.
            let less = n > 0 && piece.words(&self.doc.text).starts_with('-');
            let near = less || piece.show != Show::Source;
            row.push(Piece::fill(' ', if near { 1 } else { 2 }, Style::PLAIN));
            row.push(*piece);
        }
        self.doc.row(&row, Kind::Text, false);
    }

    fn step(&mut self, at: usize) {
        let Some(step) = self.steps.get(at) else {
            return;
        };
        let output = clean::clean(step.output.trim_end());
        let fold = !output.trim().is_empty();
        let mark = if step.running {
            Piece {
                show: Show::Spin,
                ..Piece::source(0, 0, Style::ACCENT)
            }
        } else {
            Piece::fill(icon(step.kind), 1, Style::MUTED)
        };
        let mut words = Vec::new();
        let verb = verb(step);
        if !verb.is_empty() {
            words.push(self.doc.say(verb, Style::MUTED));
        }
        words.push(self.doc.say(&clean::line(&step.title), Style::PLAIN));
        let mut tail = Vec::new();
        if fold {
            tail.push(Self::arrow(step.open));
        }
        tail.extend(self.changed(step.added, step.removed));
        if step.failed {
            tail.push(self.doc.say("failed", Style::BAD));
        }
        if fold {
            let press = (self.doc.rows.len(), Press::Fold(Some(at)));
            self.doc.presses.push(press);
        }
        self.line(Some(mark), &words, &tail);
        if step.open && fold {
            self.output(at, &output);
        }
    }

    /// What a step wrote, beside a line. A command says the most at its end,
    /// a file at its beginning.
    fn output(&mut self, at: usize, output: &str) {
        let Some(step) = self.steps.get(at) else {
            return;
        };
        let count = output.lines().count();
        let all = (self.more)(at);
        let most = if all { MOST } else { SHORT };
        let hidden = if count > most.saturating_add(1) {
            count.saturating_sub(most)
        } else {
            0
        };
        let end = step.kind == StepKind::Command;
        let skip = if end { hidden } else { 0 };
        let note = (hidden > 0).then(|| counted(hidden, "more line", "more lines"));
        if let Some(note) = note.as_ref().filter(|_| end) {
            self.note(note, at);
        }
        let diff = step.kind == StepKind::Change;
        let shown = count.saturating_sub(hidden);
        for line in output.lines().skip(skip).take(shown) {
            let style = match code::change(line) {
                shade if diff && shade != Style::PLAIN => shade,
                _ => Style::MUTED,
            };
            let piece = self.doc.say(line, style);
            let (from, to) = (super::doc::large(piece.from), super::doc::large(piece.to));
            let run = lines::tabs(&self.doc.text, (from, to), style);
            let room = Self::side();
            let margin = Margin {
                first: &room,
                rest: &room,
            };
            wrap(&mut self.doc, &run, margin, (self.width, Kind::Code));
        }
        if let Some(note) = note.filter(|_| !end) {
            self.note(&note, at);
        } else if all && count > SHORT {
            self.note("Show less", at);
        }
    }

    /// The line beside an output, under the mark of its step.
    fn side() -> [Piece; 2] {
        [
            Piece::fill('│', 1, Style::LINE),
            Piece::fill(' ', 2, Style::PLAIN),
        ]
    }

    fn note(&mut self, words: &str, at: usize) {
        plain::press(&mut self.doc, words, Press::More(Some(at)), &Self::side());
    }
}

/// The part of the words that fits, with room for an ellipsis.
fn shorten(text: &str, piece: Piece, room: u16) -> Piece {
    let words = piece.words(text);
    if columns(words) <= room {
        return piece;
    }
    let (mut used, mut end) = (0_u16, 0);
    for g in glyphs(words) {
        used = used.saturating_add(g.width);
        if used >= room {
            break;
        }
        end = g.to;
    }
    let from = super::doc::large(piece.from);
    piece.over(from, from.saturating_add(end))
}
