//! The keys and the pointer in a box.
use super::{
    Sheet,
    place::{Line, lines},
};
use crate::{
    act::{Act, Over, Waiting},
    draw::Area,
    write::{line_key, path},
};
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

/// Longest search or name.
const LONGEST: usize = 512;

/// What was typed in the message to open this box.
pub fn sign(kind: &Over) -> Option<&'static str> {
    match kind {
        Over::Files => Some("@"),
        Over::Skills => Some("$"),
        Over::Commands => Some("/"),
        _ => None,
    }
}

/// The words as they would stand in the message without this box.
fn typed(sheet: &Sheet, after: &str) -> Option<Act> {
    let sign = sign(&sheet.kind)?;
    Some(Act::Put(format!("{sign}{}{after}", sheet.find)))
}

pub fn key(sheet: &mut Sheet, key: KeyEvent) -> Option<Act> {
    let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
    let alt = key.modifiers.contains(KeyModifiers::ALT);
    let count = sheet.found().len();
    let last = count.saturating_sub(1);
    let page = sheet.spot.get().page.saturating_sub(1).max(1);
    match key.code {
        KeyCode::Esc => return Some(leave(sheet)),
        KeyCode::Char('c') if ctrl => return Some(leave(sheet)),
        KeyCode::Enter => return Some(choose(sheet)),
        KeyCode::Tab if sheet.kind == Over::Queue => return Some(waiting(sheet, Waiting::Now)),
        KeyCode::Delete if sheet.kind == Over::Queue => {
            return Some(waiting(sheet, Waiting::Drop));
        }
        KeyCode::Up | KeyCode::Down if ctrl || alt => {
            let up = key.code == KeyCode::Up;
            return Some(order(sheet, up));
        }
        KeyCode::Up | KeyCode::BackTab => sheet.at = sheet.at.checked_sub(1).unwrap_or(last),
        KeyCode::Char('p') if ctrl => sheet.at = sheet.at.checked_sub(1).unwrap_or(last),
        KeyCode::Down | KeyCode::Tab => down(sheet, last),
        KeyCode::Char('n') if ctrl => down(sheet, last),
        KeyCode::PageUp => sheet.at = sheet.at.saturating_sub(page),
        KeyCode::PageDown => sheet.at = sheet.at.saturating_add(page).min(last),
        KeyCode::Home => sheet.at = 0,
        KeyCode::End => sheet.at = last,
        KeyCode::Char(' ') if count == 0 && typed(sheet, "").is_some() => {
            return typed(sheet, " ");
        }
        KeyCode::Backspace if sheet.find.is_empty() && sign(&sheet.kind).is_some() => {
            return Some(Act::Put(String::new()));
        }
        _ => write(sheet, key),
    }
    Some(Act::Redraw)
}

fn down(sheet: &mut Sheet, last: usize) {
    let next = sheet.at.saturating_add(1);
    sheet.at = if next > last { 0 } else { next };
}

fn write(sheet: &mut Sheet, key: KeyEvent) {
    let full = sheet.field.text.len() >= LONGEST;
    if full && matches!(key.code, KeyCode::Char(_)) && key.modifiers.is_empty() {
        return;
    }
    if line_key(&mut sheet.field, key) {
        changed(sheet);
    }
}

/// The best match is chosen after every change of what is typed.
fn changed(sheet: &mut Sheet) {
    if sheet.find == sheet.field.text {
        return;
    }
    sheet.find.clone_from(&sheet.field.text);
    sheet.at = 0;
    sheet.sort();
}

/// Words pasted into the search, on one line.
pub fn paste(sheet: &mut Sheet, text: &str) -> Option<Act> {
    let line = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let room = LONGEST.saturating_sub(sheet.field.text.len());
    let end = line.floor_char_boundary(room);
    let fits = sheet.field.insert(line.get(..end)?).is_ok();
    changed(sheet);
    fits.then_some(Act::Redraw)
}

/// Closing leaves what was typed in the message.
fn leave(sheet: &Sheet) -> Act {
    let words = typed(sheet, "").filter(|_| !sheet.find.is_empty());
    words.unwrap_or(Act::CloseOver)
}

fn choose(sheet: &Sheet) -> Act {
    let words = sheet.find.trim().to_owned();
    match sheet.kind {
        Over::Rename { .. } | Over::Attach if words.is_empty() => return Act::Redraw,
        Over::Rename { thread } => {
            return Act::Rename {
                thread,
                title: words,
            };
        }
        Over::Attach => return Act::Attach(path(&words).unwrap_or(words)),
        _ => {}
    }
    match sheet.chosen() {
        Some(row) => row.act.clone(),
        None => typed(sheet, "").unwrap_or(Act::Redraw),
    }
}

fn waiting(sheet: &Sheet, what: Waiting) -> Act {
    match sheet.chosen().map(|row| &row.act) {
        Some(Act::Queued { at, .. }) => Act::Queued { at: *at, what },
        _ => Act::Redraw,
    }
}

/// Moves a waiting message, and the choice along with it.
fn order(sheet: &mut Sheet, up: bool) -> Act {
    let edge = if up {
        0
    } else {
        sheet.rows.len().saturating_sub(1)
    };
    if sheet.kind != Over::Queue || !sheet.find.is_empty() || sheet.at == edge {
        return Act::Redraw;
    }
    waiting(sheet, if up { Waiting::Earlier } else { Waiting::Later })
}

/// The pointer is here. True when that chose another row.
pub fn hover(sheet: &mut Sheet, x: u16, y: u16) -> bool {
    let spot = sheet.spot.get();
    let Area { y: first, .. } = spot.list;
    if !spot.list.holds(x, y) {
        return false;
    }
    let line = usize::from(y.saturating_sub(first)).saturating_add(spot.top);
    match lines(sheet, spot.airy).get(line) {
        Some(Line::Row(at)) if *at != sheet.at => {
            sheet.at = *at;
            true
        }
        _ => false,
    }
}

/// The wheel over a box. `lines` is negative upwards.
pub fn wheel(sheet: &mut Sheet, lines: i32) -> Option<Act> {
    let step = usize::try_from(lines.unsigned_abs()).ok()?;
    let last = sheet.found().len().saturating_sub(1);
    sheet.at = if lines < 0 {
        sheet.at.saturating_sub(step)
    } else {
        sheet.at.saturating_add(step).min(last)
    };
    Some(Act::Redraw)
}
