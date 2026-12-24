mod jump;
mod selection;
mod view;

use crate::{
    Pane, Studio, Target,
    find::{Hit, Marks, Row},
};
use omarchycode::{Citation, MAX_CITATIONS, Message, QuoteSource};
use rune::{Key, KeyEvent, TextEdit, Tx};

#[derive(Clone, Copy)]
pub enum Input {
    Cite(bool),
    Shortcut(bool),
    Read,
    Edit(u8, usize),
    Remove(u8, usize),
    Source(u8, Option<i64>, usize),
}

#[derive(Default)]
pub struct State {
    pub shortcut: bool,
    selected: Option<selection::Selected>,
    actions: std::cell::Cell<[Option<&'static str>; 3]>,
    jump: Option<(Citation, i64)>,
    resolving: Option<Citation>,
    sequence: u64,
    live: Option<(Citation, Hit)>,
    mark: Option<Hit>,
}

impl State {
    pub fn clear_jump(&mut self) {
        self.jump = None;
        self.resolving = None;
        self.live = None;
        self.mark = None;
    }
}

pub struct Draft {
    quote: Citation,
    comment: TextEdit,
    editing: bool,
}

impl From<Citation> for Draft {
    fn from(mut quote: Citation) -> Self {
        let comment = TextEdit::new(std::mem::take(&mut quote.comment));
        Self {
            quote,
            comment,
            editing: false,
        }
    }
}

impl Pane {
    pub fn citations(&self) -> Vec<Citation> {
        self.quotes
            .iter()
            .take(MAX_CITATIONS)
            .map(|q| Citation {
                comment: q.comment.text.clone(),
                ..q.quote.clone()
            })
            .collect()
    }

    pub fn composed(&self) -> omarchycode::Result<String> {
        let mut body = Citation::prefix(&self.citations())?;
        body.push_str(&crate::references::markdown(&self.draft));
        Ok(body)
    }

    pub fn restore_prompt(&mut self, prompt: &str, quotes: Vec<Citation>, workspace: Option<u128>) {
        self.draft = crate::references::restore(prompt, workspace);
        if !quotes.is_empty()
            && let Ok(prefix) = Citation::prefix(&quotes)
            && let Some(body) = prompt.strip_prefix(&prefix)
        {
            self.quotes = quotes.into_iter().map(Into::into).collect();
            self.draft = crate::references::restore(body, workspace);
        }
    }
}

impl Studio {
    pub fn citation_input(&mut self, input: Input, tx: &mut Tx) {
        if let Input::Shortcut(enabled) = input {
            self.citing.shortcut = enabled;
            if let Err(e) = self.save_workspace() {
                self.note = Some(e.to_string());
            }
            return;
        }
        if self.panel.is_some() || self.pending.write || self.pending.quit {
            return;
        }
        let (n, index) = match input {
            Input::Shortcut(_) => return,
            Input::Read => {
                if let Some(sel) = self.citing.selected.take()
                    && let Some(start) = sel.start
                    && let QuoteSource::Message { message, version } = sel.source
                {
                    tx.clear_text_selection();
                    if let Err(e) = self.read_reply(sel.pane, message, version, start) {
                        self.note = Some(e.to_string());
                    }
                }
                return;
            }
            Input::Cite(side) => return self.cite_selection(side, tx),
            Input::Source(n, message, index) => return self.open_quote(n, message, index, tx),
            Input::Edit(n, i) | Input::Remove(n, i) => (n, i),
        };
        self.activate(n);
        if self.active.number != n || index >= self.active.quotes.len() {
            return;
        }
        if matches!(input, Input::Remove(..)) {
            self.active.quotes.remove(index);
        } else if let Some(draft) = self.active.quotes.get_mut(index) {
            draft.editing = !draft.editing;
            if draft.editing {
                let end = draft.comment.text.len();
                draft.comment.set_selection(end, end);
                tx.focus(format!("quote-comment-{n}-{index}"), false);
                return;
            }
        }
        self.focus_editor(tx);
    }

    fn cite_selection(&mut self, side: bool, tx: &mut Tx) {
        let Some(selection) = self.citing.selected.as_ref() else {
            return;
        };
        let Some(quote) = selection.quote.clone() else {
            self.note = Some("Shorten the selection to cite it.".into());
            return;
        };
        let n = selection.pane;
        if self
            .pane(n)
            .is_none_or(|p| p.target.thread != Some(quote.thread))
            || self.source_text(quote.thread, &quote.source).is_none()
        {
            self.note = Some("The response changed. Select the passage again.".into());
            return;
        }
        self.activate(n);
        if side {
            if !self.space() {
                self.note = Some("Close a pane to ask in a side chat.".into());
                return;
            }
            self.fresh_side_chat(tx);
        }
        if self.active.quotes.len() >= MAX_CITATIONS {
            self.note = Some("Keep up to 16 quotes in a draft.".into());
            return;
        }
        self.active.quotes.push(quote.into());
        self.citing.selected = None;
        tx.clear_text_selection();
        self.focus_editor(tx);
        tx.announce("Quote added to draft", rune::LiveRegion::Polite);
    }

    fn focus_selection_action(&self, reverse: bool, tx: &mut Tx) -> bool {
        let keys = self.citing.actions.get();
        let mut actions = keys.into_iter().flatten().peekable();
        let mut previous = None;
        let first = actions.peek().copied();
        for _ in 0..keys.len() {
            let Some(key) = actions.next() else { break };
            if tx.focused() == Some(key) {
                let Some(next) = (if reverse { previous } else { actions.next() }) else {
                    return false;
                };
                // Rune clears static selections on keyboard focus. The toolbar paints its own ring.
                tx.focus(next, false);
                return true;
            }
            previous = Some(key);
        }
        if !reverse && let Some(first) = first {
            tx.focus(first, false);
            return true;
        }
        false
    }

    pub fn citation_key(&mut self, event: &KeyEvent, tx: &mut Tx) -> bool {
        if self.panel.is_some() {
            return false;
        }
        match event.key {
            Key::Escape if self.citing.selected.take().is_some() => tx.clear_text_selection(),
            Key::Escape
                if self.citing.mark.is_some()
                    || self.citing.live.is_some()
                    || self.citing.resolving.is_some() =>
            {
                self.citing.clear_jump();
            }
            Key::Tab
                if !event.mods.alt && !event.mods.ctrl && !event.mods.cmd && !event.mods.logo =>
            {
                return self.focus_selection_action(event.mods.shift, tx);
            }
            Key::Command('E' | 'e')
                if event.mods.shift
                    && !event.mods.alt
                    && self.citing.shortcut
                    && self.citing.actions.get().contains(&Some("cite-selection")) =>
            {
                self.citation_input(Input::Cite(false), tx);
            }
            _ => return false,
        }
        true
    }

    pub fn response_marks(&self, thread: Option<i64>, message: &Message) -> Marks<'_> {
        let row = Row::Saved(message.id);
        if self.find.open_in(thread) {
            return self.find.marks(row, message.version);
        }
        if let Some(mark) = self
            .citing
            .mark
            .as_ref()
            .filter(|h| h.row == row && h.version == message.version)
        {
            Marks::quote(mark)
        } else if let Some(mark) = self.speech.mark(message) {
            Marks::quote(mark)
        } else {
            self.find.marks(row, message.version)
        }
    }
}

#[cfg(test)]
mod tests;
