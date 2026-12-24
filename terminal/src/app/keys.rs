//! What a key does: first in the part that has the keys, then anywhere.
use super::{App, view::View};
use crate::{
    act::Act,
    aside,
    model::{Focus, Page},
    over, pages, rail, stream, write,
};
use anyhow::Result;
use crossterm::event::{Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use std::time::{Duration, Instant};

/// The second press of a pair comes within this time.
pub const TWICE: Duration = Duration::from_millis(1_500);
/// Lines a page has at least when nothing was drawn yet.
const PAGE: u16 = 4;

fn is(key: KeyEvent, modifier: KeyModifiers, letter: char) -> bool {
    key.modifiers.contains(modifier)
        && matches!(key.code, KeyCode::Char(c) if c.eq_ignore_ascii_case(&letter))
}

fn ctrl(key: KeyEvent, letter: char) -> bool {
    is(key, KeyModifiers::CONTROL, letter)
}

fn alt(key: KeyEvent, letter: char) -> bool {
    is(key, KeyModifiers::ALT, letter)
}

impl View {
    /// Hands a key to the part it belongs to. Nothing comes back for a key
    /// that only means something to the turn that runs.
    pub fn route(&mut self, key: KeyEvent) -> Option<Act> {
        if ctrl(key, 'q') {
            return Some(Act::Quit);
        }
        if let Some(sheet) = &mut self.sheet {
            return over::key(sheet, key);
        }
        match self.screen.page {
            Page::Threads => self.part(key).or_else(|| self.anywhere(key)),
            page => self.page_key(page, key),
        }
    }

    fn page_key(&mut self, page: Page, key: KeyEvent) -> Option<Act> {
        let used = match page {
            Page::Usage => pages::usage_key(&mut self.usage, key),
            Page::Changes => pages::changes_key(&mut self.changes, key),
            Page::Threads => None,
        };
        if used.is_some() {
            return used;
        }
        if matches!(key.code, KeyCode::Esc | KeyCode::Char('q')) && key.modifiers.is_empty() {
            return Some(Act::Page(Page::Threads));
        }
        self.anywhere(key).map(|act| match act {
            // The key that opened the page closes it again.
            Act::Page(open) if open == page => Act::Page(Page::Threads),
            other => other,
        })
    }

    fn part(&mut self, key: KeyEvent) -> Option<Act> {
        let focus = self.screen.focus;
        let active = self.screen.active;
        match focus {
            Focus::Rail => return rail::key(&mut self.screen.rail, key),
            Focus::Aside => return aside::key(&mut self.screen.aside, key),
            Focus::Write | Focus::Stream => {}
        }
        let pane = self.screen.panes.get_mut(active)?;
        // An answer is given from wherever the keys are, by the same card.
        if pane.ask.is_some() && (alt(key, 'y') || alt(key, 'n')) {
            return write::key(pane, key);
        }
        if focus == Focus::Stream {
            let cache = self.caches.entry(pane.key).or_default();
            return stream::key(pane, cache, key);
        }
        let both = KeyModifiers::CONTROL.union(KeyModifiers::ALT);
        if key.modifiers.contains(both) {
            // These size the panes, whatever is written.
            return None;
        }
        let used = write::key(pane, key);
        self.typed |= used.is_some();
        used
    }

    /// Keys that work wherever nothing else needs them.
    fn anywhere(&self, key: KeyEvent) -> Option<Act> {
        let active = self.screen.panes.get(self.screen.active);
        let thread = active.map(|p| p.thread);
        let pane = active.map_or_else(Default::default, |p| p.key);
        if let Some(act) = self.moves(key) {
            return Some(act);
        }
        over::shortcut(key, thread, pane)
    }

    /// Scrolling, and going from one part or pane to another.
    fn moves(&self, key: KeyEvent) -> Option<Act> {
        let holds = |m| key.modifiers.contains(m);
        let (ctrl, alt) = (holds(KeyModifiers::CONTROL), holds(KeyModifiers::ALT));
        let grow = |columns, rows| Some(Act::Resize { columns, rows });
        let area = self
            .places
            .panes
            .iter()
            .find(|(i, _)| *i == self.screen.active);
        let page = area.map_or(PAGE, |(_, a)| a.h.saturating_sub(8)).max(PAGE);
        match key.code {
            KeyCode::PageUp => Some(Act::Scroll(i32::from(page))),
            KeyCode::PageDown => Some(Act::Scroll(i32::from(page).saturating_neg())),
            KeyCode::Home if !alt => Some(Act::Scroll(i32::MAX)),
            KeyCode::End if !alt => Some(Act::Latest),
            KeyCode::Left if ctrl && alt => grow(-5, 0),
            KeyCode::Right if ctrl && alt => grow(5, 0),
            KeyCode::Up if ctrl && alt => grow(0, -5),
            KeyCode::Down if ctrl && alt => grow(0, 5),
            KeyCode::Char('0') if alt => grow(0, 0),
            KeyCode::Char(c @ '1'..='4') if alt => {
                let at = usize::try_from(c.to_digit(10)?).ok()?.checked_sub(1)?;
                self.screen.panes.get(at).map(|p| Act::Pane(p.key))
            }
            _ => None,
        }
    }
}

impl App {
    pub fn input(&mut self, event: Event) -> Result<()> {
        match event {
            Event::Key(key) if key.kind != KeyEventKind::Release => self.key(key),
            Event::Paste(text) => self.paste(&text),
            Event::Mouse(mouse) if self.view.fits() => match self.view.pointer(mouse) {
                Some(act) => self.act(act),
                None => Ok(()),
            },
            Event::Resize(w, h) => {
                self.view.resize((w, h));
                Ok(())
            }
            Event::FocusGained => {
                self.present = true;
                if let Ok(id) = self.active_id() {
                    self.seen(id);
                }
                Ok(())
            }
            Event::FocusLost => {
                self.present = false;
                self.view.unlit();
                self.save()
            }
            _ => Ok(()),
        }
    }

    fn key(&mut self, key: KeyEvent) -> Result<()> {
        if key.code != KeyCode::Esc {
            self.esc = None;
        }
        let quits = self.quit.take();
        self.view.notice.clear();
        if !self.view.fits() {
            return self.small_key(key);
        }
        if self.versions.open.is_some() && self.version_key(key)? {
            return Ok(());
        }
        if self.view.sheet.is_some() && self.sheet_key(key)? {
            return Ok(());
        }
        if self.edit_key(key)? {
            return Ok(());
        }
        let act = self.view.route(key);
        if std::mem::take(&mut self.view.typed) {
            self.edited();
        }
        match act {
            Some(act) => self.act(act)?,
            None if key.code == KeyCode::Esc => self.escape()?,
            None if ctrl(key, 'c') => self.interrupt(quits.is_some())?,
            None => {}
        }
        self.say_editing();
        Ok(())
    }

    /// Nothing can be read, so only what ends something works.
    fn small_key(&mut self, key: KeyEvent) -> Result<()> {
        if ctrl(key, 'q') {
            self.stop_all();
        } else if ctrl(key, 'c') && self.working() {
            self.stop()?;
        } else if key.code == KeyCode::Esc && self.view.sheet.is_some() {
            self.view.sheet = None;
        }
        Ok(())
    }

    /// Pasted text. A link to a thread here gets the thread's name, as the
    /// desktop sends it.
    fn paste(&mut self, text: &str) -> Result<()> {
        self.view.notice.clear();
        if let Some(sheet) = &mut self.view.sheet {
            let _used = over::paste(sheet, text);
            return Ok(());
        }
        if self.view.screen.page != Page::Threads || !self.view.fits() {
            return Ok(());
        }
        if rail::typing(&self.view.screen.rail) {
            let _used = rail::paste(&mut self.view.screen.rail, text);
            return Ok(());
        }
        self.view.screen.focus = Focus::Write;
        let text = self.store.name_thread_links(text);
        let (slot, pane) = self.active()?;
        let edits = slot.editing.is_some();
        let act = match write::paste(pane, &text) {
            // A message that is being changed takes no files.
            Some(Act::Attach(_)) if edits => write::insert(pane, &text),
            other => other,
        };
        self.edited();
        if let Some(Act::Attach(path)) = act {
            return self.attach_or_insert(&path, &text);
        }
        act.map_or(Ok(()), |act| self.act(act))
    }

    /// Escape goes one step back. Twice in a row it stops the agent.
    fn escape(&mut self) -> Result<()> {
        if self.view.wish.called.is_some() {
            self.view.close();
            self.view.settle();
            return Ok(());
        }
        if self.view.screen.focus != Focus::Write {
            self.view.screen.focus = Focus::Write;
            return Ok(());
        }
        if !self.working() {
            return Ok(());
        }
        if self.esc.take().is_some() {
            return self.stop();
        }
        self.esc = Some(Instant::now());
        self.view.say("Press esc again to stop the agent");
        Ok(())
    }

    /// Ctrl+C stops, then clears, then quits.
    fn interrupt(&mut self, again: bool) -> Result<()> {
        if self.working() {
            return self.stop();
        }
        let (slot, pane) = self.active()?;
        if slot.outbox.running() {
            slot.outbox.pause();
            self.view.say("Queue paused");
            return Ok(());
        }
        if !pane.write.text.is_empty() || !slot.files.is_empty() || !slot.quotes.is_empty() {
            return self.clear_draft();
        }
        if again {
            self.stop_all();
            return Ok(());
        }
        self.quit = Some(Instant::now());
        self.view.say("Press ctrl+c again to quit");
        Ok(())
    }
}
