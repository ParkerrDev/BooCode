//! What each key does while a message is written.
use super::{
    edit::{Cut, Step},
    told, working,
};
use crate::{
    act::{Act, Over},
    model::{Entry, Pane, Write},
};
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

/// Where the `@`, `$` or `/` word before the cursor starts.
pub fn mention(write: &Write) -> Option<usize> {
    let head = write.text.get(..write.at)?;
    let gap = head.char_indices().rev().find(|(_, c)| c.is_whitespace());
    let from = gap.map_or(0, |(at, c)| at.saturating_add(c.len_utf8()));
    let sign = head.get(from..)?.chars().next()?;
    (matches!(sign, '@' | '$') || (sign == '/' && from == 0)).then_some(from)
}

/// Whether the word at `at` names a file, a skill or a command.
pub fn named(text: &str, at: usize) -> bool {
    let mut word = text.get(at..).unwrap_or_default().chars();
    let sign = word.next();
    let more = word.next().is_some_and(|c| match sign {
        Some('@') => !c.is_whitespace(),
        Some('$') => c.is_alphabetic(),
        Some('/') => at == 0 && c.is_alphabetic(),
        _ => false,
    });
    let before = text.get(..at).and_then(|t| t.chars().next_back());
    more && before.is_none_or(char::is_whitespace)
}

pub fn key(pane: &mut Pane, key: KeyEvent) -> Option<Act> {
    let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
    let alt = key.modifiers.contains(KeyModifiers::ALT);
    let shift = key.modifiers.contains(KeyModifiers::SHIFT);
    let wide = ctrl || alt;
    match key.code {
        KeyCode::Enter if shift || alt => Some(told(pane.write.insert("\n"))),
        KeyCode::Enter => send(pane, false),
        KeyCode::Tab if !wide && working(pane) => send(pane, true),
        KeyCode::Esc => {
            pane.write.chosen()?;
            pane.write.mark = None;
            Some(Act::Redraw)
        }
        KeyCode::Backspace if !wide => back(pane),
        KeyCode::Backspace => cut(pane, Cut::WordLeft),
        KeyCode::Delete if wide => cut(pane, Cut::WordRight),
        KeyCode::Delete => cut(pane, Cut::Right),
        KeyCode::Up if !wide && !shift => up(pane),
        KeyCode::Char(c) if ctrl => shell(pane, (c, shift)),
        KeyCode::Char(c) if alt => meta(pane, c),
        KeyCode::Char(c) => letter(pane, c),
        code => step(pane, code, (wide, shift)),
    }
}

/// Edits without a selection of the words, for boxes with one line of text.
pub fn line_key(write: &mut Write, key: KeyEvent) -> bool {
    let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
    let alt = key.modifiers.contains(KeyModifiers::ALT);
    let shift = key.modifiers.contains(KeyModifiers::SHIFT);
    let wide = ctrl || alt;
    let what = match key.code {
        KeyCode::Char(c) if !wide => return write.letter(c).is_ok(),
        KeyCode::Left | KeyCode::Right => {
            let Some(step) = step_of(key.code, wide) else {
                return false;
            };
            write.go(step, shift);
            return true;
        }
        KeyCode::Char('a') if ctrl => {
            write.go(Step::LineStart, false);
            return true;
        }
        KeyCode::Char('e') if ctrl => {
            write.go(Step::LineEnd, false);
            return true;
        }
        KeyCode::Char('z') if ctrl => return write.undo(),
        KeyCode::Char('y') if ctrl => return write.redo(),
        KeyCode::Backspace if wide => Cut::WordLeft,
        KeyCode::Backspace => Cut::Left,
        KeyCode::Delete => Cut::Right,
        KeyCode::Char('h') if ctrl => Cut::Left,
        KeyCode::Char('w') if ctrl => Cut::Chunk,
        KeyCode::Char('u') if ctrl => Cut::LineStart,
        _ => return false,
    };
    write.cut(what);
    true
}

fn send(pane: &Pane, queue: bool) -> Option<Act> {
    let empty = pane.write.text.trim().is_empty() && pane.write.files.is_empty();
    (!empty).then_some(Act::Send { queue })
}

fn cut(pane: &mut Pane, what: Cut) -> Option<Act> {
    if pane.write.text.is_empty() {
        return None;
    }
    pane.write.cut(what);
    Some(Act::Redraw)
}

/// Back in an empty box takes the last file away.
fn back(pane: &mut Pane) -> Option<Act> {
    if pane.write.text.is_empty() {
        let last = pane.write.files.len().checked_sub(1)?;
        return Some(Act::Detach(last));
    }
    cut(pane, Cut::Left)
}

/// Up brings the last message back, but only into an empty box.
fn up(pane: &mut Pane) -> Option<Act> {
    if !pane.write.text.is_empty() {
        pane.write.go(Step::Up, false);
        return Some(Act::Redraw);
    }
    let last = pane.entries.iter().rev().find_map(|entry| match entry {
        Entry::Said { body, .. } if !body.trim().is_empty() => Some(body.clone()),
        _ => None,
    })?;
    Some(told(pane.write.insert(&last)))
}

fn step_of(code: KeyCode, wide: bool) -> Option<Step> {
    Some(match (code, wide) {
        (KeyCode::Left, false) => Step::Left,
        (KeyCode::Right, false) => Step::Right,
        (KeyCode::Left, true) => Step::WordLeft,
        (KeyCode::Right, true) => Step::WordRight,
        (KeyCode::Home, false) => Step::Home,
        (KeyCode::End, false) => Step::End,
        (KeyCode::Home, true) => Step::First,
        (KeyCode::End, true) => Step::Last,
        (KeyCode::Up, false) => Step::Up,
        (KeyCode::Down, false) => Step::Down,
        _ => return None,
    })
}

/// An empty box leaves these keys to the conversation, and so does one whose
/// cursor is there already.
fn step(pane: &mut Pane, code: KeyCode, (wide, shift): (bool, bool)) -> Option<Act> {
    let (at, end) = (pane.write.at, pane.write.text.len());
    let there = match code {
        KeyCode::Home if wide && !shift => at == 0,
        KeyCode::End if wide && !shift => at == end,
        _ => end == 0,
    };
    if there {
        return None;
    }
    pane.write.go(step_of(code, wide)?, shift);
    Some(Act::Redraw)
}

/// The keys of a shell. Where one has nothing to do here, `app` may use it.
fn shell(pane: &mut Pane, (c, shift): (char, bool)) -> Option<Act> {
    let write = &mut pane.write;
    match c.to_ascii_lowercase() {
        'j' => return Some(told(write.insert("\n"))),
        'z' | 'y' | '_' | '/' | '7' => {
            let known = write.memory.known();
            let back = c != 'y' && !shift;
            let _moved = if back { write.undo() } else { write.redo() };
            return known.then_some(Act::Redraw);
        }
        'c' => {
            let words = write.chosen_text()?.to_owned();
            write.mark = None;
            return Some(Act::Copy(words));
        }
        'x' => {
            let words = write.chosen_text()?.to_owned();
            write.cut(Cut::Left);
            return Some(Act::Copy(words));
        }
        _ => {}
    }
    if write.text.is_empty() {
        // One word too many taken away must not reach the pane behind.
        let still = matches!(c, 'w' | 'u' | 'h' | 'd') && write.memory.known();
        return still.then_some(Act::Redraw);
    }
    write.settle();
    let last = write.at == write.text.len() && write.chosen().is_none();
    match c.to_ascii_lowercase() {
        'a' => write.go(Step::LineStart, shift),
        'e' => write.go(Step::LineEnd, shift),
        'w' => write.cut(Cut::Chunk),
        'u' => write.cut(Cut::LineStart),
        'h' => write.cut(Cut::Left),
        'd' if !last => write.cut(Cut::Right),
        _ => return None,
    }
    Some(Act::Redraw)
}

fn meta(pane: &mut Pane, c: char) -> Option<Act> {
    let write = &mut pane.write;
    if write.text.is_empty() {
        return None;
    }
    match c.to_ascii_lowercase() {
        'a' => {
            write.go(Step::First, false);
            write.go(Step::Last, true);
        }
        'b' => write.go(Step::WordLeft, false),
        'f' => write.go(Step::WordRight, false),
        'd' => write.cut(Cut::WordRight),
        // Ctrl+k finds threads and commands, here too.
        'k' => write.cut(Cut::LineEnd),
        _ => return None,
    }
    Some(Act::Redraw)
}

fn letter(pane: &mut Pane, c: char) -> Option<Act> {
    if c.is_control() {
        return None;
    }
    let write = &mut pane.write;
    if c == '?' && write.text.is_empty() {
        return Some(Act::Over(Over::Keys));
    }
    if let Err(full) = write.letter(c) {
        return Some(told(Err(full)));
    }
    let start = write.at.saturating_sub(c.len_utf8());
    let list = match c {
        '@' => Over::Files,
        '$' => Over::Skills,
        '/' => Over::Commands,
        _ => return Some(Act::Redraw),
    };
    // Only where a word begins: an address or a price is plain text.
    let begins = mention(write) == Some(start) && write.at == write.text.len()
        || mention(write) == Some(start)
            && super::text::tail(&write.text, write.at).starts_with(char::is_whitespace);
    Some(if begins { Act::Over(list) } else { Act::Redraw })
}
