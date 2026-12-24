//! Changing what was said: a message is edited in the box, where the draft
//! waits until that is done. Nothing is sent by it, except on a retry.
use super::App;
use crate::model::{Focus, Write};
use anyhow::{Context, Result, bail, ensure};
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use omarchycode::{Citation, Message, local_prompt};

const HINT: &str = "Enter save   ctrl+b branch   ctrl+s retry   esc cancel";
const WAITS: &str = "Enter save   esc cancel";
const EDITED: &str = "Enter save   ctrl+b branch   ctrl+s retry   ctrl+r earlier   esc cancel";

pub struct Editing {
    /// The draft, which comes back afterwards.
    pub before: Write,
    what: What,
    edited: bool,
    /// Which earlier version is in the box, and what was there before it.
    earlier: Option<(u32, String)>,
}

/// Which words are in the box.
#[derive(Clone)]
enum What {
    Message {
        id: i64,
        version: i64,
    },
    /// One that waits, at its place, and what the quotes put before it.
    Waiting {
        at: usize,
        was: String,
        prefix: String,
    },
}

impl Editing {
    /// The message that was said, with its version.
    fn said(&self) -> Result<(i64, i64)> {
        match self.what {
            What::Message { id, version } => Ok((id, version)),
            What::Waiting { .. } => bail!("Send it first"),
        }
    }
}

fn whole(text: String) -> Write {
    Write {
        at: text.len(),
        text,
        ..Write::default()
    }
}

impl App {
    /// A message as the store has it now.
    pub fn message(&self, thread: i64, message: i64) -> Result<Message> {
        let (page, _) = self.store.desktop_page(thread, message.checked_add(1))?;
        let found = page.into_iter().next_back().filter(|m| m.id == message);
        found.context("This message has gone")
    }

    pub fn revise(&mut self, message: i64) -> Result<()> {
        let (slot, _) = self.active()?;
        ensure!(slot.live.is_none(), "Stop the agent before editing");
        ensure!(slot.origin.is_none(), "Edit it on its own computer");
        ensure!(slot.editing.is_none(), "Finish the change first");
        let id = slot.id();
        let found = self.message(id, message)?;
        let (slot, pane) = self.active()?;
        // Nothing goes out while a message changes.
        slot.outbox.pause();
        slot.editing = Some(Editing {
            before: std::mem::replace(&mut pane.write, whole(found.body)),
            what: What::Message {
                id: message,
                version: found.version,
            },
            edited: found.edited,
            earlier: None,
        });
        self.view.screen.focus = Focus::Write;
        self.say_editing();
        Ok(())
    }

    /// Other words for a message that waits, while the draft stays.
    pub fn reword(&mut self, at: usize) -> Result<()> {
        let (slot, pane) = self.active()?;
        ensure!(slot.editing.is_none(), "Finish the change first");
        let item = slot.outbox.items().get(at);
        let item = item.context("This message has gone")?;
        let was = item.prompt.clone();
        let prefix = Citation::prefix(&item.quotes)?;
        let (prefix, text) = match was.strip_prefix(&prefix) {
            Some(text) => (prefix, text.to_owned()),
            None => (String::new(), was.clone()),
        };
        slot.outbox.pause();
        slot.editing = Some(Editing {
            before: std::mem::replace(&mut pane.write, whole(text)),
            what: What::Waiting { at, was, prefix },
            edited: false,
            earlier: None,
        });
        self.view.screen.focus = Focus::Write;
        self.say_editing();
        self.save_queue()
    }

    fn finish_reword(&mut self, at: usize, was: &str, prompt: String) -> Result<()> {
        let (slot, _) = self.active()?;
        let mut item = slot.outbox.items().get(at).cloned();
        let item = item.as_mut().context("This message has gone")?;
        item.prompt.clone_from(&prompt);
        ensure!(!local_prompt(&prompt), "Local commands cannot be queued");
        super::run::check(item)?;
        slot.outbox.reword(at, was, prompt)?;
        self.stop_edit()?;
        self.view.say("Saved. Queue paused.");
        self.save_queue()
    }

    /// What can be done with the message in the box, while it is there.
    pub fn say_editing(&mut self) {
        if !self.view.notice.is_empty() {
            return;
        }
        let editing = self.slots.get(self.view.screen.active);
        if let Some(editing) = editing.and_then(|s| s.editing.as_ref()) {
            let words = match &editing.earlier {
                Some((depth, _)) => {
                    format!("{depth} back   ctrl+r earlier   Enter use this one   esc cancel")
                }
                None if matches!(editing.what, What::Waiting { .. }) => WAITS.to_owned(),
                None if editing.edited => EDITED.to_owned(),
                None => HINT.to_owned(),
            };
            self.view.say(words);
        }
    }

    /// The draft comes back into the box.
    pub fn stop_edit(&mut self) -> Result<()> {
        let (slot, pane) = self.active()?;
        if let Some(editing) = slot.editing.take() {
            pane.write = editing.before;
        }
        self.view.notice.clear();
        Ok(())
    }

    pub fn finish_edit(&mut self) -> Result<()> {
        let store = self.store.clone();
        let (slot, pane) = self.active()?;
        let editing = slot.editing.as_ref().context("Nothing is edited")?;
        let text = pane.write.text.clone();
        if let What::Waiting { at, was, prefix } = editing.what.clone() {
            return self.finish_reword(at, &was, prefix + &text);
        }
        let (message, version) = editing.said()?;
        store.revise_if_unchanged(message, version, Some(&text))?;
        self.stop_edit()?;
        self.view.say("Changed. Nothing was sent.");
        self.reload()
    }

    pub fn edit_key(&mut self, key: KeyEvent) -> Result<bool> {
        let active = self.slots.get(self.view.screen.active);
        let page = self.view.screen.page != crate::model::Page::Threads;
        if self.view.sheet.is_some() || page || active.is_none_or(|s| s.editing.is_none()) {
            return Ok(false);
        }
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
        match key.code {
            KeyCode::Esc => self.stop_edit()?,
            KeyCode::Char('b') if ctrl => self.branch_edit(false)?,
            KeyCode::Char('s') if ctrl => self.branch_edit(true)?,
            KeyCode::Char('r') if ctrl => self.earlier()?,
            // Only while it stands in the box could it be lost.
            KeyCode::Tab => {}
            _ => return Ok(false),
        }
        self.say_editing();
        Ok(true)
    }

    /// Goes through the earlier versions, and after the first of them back to
    /// what was being typed.
    fn earlier(&mut self) -> Result<()> {
        let store = self.store.clone();
        let (slot, pane) = self.active()?;
        let editing = slot.editing.as_mut().context("Nothing is edited")?;
        ensure!(editing.edited, "No earlier version");
        let (depth, typed) = match editing.earlier.take() {
            Some((depth, typed)) => (depth.saturating_add(1), typed),
            None => (1, pane.write.text.clone()),
        };
        let (message, version) = editing.said()?;
        let text = match store.revision(message, version, depth) {
            Ok(prior) => {
                editing.earlier = Some((depth, typed));
                prior.body
            }
            Err(_) if depth > 1 => typed,
            Err(error) => return Err(error.into()),
        };
        pane.write = whole(text);
        Ok(())
    }

    /// The changed message in a new thread, and with `resend` a new answer.
    fn branch_edit(&mut self, resend: bool) -> Result<()> {
        let store = self.store.clone();
        let (slot, pane) = self.active()?;
        let editing = slot.editing.as_ref().context("Nothing is edited")?;
        let (message, version) = editing.said()?;
        let start = store.branch(message, Some(version), Some(&pane.write.text), resend)?;
        self.stop_edit()?;
        self.open(start.thread, false)?;
        if let Some(prompt) = start.prompt {
            let (slot, pane) = self.active()?;
            pane.write = whole(prompt);
            slot.files = start.files;
            self.edited();
            self.submit()?;
        }
        Ok(())
    }

    /// A new thread that ends with this message.
    pub fn fork(&mut self, message: i64) -> Result<()> {
        let (slot, _) = self.active()?;
        ensure!(slot.origin.is_none(), "Fork it on its own computer");
        let start = self.store.branch(message, None, None, false)?;
        self.open(start.thread, false)?;
        self.view.say("Forked. Nothing was sent.");
        Ok(())
    }

    pub fn undo(&mut self, message: i64, redo: bool) -> Result<()> {
        let (slot, _) = self.active()?;
        ensure!(slot.live.is_none(), "Stop the agent before editing");
        let id = slot.id();
        let found = self.message(id, message)?;
        if redo {
            self.store.redo(message, Some(found.version))?;
        } else {
            ensure!(found.edited, "No earlier version");
            self.store
                .revise_if_unchanged(message, found.version, None)?;
        }
        self.view.sheet = None;
        self.view.say(if redo {
            "Changed again"
        } else {
            "Change undone"
        });
        self.reload()
    }

    /// Goes on before the last turn, in a new thread. The old one keeps it.
    pub fn rewind(&mut self) -> Result<()> {
        let (slot, _) = self.active()?;
        ensure!(slot.origin.is_none(), "Do that on its own computer");
        let turn = slot.live.as_ref().and_then(|l| l.turn.clone());
        let ours = slot.live.is_none() || slot.live.as_ref().is_some_and(super::live::Live::here);
        ensure!(ours, "Another window runs this turn");
        let id = slot.id();
        // The turn that was the last one when the person looked for this.
        let point = self.point.take().filter(|p| p.thread == id);
        let point = point.context("No turn here can be taken back")?;
        let next = self.store.rewind_checked(&point, turn.is_some())?;
        self.open(next.id, false)?;
        self.view
            .say("Went back in a new thread. The old one and its files stay.");
        Ok(())
    }
}
