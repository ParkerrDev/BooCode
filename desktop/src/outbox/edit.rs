//! Changing a waiting message where it stands.

use super::{Studio, Submission, Tag};
use crate::inplace::What;
use anyhow::{Context, Result, ensure};
use omarchycode::Citation;
use rune::{El, Tx};

const GONE: &str = "It was already sent. Copy your text to send it again.";

fn body(input: &Submission) -> Result<&str> {
    let prefix = Citation::prefix(&input.quotes)?;
    input
        .prompt
        .strip_prefix(&prefix)
        .context("The saved quotes changed.")
}

pub(super) fn preview(input: &Submission) -> String {
    let text = if input.quotes.is_empty() {
        input.prompt.as_str()
    } else {
        body(input)
            .ok()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or(&input.prompt)
    };
    text.trim()
        .chars()
        .take(600)
        .map(|ch| {
            if ch.is_control() && ch != '\n' {
                ' '
            } else {
                ch
            }
        })
        .collect()
}

fn revised(input: &Submission, draft: &str) -> Result<String> {
    ensure!(
        !omarchycode::local_prompt(draft) && !omarchycode::organize::triggered(draft),
        "Run commands from the composer instead."
    );
    ensure!(
        draft.len() <= omarchycode::MAX_PROMPT_BYTES,
        "Shorten the queued message."
    );
    let mut prompt = Citation::prefix(&input.quotes)?;
    prompt.push_str(draft);
    omarchycode::validate_body(&prompt)?;
    Ok(prompt)
}

impl Studio {
    /// The waiting message being changed. Its line stops in front of it.
    pub(super) fn editing_queued(&self) -> Option<Tag> {
        match self.inplace.as_ref()?.what {
            What::Queued(_, tag) => Some(tag),
            What::Message(..) => None,
        }
    }

    pub(super) fn edit_queued(&mut self, thread: i64, tag: Tag, tx: &mut Tx) {
        let found = self
            .home(thread)
            .and_then(|p| p.queue.items.iter().find(|item| item.tag == tag))
            .context(GONE)
            .and_then(|item| body(item).map(str::to_owned));
        match found {
            Ok(text) => self.edit_in_place(What::Queued(thread, tag), text, tx),
            Err(error) => self.note = Some(error.to_string()),
        }
    }

    pub(crate) fn save_queued(&mut self, thread: i64, tag: Tag, draft: &str) -> Result<()> {
        let item = self
            .home_mut(thread)
            .and_then(|p| p.queue.item_mut(tag))
            .context(GONE)?;
        // Its destination, quotes and files stay as they were.
        let new = revised(item, draft)?;
        let old = std::mem::replace(&mut item.prompt, new);
        if let Err(error) = self.save_workspace() {
            if let Some(item) = self.home_mut(thread).and_then(|p| p.queue.item_mut(tag)) {
                item.prompt = old;
            }
            return Err(error.context("Could not save. Your edit is still here."));
        }
        Ok(())
    }

    pub(super) fn queued_editor(&self, thread: i64, input: &Submission) -> Option<El> {
        let editor = self
            .inplace
            .as_ref()
            .filter(|e| e.what == What::Queued(thread, input.tag))?;
        Some(self.bubble_editor(editor))
    }
}
