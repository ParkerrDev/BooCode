//! What a person wrote, as they wrote it, and other short texts.
use super::{
    clean,
    doc::{Doc, Kind, Piece, Press, Show, Style, columns},
    lines,
    wrap::{Margin, wrap},
};
use crate::{draw::Icon, model::Entry};

/// Rows of a long message that show before it is opened.
const SHORT: usize = 12;
/// A message this much longer is shown whole anyway.
const SPARE: usize = 4;

/// The left side of a bubble and the room inside it.
const SIDE: [Piece; 2] = [
    Piece {
        from: 0,
        to: 0,
        show: Show::Fill('│', 1),
        style: Style::LINE,
        link: 0,
    },
    Piece {
        from: 0,
        to: 0,
        show: Show::Fill(' ', 1),
        style: Style::PLAIN,
        link: 0,
    },
];

/// A message of the person, its files below it: a bubble at the right, as
/// wide as its words need.
pub fn said(body: &str, files: &[String], width: u16, whole: bool) -> Doc {
    let mut doc = Doc::new(clean::clean(body.trim_end()).into_owned());
    // The top of the bubble. How wide it is shows when the rest is there.
    doc.row(&[], Kind::Text, false);
    let most = if width < 36 {
        width
    } else {
        width.saturating_sub(width / 4)
    };
    // Both sides and the room inside them.
    words(&mut doc, files, most.saturating_sub(2), whole);
    let rows = doc.rows.iter().skip(1);
    let wide = rows.map(|row| {
        let widths = doc.pieces(row).iter().map(|p| p.width(&doc.text));
        widths.fold(2_u16, u16::saturating_add)
    });
    let wide = wide.max().unwrap_or_default().max(5).min(width);
    doc.boxed(1);
    doc.edge(&[], None, (['╰', '╯'], wide));
    doc.edge(&[], None, (['╭', '╮'], wide));
    if let (Some(top), Some(first)) = (doc.rows.pop(), doc.rows.first_mut()) {
        *first = top;
    }
    doc.wide = wide;
    doc.shift = width.saturating_sub(wide);
    doc
}

/// The rows of a bubble, each with its left side.
fn words(doc: &mut Doc, files: &[String], width: u16, whole: bool) {
    let mut at = 0;
    let size = doc.text.len();
    while at < size {
        let rest = doc.text.get(at..).unwrap_or_default();
        let end = rest.find('\n').map_or(size, |n| at.saturating_add(n));
        let words = rest.get(..end.saturating_sub(at)).unwrap_or_default();
        let (_, indent) = lines::indent(words);
        let hang = u16::try_from(indent).unwrap_or_default().min(width / 3);
        let run = lines::tabs(&doc.text, (at, end), Style::PLAIN);
        let [bar, room] = SIDE;
        let hang = [bar, room, Piece::fill(' ', hang, Style::PLAIN)];
        let margin = Margin {
            first: &SIDE,
            rest: if indent > 0 { &hang } else { &SIDE },
        };
        wrap(doc, &run, margin, (width, Kind::Text));
        at = end.saturating_add(1);
    }
    // The top of the bubble is the first row.
    let all = doc.rows.len().saturating_sub(1);
    if all > SHORT.saturating_add(SPARE) {
        if !whole {
            doc.rows.truncate(SHORT.saturating_add(1));
        }
        let words = if whole {
            "Show less"
        } else {
            "Show full message"
        };
        press(doc, words, Press::More(None), &SIDE);
    }
    attach(doc, files, width);
    if doc.rows.len() < 2 {
        doc.row(&SIDE, Kind::Text, false);
    }
}

/// A row that is not part of the text, which does something.
pub fn press(doc: &mut Doc, words: &str, press: Press, margin: &[Piece]) {
    let piece = doc.say(words, Style::FAINT);
    doc.presses.push((doc.rows.len(), press));
    let mut row = margin.to_vec();
    row.push(piece);
    doc.row(&row, Kind::Text, false);
}

/// The names of the files, as many in a row as fit.
fn attach(doc: &mut Doc, files: &[String], width: u16) {
    let width = width.saturating_sub(2);
    let mut row = SIDE.to_vec();
    let mut used = 0_u16;
    for file in files {
        let name = clean::line(file.rsplit(['/', '\\']).next().unwrap_or_default());
        let wide = columns(&name).saturating_add(2);
        if used > 0 && used.saturating_add(wide).saturating_add(2) > width {
            doc.row(&row, Kind::Text, false);
            row.truncate(SIDE.len());
            used = 0;
        }
        if used > 0 {
            row.push(Piece::fill(' ', 2, Style::PLAIN));
            used = used.saturating_add(2);
        }
        let icon = Icon::Attach.words().chars().next().unwrap_or('+');
        row.push(Piece::fill(icon, 1, Style::FAINT));
        row.push(Piece::fill(' ', 1, Style::PLAIN));
        row.push(doc.say(&name, Style::MUTED));
        used = used.saturating_add(wide);
    }
    if used > 0 {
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
    let before = left / 2;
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
