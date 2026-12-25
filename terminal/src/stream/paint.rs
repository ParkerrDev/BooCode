//! Puts the rows that are in view on the canvas.
use super::{
    View,
    cache::{Cache, Key, Shown},
    doc::{Piece, Press, Show, Style},
    select::Spot,
};
use crate::{
    act::Act,
    draw::{Area, Canvas, Ink, Look, columns},
    model::Entry,
};

const SPIN: [char; 8] = ['⠋', '⠙', '⠸', '⠴', '⠦', '⠇', '⠏', '⠛'];

fn ink(style: Style, look: &Look) -> Ink {
    let colors = [
        (Style::GOOD, look.good),
        (Style::BAD, look.bad),
        (Style::ACCENT, look.accent),
        (Style::LINE, look.line),
        (Style::FAINT, look.faint),
        (Style::CODE, look.code),
        (Style::KEY, look.key),
        (Style::STRING, look.string),
        (Style::NUMBER, look.number),
        (Style::KIND, look.kind),
        (Style::CALL, look.call),
        (Style::MUTED.and(Style::STRUCK), look.muted),
    ];
    let color = colors.iter().find(|(s, _)| style.has(*s));
    let mut ink = Ink::new(color.map_or(look.text, |(_, color)| *color));
    if style.has(Style::BOLD) {
        ink = ink.bold();
    }
    if style.has(Style::ITALIC) {
        ink = ink.italic();
    }
    if style.has(Style::LINK) {
        ink = ink.under();
    }
    ink
}

/// The conversation, below its title.
pub fn rows(canvas: &mut Canvas, area: Area, view: &View<'_>, cache: &mut Cache) {
    cache.shown.clear();
    let (mut slot, mut row) = (cache.was.slot, cache.was.row);
    for y in 0..area.h {
        let Some((height, inset)) = cache.slots.get(slot).map(|s| (s.height(), s.doc.shift)) else {
            break;
        };
        cache.shown.push(Shown {
            y: area.y.saturating_add(y),
            x: area.x.saturating_add(inset),
            slot,
            row,
        });
        row = row.saturating_add(1);
        if row >= height {
            (slot, row) = (slot.saturating_add(1), 0);
        }
    }
    cache.follow();
    let shown = std::mem::take(&mut cache.shown);
    for at in &shown {
        let line = Area::new(area.x, at.y, area.w, 1);
        draw_row(canvas, line, view, (cache, at));
    }
    cache.shown = shown;
}

fn draw_row(canvas: &mut Canvas, line: Area, view: &View<'_>, (cache, at): (&Cache, &Shown)) {
    let Some(slot) = cache.slots.get(at.slot) else {
        return;
    };
    let look = view.look;
    let Some(row) = slot.doc.rows.get(at.row) else {
        actions(canvas, line, view, (cache, at.slot));
        return;
    };
    if row.boxed
        && let Some(side) = slot.doc.wide.checked_sub(1)
    {
        let place = Area::new(at.x.saturating_add(side), at.y, 1, 1);
        canvas.put(place, "│", Ink::new(look.line));
    }
    let mut x = at.x;
    for piece in slot.doc.pieces(row) {
        let place = Area::new(x, at.y, line.right().saturating_sub(x), 1);
        x = put(canvas, place, (piece, &slot.doc.text), view);
        let target = piece.link.checked_sub(1).and_then(|n| {
            let n = usize::try_from(n).ok()?;
            slot.doc.links.get(n)
        });
        if let Some(url) = target {
            let place = Area {
                w: x.saturating_sub(place.x),
                ..place
            };
            canvas.link(place, url);
            canvas.zone(place, Act::Link(url.clone()));
        }
    }
    if slot.key == Key::Older {
        canvas.zone(line, Act::Older);
    }
    if let Some((key, press)) = cache.press_at(at.slot, at.row)
        && let Some(message) = key.message()
    {
        canvas.zone(line, act(message, press));
    }
    if !row.edge
        && let Some((from, to)) = cache.chosen(Spot {
            slot: at.slot,
            row: at.row,
            column: 0,
        })
    {
        let end = x.saturating_sub(at.x).max(1);
        // What is drawn before the words is not part of them.
        let pieces = slot.doc.pieces(row).iter();
        let lead = pieces.take_while(|p| p.show != Show::Source && p.to == p.from);
        let lead = lead.map(|p| p.width(&slot.doc.text)).sum::<u16>();
        let from = if lead < end { from.max(lead) } else { from };
        let (from, to) = (from.min(end), to.min(end));
        let first = at.x.saturating_add(from);
        canvas.tint(
            Area::new(first, at.y, to.saturating_sub(from), 1),
            look.line,
        );
    }
    mark(canvas, line, view, (cache, at));
}

pub fn act(message: i64, press: Press) -> Act {
    match press {
        Press::Fold(step) => Act::Fold { message, step },
        Press::More(step) => Act::More { message, step },
    }
}

fn put(canvas: &mut Canvas, area: Area, (piece, text): (&Piece, &str), view: &View<'_>) -> u16 {
    let ink = ink(piece.style, view.look);
    match piece.show {
        Show::Source => canvas.put(area, piece.words(text), ink),
        Show::Fill(' ', count) => area.x.saturating_add(count),
        Show::Fill(c, count) => {
            let words: String = (0..count.min(area.w)).map(|_| c).collect();
            canvas.put(area, &words, ink)
        }
        Show::Spin => {
            let turn = view.beat.checked_rem(SPIN.len()).unwrap_or_default();
            let turn = SPIN.get(turn).copied().unwrap_or('⠋');
            canvas.put(area, turn.encode_utf8(&mut [0; 4]), ink)
        }
        Show::Break => area.x,
    }
}

/// A thin line beside what the keys are on.
fn mark(canvas: &mut Canvas, line: Area, view: &View<'_>, (cache, at): (&Cache, &Shown)) {
    if !view.focused || line.x == 0 || !cache.is_target(at.slot, at.row) {
        return;
    }
    let place = Area::new(line.x.saturating_sub(2), at.y, 1, 1);
    canvas.put(place, "▎", Ink::new(view.look.muted));
}

/// What can be done with this message, and what the buttons say. While the
/// keys are here each begins with its letter.
fn offers((id, body, own): (i64, &str, bool), thread: i64, keys: bool) -> Vec<(String, Act)> {
    let list = [
        ("copy", Some(Act::Copy(body.to_owned()))),
        ("quote", Some(Act::Quote(body.to_owned()))),
        (
            "reuse",
            (own && id > 0).then_some(Act::Reuse { message: id }),
        ),
        (
            "fork",
            (id > 0).then_some(Act::Fork {
                thread,
                message: id,
            }),
        ),
    ];
    let list = list.into_iter().filter_map(|(name, act)| {
        let words = if keys {
            format!("{} {name}", name.get(..1).unwrap_or_default())
        } else {
            name.to_owned()
        };
        Some((words, act?))
    });
    list.collect()
}

/// What can be done with a message, in the room below it. It shows where
/// the last click was and where the keys are.
fn actions(canvas: &mut Canvas, line: Area, view: &View<'_>, (cache, at): (&Cache, usize)) {
    let keys = view.focused && cache.at.is_some_and(|(key, _)| cache.is_key(at, key));
    if !keys && cache.pointed != Some(at) {
        return;
    }
    let thread = view.pane.thread;
    let Some(entry) = Cache::entry(view.pane, at) else {
        return;
    };
    let (id, body, own) = match entry {
        Entry::Said { id, body, .. } => (*id, body, true),
        Entry::Reply { id, body } => (*id, body, false),
        _ => return,
    };
    let list = offers((id, body, own), thread, keys);
    let wide = list
        .iter()
        .map(|(words, _)| columns(words).saturating_add(3));
    let wide = wide.fold(0_u16, u16::saturating_add).saturating_sub(3);
    // Below a bubble they end where it ends.
    let mut x = if own {
        line.right()
            .saturating_sub(wide.saturating_add(1))
            .max(line.x)
    } else {
        line.x
    };
    for (words, act) in list {
        let width = columns(&words);
        if x.saturating_add(width) > line.right() {
            break;
        }
        let place = Area {
            x,
            w: width,
            ..line
        };
        canvas.put(place, &words, Ink::new(view.look.faint));
        if keys {
            let first = Area { w: 1, ..place };
            canvas.put(
                first,
                words.get(..1).unwrap_or_default(),
                Ink::new(view.look.muted),
            );
        }
        canvas.zone(place, act);
        x = x.saturating_add(width).saturating_add(3);
    }
}

/// Shows that the newest message is further down, and goes there.
pub fn latest(canvas: &mut Canvas, area: Area, look: &Look, fresh: bool) {
    let words = if fresh {
        " ↓ new messages below "
    } else {
        " ↓ latest "
    };
    let width = columns(words);
    if area.h < 3 || area.w < width {
        return;
    }
    let x = area.x.saturating_add(area.w.saturating_sub(width) / 2);
    let place = Area::new(x, area.bottom().saturating_sub(1), width, 1);
    let color = if fresh { look.accent } else { look.muted };
    canvas.fill(place, look.ground);
    canvas.put(place, words, Ink::new(color));
    canvas.zone(place, Act::Latest);
}

/// The copy button of every block of code, in the top of its box.
pub fn codes(canvas: &mut Canvas, area: Area, look: &Look, cache: &Cache) {
    const WORDS: &str = " copy ";
    for shown in &cache.shown {
        let Some(slot) = cache.slots.get(shown.slot) else {
            continue;
        };
        if slot.doc.rows.get(shown.row).is_none_or(|r| !r.edge) {
            continue;
        }
        // They are in the order of their rows.
        let codes = &slot.doc.codes;
        let at = codes.partition_point(|c| c.row < shown.row);
        let Some(code) = codes.get(at).filter(|c| c.row == shown.row) else {
            continue;
        };
        let line = Area::new(area.x, shown.y, area.w.saturating_sub(2), 1);
        let x = canvas.put_right(line, WORDS, Ink::new(look.muted));
        let place = Area::new(x, shown.y, columns(WORDS), 1);
        canvas.zone(place, Act::Copy(slot.doc.code(code)));
    }
}
