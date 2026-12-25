//! Keys while the conversation has the focus.
use super::{
    cache::{Anchor, Cache, Key, Target},
    doc::Press,
    paint,
};
use crate::{
    act::Act,
    model::{Entry, Pane},
};
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

/// Rows a long message moves by.
const STEP: usize = 3;

impl Cache {
    pub(super) fn is_key(&self, slot: usize, key: Key) -> bool {
        self.slots.get(slot).is_some_and(|s| s.key == key)
    }

    /// Whether the keys are on this row.
    pub(super) fn is_target(&self, slot: usize, row: usize) -> bool {
        let Some(target) = self.at else { return false };
        self.is_key(slot, target.0) && self.rows_of(slot, target).contains(&row)
    }

    /// Puts the keys on what is at this row.
    pub(super) fn take(&mut self, slot: usize, row: usize) {
        let Some(found) = self.slots.get(slot) else {
            return;
        };
        if found.key.message().is_none() {
            return;
        }
        let presses = found.doc.presses.iter().take_while(|(at, _)| *at <= row);
        let step = presses.filter_map(|(_, p)| match p {
            Press::Fold(step) => Some(*step),
            Press::More(_) => None,
        });
        self.at = Some((found.key, step.last().flatten()));
    }

    /// The rows of a message, or of one step.
    fn rows_of(&self, slot: usize, target: Target) -> std::ops::Range<usize> {
        let Some(found) = self.slots.get(slot) else {
            return 0..0;
        };
        let end = found.doc.rows.len();
        if !matches!(found.key, Key::Steps(_)) {
            return 0..end;
        }
        let mut folds = found.doc.presses.iter().filter_map(|(at, p)| match p {
            Press::Fold(step) => Some((*at, *step)),
            Press::More(_) => None,
        });
        let from = folds.find(|(_, step)| *step == target.1);
        let from = from.map_or(0, |(at, _)| at);
        let next = folds.next().map_or(end, |(at, _)| at);
        from..next
    }

    /// Everything in an entry the keys can be on.
    fn targets(&self, slot: usize) -> Vec<Target> {
        let Some(found) = self.slots.get(slot) else {
            return Vec::new();
        };
        match found.key {
            Key::Said(_) | Key::Reply(_) => vec![(found.key, None)],
            Key::Steps(_) => {
                let folds = found.doc.presses.iter().filter_map(|(_, p)| match p {
                    Press::Fold(step) => Some((found.key, *step)),
                    Press::More(_) => None,
                });
                let folds: Vec<Target> = folds.collect();
                if folds.is_empty() {
                    vec![(found.key, None)]
                } else {
                    folds
                }
            }
            _ => Vec::new(),
        }
    }

    fn slot_of(&self, key: Key) -> Option<usize> {
        self.slots.iter().rposition(|s| s.key == key)
    }

    /// The last thing on the screen the keys can be on.
    fn lowest(&self) -> Option<(usize, Target)> {
        self.shown.iter().rev().find_map(|shown| {
            let targets = self.targets(shown.slot);
            let mut targets = targets.into_iter().rev();
            let found = targets.find(|t| self.rows_of(shown.slot, *t).start <= shown.row)?;
            Some((shown.slot, found))
        })
    }

    fn current(&self) -> Option<(usize, Target)> {
        let at = self.at.and_then(|t| Some((self.slot_of(t.0)?, t)));
        let seen = |slot: usize| self.shown.iter().any(|s| s.slot == slot);
        at.filter(|(slot, _)| seen(*slot)).or_else(|| self.lowest())
    }

    fn neighbor(
        &mut self,
        pane: &Pane,
        (slot, target): (usize, Target),
        up: bool,
    ) -> Option<(usize, Target)> {
        let own = self.targets(slot);
        let at = own.iter().position(|t| *t == target).unwrap_or_default();
        let next = if up {
            at.checked_sub(1)
        } else {
            at.checked_add(1)
        };
        if let Some(found) = next.and_then(|n| own.get(n)) {
            return Some((slot, *found));
        }
        let mut slot = slot;
        // Lines between messages are passed, and there may be many of them.
        for _ in 0..self.slots.len() {
            slot = if up {
                slot.checked_sub(1)?
            } else {
                slot.checked_add(1)?
            };
            self.ready(pane, slot);
            let targets = self.targets(slot);
            let found = if up { targets.last() } else { targets.first() };
            if let Some(found) = found {
                return Some((slot, *found));
            }
        }
        None
    }

    /// The top row of the view and the one after its last.
    fn view(&self) -> ((usize, usize), (usize, usize)) {
        let place = |s: Option<&super::cache::Shown>| s.map_or((0, 0), |s| (s.slot, s.row));
        (place(self.shown.first()), place(self.shown.last()))
    }

    fn step(&mut self, pane: &Pane, up: bool) -> Act {
        let Some((slot, target)) = self.current() else {
            return scroll(up, STEP);
        };
        let rows = self.rows_of(slot, target);
        let last = (slot, rows.end.saturating_sub(1));
        let (top, bottom) = self.view();
        if self.at != Some(target) && last >= top && last <= bottom {
            self.at = Some(target);
            return Act::Redraw;
        }
        // More of a long message comes into view before the next one does.
        if (up && (slot, rows.start) < top) || (!up && last > bottom) {
            self.at = Some(target);
            return scroll(up, STEP);
        }
        let Some((slot, next)) = self.neighbor(pane, (slot, target), up) else {
            return match (up, pane.older) {
                (true, true) => Act::Older,
                (true, false) => Act::Scroll(i32::MAX),
                (false, _) => Act::Latest,
            };
        };
        self.at = Some(next);
        self.reveal(pane, (slot, next), up);
        Act::Redraw
    }

    /// Scrolls as little as it takes to see a message.
    fn reveal(&mut self, pane: &Pane, (slot, target): (usize, Target), up: bool) {
        let rows = self.rows_of(slot, target);
        let (first, last) = ((slot, rows.start), (slot, rows.end.saturating_sub(1)));
        let (top, bottom) = self.view();
        let fits = rows.len() < self.high;
        if first >= top && last <= bottom {
            return;
        }
        let row = |row: usize| Anchor { slot, row };
        self.top = Some(match (up, fits) {
            (true, true) | (false, false) => row(rows.start),
            // The end of it, with the row for what can be done with it.
            _ => self.up(pane, row(rows.end), self.high.saturating_sub(1)),
        });
        self.held = true;
    }

    /// Opens a step, or shows all of a long message.
    fn open(&self) -> Option<Act> {
        let (slot, target) = self.current()?;
        let rows = self.rows_of(slot, target);
        let found = self.slots.get(slot)?;
        let mut presses = found.doc.presses.iter();
        let (_, press) = presses.find(|(at, _)| rows.contains(at))?;
        Some(paint::act(found.key.message()?, *press))
    }

    fn words(&self, pane: &Pane) -> Option<String> {
        let (slot, target) = self.current()?;
        match Self::entry(pane, slot)? {
            Entry::Said { body, .. } | Entry::Reply { body, .. } => {
                Some(super::clean::clean(body).into_owned())
            }
            Entry::Steps { steps, .. } => {
                let step = steps.get(target.1.unwrap_or_default())?;
                let words = if step.open { &step.output } else { &step.title };
                Some(super::clean::clean(words).into_owned())
            }
            _ => None,
        }
    }

    fn letter(&mut self, pane: &Pane, letter: char) -> Option<Act> {
        // A message that is still being written has no number yet.
        let message = self.current().and_then(|(_, t)| t.0.message());
        let message = message.filter(|id| *id > 0);
        match letter {
            'k' => Some(self.step(pane, true)),
            'j' => Some(self.step(pane, false)),
            'g' => Some(Act::Scroll(i32::MAX)),
            'G' => Some(Act::Latest),
            'o' => self.open(),
            'c' | 'q' => {
                let words = match self.selection(pane) {
                    Some(words) => words,
                    None => self.words(pane)?,
                };
                self.clear();
                Some(if letter == 'c' {
                    Act::Copy(words)
                } else {
                    Act::Quote(words)
                })
            }
            'f' => Some(Act::Fork {
                thread: pane.thread,
                message: message?,
            }),
            'r' => match self.current()?.1.0 {
                Key::Said(message) if message > 0 => Some(Act::Reuse { message }),
                _ => None,
            },
            _ => None,
        }
    }
}

fn scroll(up: bool, rows: usize) -> Act {
    let rows = i32::try_from(rows.max(1)).unwrap_or(i32::MAX);
    Act::Scroll(if up { rows } else { rows.saturating_neg() })
}

pub fn key(pane: &Pane, cache: &mut Cache, key: KeyEvent) -> Option<Act> {
    let most = cache.high.saturating_sub(2);
    if key.modifiers.contains(KeyModifiers::CONTROL) {
        return match key.code {
            KeyCode::Char('u') => Some(scroll(true, most / 2)),
            KeyCode::Char('d') => Some(scroll(false, most / 2)),
            _ => None,
        };
    }
    if key
        .modifiers
        .intersects(KeyModifiers::ALT | KeyModifiers::SUPER)
    {
        return None;
    }
    match key.code {
        KeyCode::Up => Some(cache.step(pane, true)),
        KeyCode::Down => Some(cache.step(pane, false)),
        KeyCode::PageUp => Some(scroll(true, most)),
        KeyCode::PageDown => Some(scroll(false, most)),
        KeyCode::Home => Some(Act::Scroll(i32::MAX)),
        KeyCode::End => Some(Act::Latest),
        KeyCode::Enter => cache.open(),
        KeyCode::Esc if cache.selects() => {
            cache.clear();
            Some(Act::Redraw)
        }
        KeyCode::Char(letter) => cache.letter(pane, letter),
        _ => None,
    }
}
