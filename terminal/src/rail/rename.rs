//! A title that is changed where it stands.
use crate::{
    act::Act,
    model::{Rail, Rename, Write},
};
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use unicode_segmentation::UnicodeSegmentation;

/// Bytes a title can have here.
const MOST: usize = 400;

pub fn begin(rail: &mut Rail, thread: i64) {
    let Some(card) = rail.cards.iter().find(|c| c.id == thread) else {
        return;
    };
    let text = card.title.clone();
    let write = Write {
        at: text.len(),
        text,
        ..Write::default()
    };
    rail.rename = Some(Rename { thread, write });
    rail.loose = false;
}

pub fn insert(write: &mut Write, words: &str) {
    let clean = words.split(char::is_control).collect::<Vec<_>>().join(" ");
    if write.text.len().saturating_add(clean.len()) > MOST || !write.text.is_char_boundary(write.at)
    {
        return;
    }
    write.text.insert_str(write.at, &clean);
    write.at = write.at.saturating_add(clean.len());
}

/// Where the character or the word before or after the cursor ends.
fn step(write: &Write, back: bool, word: bool) -> usize {
    let (before, after) = write.text.split_at_checked(write.at).unwrap_or_default();
    let length = |found: Option<&str>| found.map_or(0, str::len);
    if back {
        let size = if word {
            let kept = before.trim_end();
            let from = kept.rfind(' ').map_or(0, |at| at.saturating_add(1));
            before.len().saturating_sub(from)
        } else {
            length(before.graphemes(true).next_back())
        };
        write.at.saturating_sub(size)
    } else {
        let size = if word {
            let gap = after.len().saturating_sub(after.trim_start().len());
            let rest = after.trim_start();
            gap.saturating_add(rest.find(' ').unwrap_or(rest.len()))
        } else {
            length(after.graphemes(true).next())
        };
        write.at.saturating_add(size)
    }
}

fn cut(write: &mut Write, to: usize) {
    let (from, to) = (write.at.min(to), write.at.max(to));
    if write.text.get(from..to).is_some() {
        write.text.replace_range(from..to, "");
        write.at = from;
    }
}

fn edit(write: &mut Write, key: KeyEvent) {
    let control = key.modifiers.contains(KeyModifiers::CONTROL);
    let word = control || key.modifiers.contains(KeyModifiers::ALT);
    match key.code {
        KeyCode::Left => write.at = step(write, true, word),
        KeyCode::Right => write.at = step(write, false, word),
        KeyCode::Home => write.at = 0,
        KeyCode::End => write.at = write.text.len(),
        KeyCode::Char('a') if control => write.at = 0,
        KeyCode::Char('e') if control => write.at = write.text.len(),
        KeyCode::Char('u') if control => cut(write, 0),
        KeyCode::Char('k') if control => cut(write, write.text.len()),
        KeyCode::Char('w') if control => cut(write, step(write, true, true)),
        KeyCode::Backspace => cut(write, step(write, true, word)),
        KeyCode::Delete => cut(write, step(write, false, word)),
        KeyCode::Char(c) if !word || key.modifiers.contains(KeyModifiers::ALT) && control => {
            insert(write, c.encode_utf8(&mut [0; 4]));
        }
        _ => {}
    }
}

/// Enter keeps the title, escape leaves it as it was.
pub fn key(rail: &mut Rail, key: KeyEvent) -> Option<Act> {
    let rename = rail.rename.as_mut()?;
    match key.code {
        KeyCode::Esc => rail.rename = None,
        KeyCode::Enter => return Some(keep(rail)),
        _ => edit(&mut rename.write, key),
    }
    Some(Act::Redraw)
}

fn keep(rail: &mut Rail) -> Act {
    let Some(Rename { thread, write }) = rail.rename.take() else {
        return Act::Redraw;
    };
    let title = write.text.trim().to_owned();
    let card = rail.cards.iter_mut().find(|c| c.id == thread);
    match card.filter(|c| !title.is_empty() && c.title != title) {
        Some(card) => {
            // It shows at once, before the store has it.
            card.title.clone_from(&title);
            Act::Rename { thread, title }
        }
        None => Act::Redraw,
    }
}
