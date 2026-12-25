//! The card in place of the box while the agent waits for an answer. Yes is
//! only possible after every line of the request was on the screen.
use super::{
    edit::Read,
    wrap::{Row, rows},
};
use crate::{
    act::Act,
    draw::{Area, Canvas, Ink, Look, columns},
    model::{Ask, Need, Pane},
};
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use std::{
    fmt::Write as _,
    hash::{DefaultHasher, Hash, Hasher},
};

/// The narrowest text a request can be read at.
const NARROW: u16 = 8;

struct Answer {
    words: &'static str,
    act: Act,
    /// It lets the agent go on.
    yes: bool,
}

fn answers(ask: &Ask, thread: i64) -> Vec<Answer> {
    let answer = |words, act, yes| Answer { words, act, yes };
    let once = || answer("Allow once", Act::Permission { allow: true }, true);
    let deny = answer("Deny", Act::Permission { allow: false }, false);
    match ask.need {
        Need::Tool => vec![once(), deny],
        Need::Root => vec![
            once(),
            answer("Sudo access for this thread", Act::Trust, true),
            deny,
        ],
        Need::Password => vec![
            answer("Open it in the app", Act::ToDesktop(thread), false),
            deny,
        ],
    }
}

fn head(ask: &Ask) -> &'static str {
    match ask.need {
        Need::Tool => "Allow this?",
        Need::Root => "Run this as root?",
        Need::Password => "The app needs your password once",
    }
}

/// Characters that leave no trace on a screen or turn the text around.
fn hidden(c: char) -> bool {
    (c.is_control() && !matches!(c, '\n' | '\t'))
        || matches!(u32::from(c),
            0xad | 0x34f | 0x61c | 0x115f | 0x1160 | 0x17b4 | 0x17b5 | 0x180b..=0x180f
            | 0x200b..=0x200f | 0x2028..=0x202e | 0x2060..=0x206f | 0x3164 | 0xfeff
            | 0xffa0 | 0xfff0..=0xfffb | 0x1d173..=0x1d17a | 0xe0000..=0xe0fff)
}

/// The request with nothing in it that a person could not see.
fn plain(words: &str) -> String {
    let mut out = String::with_capacity(words.len());
    for c in words.trim_end().replace("\r\n", "\n").chars() {
        if hidden(c) {
            let _written = write!(out, "\\u{{{:x}}}", u32::from(c));
        } else {
            out.push(c);
        }
    }
    out
}

/// What is asked, then why, and how many bytes the first takes.
fn request(ask: &Ask) -> (String, usize) {
    let what = plain(&ask.what);
    let size = what.len();
    let why = plain(&ask.why);
    if why.is_empty() {
        (what, size)
    } else {
        (what + "\n" + &why, size)
    }
}

/// Names this request as it is broken at this width.
fn name(ask: &Ask, width: u16) -> u64 {
    let mut hash = DefaultHasher::new();
    (&ask.ticket, &ask.what, &ask.why, ask.need, width).hash(&mut hash);
    hash.finish()
}

/// Lines of the answers: buttons side by side where the screen has the room,
/// or one below the other.
fn offers(answers: &[Answer], width: u16, screen: u16) -> (u16, bool) {
    let wide = answers.iter().map(button).fold(0, u16::saturating_add);
    let buttons = screen >= 24 && wide <= width.saturating_sub(4);
    (if buttons { 3 } else { count(answers) }, buttons)
}

/// Columns of one answer as a button, with the gap after it.
fn button(answer: &Answer) -> u16 {
    columns(answer.words).saturating_add(7)
}

/// Room for the request in a card of this size. The blank line before the
/// answers goes first when it is tight.
fn body(card: u16, answers: u16) -> (u16, u16) {
    let blank = u16::from(card >= 9);
    let rest = card.saturating_sub(2).saturating_sub(answers);
    (rest.saturating_sub(blank), blank)
}

fn count(answers: &[Answer]) -> u16 {
    u16::try_from(answers.len()).unwrap_or(u16::MAX)
}

pub fn height(pane: &Pane, width: u16, screen: u16) -> u16 {
    let Some(ask) = &pane.ask else { return 0 };
    let (offered, _) = offers(&answers(ask, pane.thread), width, screen);
    let (words, _) = request(ask);
    let lines = rows(&words, usize::from(width.saturating_sub(4))).len();
    let lines = u16::try_from(lines).unwrap_or(u16::MAX);
    let need = lines.saturating_add(offered).saturating_add(3);
    need.min((screen.saturating_mul(2) / 3).max(offered.saturating_add(3)))
}

pub fn draw(canvas: &mut Canvas, area: Area, pane: &Pane, focus: bool, look: &Look) {
    let Some(ask) = &pane.ask else { return };
    let edge = if focus {
        look.warn
    } else {
        look.soft(look.warn, 45)
    };
    canvas.frame(area, "", Ink::new(edge));
    let title = format!(" {} ", head(ask));
    canvas.put(
        area.line(0).inside(2, 0),
        &title,
        Ink::new(look.warn).bold(),
    );
    let offered = answers(ask, pane.thread);
    let inner = area.inside(2, 1);
    let (high, buttons) = offers(&offered, area.w, canvas.area.h);
    let (lines, blank) = body(area.h, high);
    let (words, below) = inner.top(lines);
    let read = show(canvas, words, pane, look);
    under(canvas, area, (pane, read), look);
    let list = below.top(blank).1;
    let on = chosen(pane, ask);
    let full = read.seen >= read.lines;
    let mut room = list;
    for (at, answer) in offered.iter().enumerate() {
        let state = (on == Some(at), full || !answer.yes);
        if buttons {
            let (own, rest) = room.left(button(answer));
            press(canvas, own, (at, answer), state, look);
            room = rest;
        } else {
            option(canvas, room.line(0), (at, answer), state, look);
            room = room.top(1).1;
        }
    }
}

/// In the lower edge: what the app has to say, and how much is left to read.
fn under(canvas: &mut Canvas, area: Area, (pane, read): (&Pane, Read), look: &Look) {
    let bottom = area.line(area.h.saturating_sub(1)).inside(2, 0);
    let mut room = bottom;
    if read.lines > read.page {
        let last = read.top.saturating_add(read.page).min(read.lines);
        let left = read.lines.saturating_sub(last);
        let note = if left > 0 {
            format!(" {left} more below, pgdn ")
        } else {
            format!(" All {} lines, pgup ", read.lines)
        };
        let x = canvas.put_right(bottom, &note, Ink::new(look.muted));
        room = bottom.left(x.saturating_sub(bottom.x)).0;
    }
    if !pane.notice.is_empty() {
        canvas.put(room, &format!(" {} ", pane.notice), Ink::new(look.text));
    }
}

/// An answer as a button with its number.
fn press(
    canvas: &mut Canvas,
    own: Area,
    (at, answer): (usize, &Answer),
    (on, free): (bool, bool),
    look: &Look,
) {
    let own = own.left(own.w.saturating_sub(1)).0;
    if own.h < 3 {
        return;
    }
    let edge = if on { look.text } else { look.line };
    let inner = canvas.frame(own, "", Ink::new(edge)).inside(1, 0);
    let ink = Ink::new(if free { look.text } else { look.faint });
    canvas.put(inner, answer.words, if on { ink.bold() } else { ink });
    let number = at.saturating_add(1).to_string();
    canvas.put_right(inner, &number, Ink::new(look.muted));
    canvas.zone(
        own,
        if free {
            answer.act.clone()
        } else {
            Act::Redraw
        },
    );
}

/// Draws the request from where it is scrolled to, and notes which lines have
/// been on the screen.
fn show(canvas: &mut Canvas, place: Area, pane: &Pane, look: &Look) -> Read {
    let Some(ask) = &pane.ask else {
        return Read::default();
    };
    let (words, size) = request(ask);
    let rows = rows(&words, usize::from(place.w));
    // Only what is on the canvas was seen.
    let bottom = place.bottom().min(canvas.area.bottom());
    let whole = place.w >= NARROW && place.right() <= canvas.area.right();
    let shown = if whole {
        bottom.saturating_sub(place.y)
    } else {
        0
    };
    let shown = usize::from(shown);
    let key = name(ask, place.w);
    let old = pane.write.memory.read.get();
    let old = if old.key == key { old } else { Read::default() };
    let top = old.top.min(rows.len().saturating_sub(shown));
    for (line, row) in (0..place.h).zip(rows.iter().skip(top)) {
        let color = if row.start < size.max(1) {
            look.text
        } else {
            look.muted
        };
        let text = part(&words, *row);
        canvas.put(place.line(line), text.trim_end(), Ink::new(color));
    }
    let last = top.saturating_add(shown).min(rows.len());
    let seen = if top <= old.seen {
        last.max(old.seen)
    } else {
        old.seen
    };
    let read = Read {
        key,
        top,
        seen,
        lines: rows.len(),
        page: shown,
        area: place,
    };
    pane.write.memory.read.set(read);
    read
}

fn part(words: &str, row: Row) -> String {
    super::text::shown(words.get(row.start..row.end).unwrap_or_default())
}

fn option(
    canvas: &mut Canvas,
    line: Area,
    (at, answer): (usize, &Answer),
    (on, free): (bool, bool),
    look: &Look,
) {
    if line.h == 0 {
        return;
    }
    let bar = Area {
        x: line.x.saturating_sub(1),
        w: line.w.saturating_add(2),
        ..line
    };
    let (mark, line) = line.left(2);
    if on {
        canvas.put(mark, "›", Ink::new(look.warn).bold());
    }
    let (number, words) = line.left(3);
    canvas.put(
        number,
        &format!("{}", at.saturating_add(1)),
        Ink::new(look.muted),
    );
    let ink = Ink::new(if free { look.text } else { look.faint });
    let end = canvas.put(words, answer.words, if on { ink.bold() } else { ink });
    if free {
        canvas.zone(bar, answer.act.clone());
    } else {
        let rest = words.left(end.saturating_add(2).saturating_sub(words.x)).1;
        let why = "read to the end first";
        // Where it does not fit, the edge below still says there is more.
        if columns(why) <= rest.w {
            canvas.put_right(rest, why, Ink::new(look.muted));
        }
        canvas.zone(bar, Act::Redraw);
    }
}

fn seen_all(pane: &Pane) -> bool {
    let Some(ask) = &pane.ask else { return false };
    let read = pane.write.memory.read.get();
    read.key == name(ask, read.area.w) && read.lines > 0 && read.seen >= read.lines
}

pub fn may_allow(pane: &Pane) -> bool {
    let password = pane.ask.as_ref().is_some_and(|a| a.need == Need::Password);
    !password && seen_all(pane)
}

/// The answer the keys are on. While a message was being written there is none
/// at first, so a key meant for the message cannot answer.
fn chosen(pane: &Pane, ask: &Ask) -> Option<usize> {
    let name = name(ask, 0);
    match pane.write.memory.choice {
        Some((of, at)) if of == name => Some(at),
        _ => pane.write.text.is_empty().then_some(0),
    }
}

/// Scrolls the request. False when all of it is shown.
pub fn scroll(pane: &mut Pane, lines: i32) -> bool {
    let mut read = pane.write.memory.read.get();
    if read.lines <= read.page {
        return false;
    }
    let step = usize::try_from(lines.unsigned_abs()).unwrap_or(usize::MAX);
    let most = read.lines.saturating_sub(read.page);
    read.top = if lines < 0 {
        read.top.saturating_sub(step)
    } else {
        // Never over lines that were not shown.
        read.top.saturating_add(step.min(read.page)).min(most)
    };
    pane.write.memory.read.set(read);
    true
}

pub fn key(pane: &mut Pane, key: KeyEvent) -> Option<Act> {
    let ask = pane.ask.as_ref()?;
    let of = name(ask, 0);
    let offered = answers(ask, pane.thread);
    let on = chosen(pane, ask);
    let far = i32::try_from(pane.write.memory.read.get().page).unwrap_or(1);
    let last = offered.len().saturating_sub(1);
    let plain = !key
        .modifiers
        .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT);
    let alt = key.modifiers == KeyModifiers::ALT;
    let picked = match key.code {
        KeyCode::Up | KeyCode::Left if plain => Some(on.map_or(last, |n| n.saturating_sub(1))),
        KeyCode::Down | KeyCode::Right if plain => {
            Some(on.map_or(0, |n| n.saturating_add(1).min(last)))
        }
        KeyCode::PageUp => return scroll(pane, far.saturating_neg()).then_some(Act::Redraw),
        KeyCode::PageDown => return scroll(pane, far).then_some(Act::Redraw),
        KeyCode::Char(' ') if plain => {
            scroll(pane, far);
            return Some(Act::Redraw);
        }
        KeyCode::Char('y') if alt => return Some(give(pane, offered.first()?)),
        KeyCode::Char('n') if alt => return Some(give(pane, offered.last()?)),
        KeyCode::Char(c @ '1'..='9') if plain => {
            let digit = usize::try_from(c.to_digit(10)?).ok()?;
            let at = digit.checked_sub(1)?;
            let answer = offered.get(at)?;
            // Mid sentence a digit only points, and Enter answers.
            if pane.write.text.is_empty() {
                return Some(give(pane, answer));
            }
            Some(at)
        }
        KeyCode::Enter if plain => {
            return match on.and_then(|at| offered.get(at)) {
                Some(answer) => Some(give(pane, answer)),
                None => Some(Act::Redraw),
            };
        }
        // Letters belong to a message, and there is no box for one now.
        KeyCode::Char(_) if plain => return Some(Act::Redraw),
        _ => return None,
    };
    pane.write.memory.choice = picked.map(|at| (of, at));
    Some(Act::Redraw)
}

/// Yes before the end was on the screen shows the next page instead.
fn give(pane: &mut Pane, answer: &Answer) -> Act {
    if answer.yes && !may_allow(pane) {
        let far = i32::try_from(pane.write.memory.read.get().page).unwrap_or(1);
        scroll(pane, far);
        return Act::Redraw;
    }
    answer.act.clone()
}
