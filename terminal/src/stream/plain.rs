//! What a person wrote, as they wrote it, and other short texts.
use super::{
    clean,
    doc::{Doc, Kind, Piece, Press, Style, columns},
    lines,
    wrap::{Margin, wrap},
};
use crate::model::Entry;

/// Rows of a long message that show before it is opened.
const SHORT: usize = 12;
/// A message this much longer is shown whole anyway.
const SPARE: usize = 4;

/// A message of the person, its files below it.
pub fn said(body: &str, files: &[String], width: u16, whole: bool) -> Doc {
    let mut doc = Doc::new(clean::clean(body.trim_end()).into_owned());
    let mut at = 0;
    let size = doc.text.len();
    while at < size {
        let rest = doc.text.get(at..).unwrap_or_default();
        let end = rest.find('\n').map_or(size, |n| at.saturating_add(n));
        let words = rest.get(..end.saturating_sub(at)).unwrap_or_default();
        let (_, indent) = lines::indent(words);
        let hang = u16::try_from(indent).unwrap_or_default().min(width / 3);
        let run = lines::tabs(&doc.text, (at, end), Style::PLAIN);
        let hang = [Piece::fill(' ', hang, Style::PLAIN)];
        let margin = Margin {
            first: &[],
            rest: if indent > 0 { &hang } else { &[] },
        };
        wrap(&mut doc, &run, margin, (width, Kind::Text));
        at = end.saturating_add(1);
    }
    let all = doc.rows.len();
    if all > SHORT.saturating_add(SPARE) {
        if !whole {
            doc.rows.truncate(SHORT);
        }
        let words = if whole {
            "Show less"
        } else {
            "Show full message"
        };
        press(&mut doc, words, Press::More(None), 0);
    }
    attach(&mut doc, files, width);
    if doc.rows.is_empty() {
        doc.row(&[], Kind::Text, false);
    }
    doc
}

/// A row that is not part of the text, which does something.
pub fn press(doc: &mut Doc, words: &str, press: Press, indent: u16) {
    let piece = doc.say(words, Style::FAINT);
    doc.presses.push((doc.rows.len(), press));
    let room = Piece::fill(' ', indent, Style::PLAIN);
    let row = [room, piece];
    doc.row(
        row.get(usize::from(indent == 0)..).unwrap_or_default(),
        Kind::Text,
        false,
    );
}

/// The names of the files, as many in a row as fit.
fn attach(doc: &mut Doc, files: &[String], width: u16) {
    let mut row: Vec<Piece> = Vec::new();
    let mut used = 0_u16;
    for file in files {
        let name = clean::line(file.rsplit(['/', '\\']).next().unwrap_or_default());
        let wide = columns(&name).saturating_add(2);
        if !row.is_empty() && used.saturating_add(wide).saturating_add(2) > width {
            doc.row(&row, Kind::Text, false);
            row.clear();
            used = 0;
        }
        if !row.is_empty() {
            row.push(Piece::fill(' ', 2, Style::PLAIN));
            used = used.saturating_add(2);
        }
        row.push(Piece::fill('▪', 1, Style::FAINT));
        row.push(Piece::fill(' ', 1, Style::PLAIN));
        row.push(doc.say(&name, Style::MUTED));
        used = used.saturating_add(wide);
    }
    if !row.is_empty() {
        doc.row(&row, Kind::Text, false);
    }
}

/// The conversation went to another model.
fn handoff(model: &str, width: u16) -> Doc {
    let mut doc = Doc::default();
    let words = format!("Continued with {}", clean::line(model));
    let words = doc.say(&words, Style::MUTED);
    let used = words.width(&doc.text).saturating_add(2);
    let left = width.saturating_sub(used);
    let before = left.min(3);
    let mut row = Vec::new();
    if left > before {
        row.push(Piece::fill('─', before, Style::LINE));
        row.push(Piece::fill(' ', 1, Style::PLAIN));
    }
    row.push(words);
    if left > before {
        row.push(Piece::fill(' ', 1, Style::PLAIN));
        row.push(Piece::fill('─', left.saturating_sub(before), Style::LINE));
    }
    doc.row(&row, Kind::Text, false);
    doc
}

fn notice(words: &str, bad: bool, width: u16) -> Doc {
    let mut doc = Doc::new(clean::clean(words.trim()).replace('\n', " "));
    let style = if bad { Style::BAD } else { Style::MUTED };
    let run = [Piece::source(0, doc.text.len(), style)];
    let mark = [
        Piece::fill('!', 1, style.and(Style::BOLD)),
        Piece::fill(' ', 1, style),
    ];
    let room = [Piece::fill(' ', 2, style)];
    let margin = Margin {
        first: if bad { &mark } else { &[] },
        rest: if bad { &room } else { &[] },
    };
    wrap(&mut doc, &run, margin, (width, Kind::Text));
    doc
}

/// Lines between messages.
pub fn aside(entry: &Entry, width: u16) -> Doc {
    match entry {
        Entry::Handoff(model) => handoff(model, width),
        Entry::Notice { words, bad } => notice(words, *bad, width),
        _ => Doc::default(),
    }
}
