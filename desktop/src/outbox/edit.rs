use super::{Queue, Studio, Submission};
use crate::{
    Action, Panel,
    controls::{CAPTION, Icon, LABEL, named, primary, scroll},
    panels::with_footer,
};
use anyhow::{Context, Result, ensure};
use omarchycode::{Citation, MAX_FILES};
use rune::{El, TextEdit, Tx, row, text};

const STALE: &str = "The queue changed. Copy your text and reopen the message.";

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Edit {
    thread: i64,
    version: u64,
    index: usize,
}

impl Edit {
    fn matches(self, queue: &Queue) -> bool {
        !queue.running && self.version == queue.version
    }
}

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
        .take(140)
        .map(|ch| if ch.is_control() { ' ' } else { ch })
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
    pub(super) fn begin_queue_edit(&mut self, slot: u8, thread: i64, index: usize, tx: &mut Tx) {
        match self.prepare_queue_edit(slot, thread, index) {
            Ok((edit, mut draft)) => {
                draft.set_caret(draft.text.len());
                self.note = None;
                self.editing = draft;
                self.show(Panel::Queued(edit), tx);
                self.save_queue();
            }
            Err(error) => self.note = Some(error.to_string()),
        }
    }

    fn prepare_queue_edit(
        &mut self,
        slot: u8,
        thread: i64,
        index: usize,
    ) -> Result<(Edit, TextEdit)> {
        let queue = &self.pane(slot).context(STALE)?.queue;
        let draft = TextEdit::new(body(queue.items.get(index).context(STALE)?)?.to_owned());
        // Reclaim only an unsent follow-up. A running provider keeps its job.
        let held = self.jobs.get(&thread).filter(|job| job.hold.is_some());
        let index = if let Some(job) = held {
            ensure!(
                job.input.delivery.is_some() && !queue.recovery_full(),
                "Undo the pending send before editing the queue."
            );
            let next = index.checked_add(1).context(STALE)?;
            let job = self.jobs.remove(&thread).context(STALE)?;
            drop(job.hold);
            self.pane_mut(slot).context(STALE)?.queue.restore(job.input);
            next
        } else {
            self.pane_mut(slot).context(STALE)?.queue.pause();
            index
        };
        let version = self.pane(slot).context(STALE)?.queue.version;
        Ok((
            Edit {
                thread,
                version,
                index,
            },
            draft,
        ))
    }

    pub fn save_queued_edit(&mut self, edit: Edit, tx: &mut Tx) {
        if self.panel != Some(Panel::Queued(edit)) || self.pending.quit || self.pending.write {
            return;
        }
        match self.replace_queued_text(edit) {
            Ok(()) => {
                self.note = None;
                self.dismiss(tx);
            }
            Err(error) => self.note = Some(error.to_string()),
        }
    }

    fn replace_queued_text(&mut self, edit: Edit) -> Result<()> {
        let slot = self.queue_slot(edit.thread).context(STALE)?;
        let queue = &self.pane(slot).context(STALE)?.queue;
        ensure!(edit.matches(queue), STALE);
        let new = revised(
            queue.items.get(edit.index).context(STALE)?,
            &self.editing.text,
        )?;
        let queue = &mut self.pane_mut(slot).context(STALE)?.queue;
        let item = queue.items.get_mut(edit.index).context(STALE)?;
        // Keep the original destination, version checks, quotes and staged files.
        let old = std::mem::replace(&mut item.prompt, new);
        if let Err(error) = self.save_workspace() {
            let queue = &mut self.pane_mut(slot).context(STALE)?.queue;
            queue.items.get_mut(edit.index).context(STALE)?.prompt = old;
            return Err(error.context("Could not save changes. Your edit is still here."));
        }
        self.pane_mut(slot).context(STALE)?.queue.changed();
        Ok(())
    }

    pub fn queued_editor(&self, edit: Edit) -> El {
        let c = self.data.colors;
        let queue = self
            .queue_slot(edit.thread)
            .and_then(|slot| self.pane(slot))
            .map(|p| &p.queue)
            .filter(|q| edit.matches(q));
        let item = queue.and_then(|q| q.items.get(edit.index));
        let status = queue.map_or_else(
            || STALE.to_owned(),
            |q| {
                format!(
                    "Paused · Message {} of {}. Resume when ready.",
                    edit.index.saturating_add(1),
                    q.items.len()
                )
            },
        );
        let mut fields = scroll("queue-editor").gap(10.).child(
            text(status)
                .font(LABEL)
                .color(c.muted)
                .wrap_anywhere()
                .w_full(),
        );
        fields = fields.child(self.editor(Panel::Queued(edit)));
        if let Some(input) = item {
            fields = attachments(fields, input, c);
        }
        let actions = row()
            .center_y()
            .justify_end()
            .gap(10.)
            .child(named("queue-cancel", "Cancel", Icon::X, c, Action::Dismiss))
            .child(
                primary("queue-save", "Save edit", c, Action::SaveQueued(edit))
                    .disabled(item.is_none()),
            );
        with_footer(fields, actions)
    }
}

fn attachments(mut fields: El, input: &Submission, c: crate::theme::Colors) -> El {
    let label = |value: String| {
        text(value)
            .font(CAPTION)
            .color(c.muted)
            .wrap_anywhere()
            .w_full()
    };
    for file in input.files.iter().take(MAX_FILES) {
        fields = fields.child(label(format!("Attached · {}", file.name)));
    }
    if !input.quotes.is_empty() {
        let quoted = Citation::prefix(&input.quotes).unwrap_or_else(|error| error.to_string());
        fields = fields.child(label(quoted));
    }
    fields
}
