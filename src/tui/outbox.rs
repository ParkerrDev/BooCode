use super::{Desk, Exit, KeyCode, KeyEvent, KeyModifiers, Pane, clip, grid};
use anyhow::{Context, Result, ensure};
use omarchycode::{DraftFile, MAX_FILES, SEND_GRACE, local_prompt, validate_body};
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
use std::sync::atomic::Ordering;
use std::time::Instant;

const LIMIT: usize = 8;

#[derive(Clone, Serialize, Deserialize)]
pub(super) struct Pending {
    pub prompt: String,
    pub target: Option<omarchycode::DeliveryTarget>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub files: Vec<DraftFile>,
}

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(transparent)]
pub(super) struct Outbox {
    items: VecDeque<Pending>,
    // Only this live session can authorize dispatch.
    #[serde(skip)]
    running: bool,
    #[serde(skip)]
    selected: usize,
    #[serde(skip)]
    deadline: Option<Instant>,
}

impl Outbox {
    pub(super) fn follow(
        &mut self,
        source: Option<&omarchycode::DeliveryTarget>,
        turn: &str,
    ) -> bool {
        for item in self.items.iter_mut().take(LIMIT.saturating_add(1)) {
            if let Some(target) = item.target.as_mut() {
                target.follow(source, turn);
            }
        }
        !self.is_empty()
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    pub fn valid(&self) -> bool {
        // A failed submission can return to a full queue before it was recorded.
        self.items.len() <= LIMIT.saturating_add(1)
            && self.items.iter().all(|item| {
                validate_body(&item.prompt).is_ok()
                    && !local_prompt(&item.prompt)
                    && item.files.len() <= MAX_FILES
            })
    }

    pub fn deadline(&self) -> Option<Instant> {
        self.deadline
    }

    pub fn pause(&mut self) {
        self.deadline = None;
        self.running = false;
    }

    fn arm(&mut self) -> Result<()> {
        let deadline = Instant::now()
            .checked_add(SEND_GRACE)
            .context("No send deadline")?;
        self.selected = 0;
        self.deadline = Some(deadline);
        Ok(())
    }

    pub fn finished(&mut self, success: bool) -> Result<()> {
        if !success || self.is_empty() {
            self.pause();
        } else if self.running {
            self.arm()?;
        }
        Ok(())
    }

    fn shift(&mut self, earlier: bool, reorder: bool) -> Result<()> {
        let to = if earlier {
            self.selected.checked_sub(1)
        } else {
            self.selected.checked_add(1)
        };
        let index = to
            .filter(|i| *i < self.items.len())
            .context("End of queue")?;
        if reorder {
            let item = self
                .items
                .remove(self.selected)
                .context("Select a prompt")?;
            self.items.insert(index, item);
        }
        self.selected = index;
        Ok(())
    }

    pub fn preview(&self, width: u16) -> Option<String> {
        let item = self.items.get(self.selected)?;
        let state = if self.deadline.is_some() {
            "Sending soon"
        } else if self.running {
            "Queued"
        } else {
            "Paused"
        };
        let n = self.selected.saturating_add(1);
        let count = self.items.len();
        let files = match item.files.len() {
            0 => String::new(),
            1 => "  +1 file".into(),
            n => format!("  +{n} files"),
        };
        let body = clip(&item.prompt, width);
        Some(clip(&format!("{state} {n}/{count}{files}  {body}"), width))
    }

    pub fn hint(&self) -> &'static str {
        if self.deadline.is_some() {
            " Esc undo queued send   ^O edit   ^G pause   Up/Down review"
        } else if self.running {
            " ^O edit   Esc withdraw   Up/Down select   Ctrl+Up/Down move   ^G pause   ^C stop"
        } else {
            " ^G resume   ^O edit   Esc withdraw   Up/Down select   Ctrl+Up/Down move   Enter add"
        }
    }
}

impl Pane {
    pub(super) fn take_draft(&mut self) -> Pending {
        Pending {
            prompt: std::mem::take(&mut self.draft),
            target: None,
            files: std::mem::take(&mut self.files),
        }
    }

    pub(super) fn recover(&mut self, pending: Pending) {
        self.outbox.pause();
        if self.draft.is_empty() && self.files.is_empty() {
            self.draft = pending.prompt;
            self.files = pending.files;
        } else {
            self.outbox.items.push_front(pending);
            self.outbox.selected = 0;
        }
    }

    fn enqueue(&mut self, store: &omarchycode::Store) -> Result<()> {
        validate_body(&self.draft)?;
        ensure!(
            !local_prompt(&self.draft),
            "Local commands cannot be queued"
        );
        ensure!(self.outbox.items.len() < LIMIT, "Queue full. Draft kept.");
        let target = store.delivery_target(self.id, &self.provider)?;
        let mut prompt = self.take_draft();
        prompt.target = Some(target);
        let queue = &mut self.outbox;
        if queue.is_empty() {
            queue.running = self
                .cancel
                .as_ref()
                .is_some_and(|token| !token.load(Ordering::Acquire));
        }
        if queue.deadline.is_none() {
            queue.selected = queue.items.len();
        }
        queue.items.push_back(prompt);
        Ok(())
    }

    fn withdraw(&mut self) -> Result<()> {
        self.outbox.pause();
        ensure!(
            self.draft.is_empty() && self.files.is_empty(),
            "Queue paused. Keep or clear the current draft first."
        );
        let item = self
            .outbox
            .items
            .remove(self.outbox.selected)
            .context("Select a queued prompt")?;
        self.outbox.selected = self.outbox.selected.saturating_sub(1);
        self.recover(item);
        Ok(())
    }

    fn toggle(&mut self) -> Result<()> {
        if self.outbox.running {
            self.outbox.pause();
        } else {
            if self.cancel.is_none() {
                self.outbox.arm()?;
            }
            self.outbox.running = true;
        }
        Ok(())
    }
}

impl Desk {
    pub(super) fn queue_key(&mut self, key: KeyEvent) -> Result<bool> {
        let p = self.panes.get_mut(self.active).context("Select a pane")?;
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
        if key.code == KeyCode::Enter
            && !p.draft.trim().is_empty()
            && (p.cancel.is_some() || !p.outbox.is_empty())
        {
            p.enqueue(&self.store)?;
        } else if p.outbox.is_empty() {
            return Ok(false);
        } else {
            match key.code {
                KeyCode::Esc => {
                    p.withdraw()?;
                    self.notice =
                        " Follow-up withdrawn. Edit the draft or clear it with Ctrl+U.".into();
                }
                KeyCode::Char('o') if ctrl => {
                    p.outbox.pause();
                    let edit = Edit::selected(p)?;
                    self.picker = Some(super::picker::Picker::queued(edit));
                }
                KeyCode::Char('g') if ctrl => p.toggle()?,
                KeyCode::Up | KeyCode::Down => {
                    if p.outbox.deadline.is_some() {
                        p.outbox.pause();
                    }
                    p.outbox.shift(key.code == KeyCode::Up, ctrl)?;
                }
                _ => return Ok(false),
            }
        }
        if let Err(error) = self.save() {
            if let Some(p) = self.panes.get_mut(self.active) {
                p.outbox.pause();
            }
            return Err(error.context("Queue paused. Changes are only in this terminal"));
        }
        Ok(true)
    }

    pub(super) fn release_queue(&mut self, now: Instant) {
        if self.exit != Exit::Open {
            return;
        }
        for index in 0..self.panes.len().min(grid::MAX_PANES) {
            if let Err(error) = self.dispatch(index, now) {
                self.notice = format!("Queue paused. {error}");
            }
        }
    }

    fn dispatch(&mut self, index: usize, now: Instant) -> Result<()> {
        let pane = self.panes.get_mut(index).context("Missing pane")?;
        if pane.outbox.deadline.is_none_or(|t| t > now) {
            return Ok(());
        }
        pane.outbox.pause();
        let size = crossterm::terminal::size()?;
        ensure!(
            self.picker.is_none()
                && self.resize_hint(size).is_none()
                && self.geometry(size)?.iter().any(|(i, _)| *i == index),
            "Return to the pane to resume"
        );
        let pane = self.panes.get_mut(index).context("Missing pane")?;
        ensure!(pane.cancel.is_none(), "Wait for the current turn");
        let target = self.store.delivery_target(pane.id, &pane.provider)?;
        pane.outbox
            .items
            .front()
            .and_then(|i| i.target.as_ref())
            .context("Withdraw this older draft and review it before sending")?
            .verify(&target)?;
        pane.history.latest(&self.store, pane.id)?;
        let next = pane.outbox.items.pop_front().context("Empty queue")?;
        let saved = self.save();
        let pane = self.panes.get_mut(index).context("Missing pane")?;
        if let Err(error) = saved {
            pane.outbox.items.push_front(next);
            return Err(error);
        }
        pane.outbox.running = !pane.outbox.is_empty();
        pane.send_input(self.store.clone(), self.tx.clone(), next);
        Ok(())
    }
}

impl Desk {
    pub(super) fn stop_or_clear(&mut self) -> Result<()> {
        let pane = self.panes.get_mut(self.active).context("Select a pane")?;
        if pane.hold.is_some() {
            self.escape_turn();
        } else if let Some(token) = &pane.cancel {
            pane.outbox.pause();
            token.store(true, Ordering::Release);
        } else if !pane.outbox.is_empty() {
            pane.outbox.pause();
            self.notice = " Queue paused. Ctrl+U clears the draft.".into();
        } else {
            self.clear_draft()?;
        }
        Ok(())
    }

    pub(super) fn clear_draft(&mut self) -> Result<()> {
        let pane = self.panes.get_mut(self.active).context("Select a pane")?;
        pane.hold = None;
        self.draft_save.edited();
        pane.draft.clear();
        let files = std::mem::take(&mut pane.files);
        for file in files.iter().take(MAX_FILES) {
            self.store.discard_file(file)?;
        }
        Ok(())
    }

    pub(super) fn attach_path(&mut self, value: &str) -> Result<()> {
        ensure!(
            !value.is_empty() && !value.chars().any(char::is_control),
            "Enter a file path"
        );
        let pane = self.panes.get_mut(self.active).context("Select a pane")?;
        ensure!(pane.files.len() < MAX_FILES, "Too many attachments");
        let path = std::path::Path::new(value);
        let full = if path.is_absolute() {
            path.to_owned()
        } else {
            let current = self.store.thread_by_id(pane.id)?;
            let root = current
                .folder
                .or_else(|| {
                    self.store
                        .snapshot()
                        .ok()?
                        .projects
                        .into_iter()
                        .find(|p| p.id == pane.project)?
                        .roots
                        .into_iter()
                        .next()
                })
                .context("Choose a working folder or enter an absolute path")?;
            std::path::Path::new(&root).join(path)
        };
        let file = self.store.stage_file(&full)?;
        self.notice = format!(" Attached {}   Ctrl+U clear draft and files", file.name);
        pane.files.push(file);
        self.draft_save.edited();
        Ok(())
    }
}

pub(super) struct Edit {
    thread: i64,
    index: usize,
    count: usize,
    pub(super) prompt: String,
}

impl Edit {
    fn selected(pane: &Pane) -> Result<Self> {
        let queue = &pane.outbox;
        let item = queue
            .items
            .get(queue.selected)
            .context("Select a queued message")?;
        Ok(Self {
            thread: pane.id,
            index: queue.selected,
            count: queue.items.len(),
            prompt: item.prompt.clone(),
        })
    }

    fn item<'a>(&self, pane: &'a mut Pane) -> Result<&'a mut Pending> {
        let queue = &mut pane.outbox;
        ensure!(
            self.thread == pane.id
                && !queue.running
                && self.count == queue.items.len()
                && self.index == queue.selected,
            "Queue changed. Reopen the message."
        );
        queue.items.get_mut(self.index).context("Missing follow-up")
    }
}

impl Desk {
    pub(super) fn save_followup(&mut self, edit: &Edit, text: &str) -> Result<()> {
        validate_body(text)?;
        ensure!(
            !local_prompt(text) && !omarchycode::organize::triggered(text),
            "Local commands cannot be queued"
        );
        let pane = self.panes.get_mut(self.active).context("Missing pane")?;
        let item = edit.item(pane)?;
        ensure!(item.prompt == edit.prompt, "Reopen this queued message.");
        let old = std::mem::replace(&mut item.prompt, text.to_owned());
        if let Err(error) = self.save() {
            let pane = self.panes.get_mut(self.active).context("Missing pane")?;
            edit.item(pane)?.prompt = old;
            return Err(error.context("Could not save. Your edit is still here."));
        }
        self.notice = " Saved. Queue paused. Ctrl+G to resume.".into();
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::{LIMIT, Outbox};
    use anyhow::Result;
    use serde_json::json;

    #[test]
    fn saved_queues_never_resume_from_a_timer() -> Result<()> {
        let mut queue: Outbox = serde_json::from_value(json!([
            {"prompt": "first"}, {"prompt": "second"}
        ]))?;
        queue.running = true;
        queue.finished(true)?;
        assert!(queue.deadline().is_some());
        assert!(queue.shift(true, true).is_err());
        queue.shift(false, true)?;
        assert!(queue.shift(false, true).is_err());
        let restored: Outbox = serde_json::from_value(serde_json::to_value(&queue)?)?;
        assert!(restored.valid());
        assert!(!restored.running);
        assert!(restored.deadline().is_none());
        assert_eq!(restored.preview(50).as_deref(), Some("Paused 1/2  second"));
        Ok(())
    }

    #[test]
    fn reject_local_commands_corrupt_and_excess_queued_prompts() -> Result<()> {
        for prompt in ["", "bad\0text", "/brain help", "/github status"] {
            let queue: Outbox = serde_json::from_value(json!([{"prompt":prompt}]))?;
            assert!(!queue.valid());
        }
        let many = vec![json!({"prompt": "saved"}); LIMIT.saturating_add(2)];
        let queue: Outbox = serde_json::from_value(json!(many))?;
        assert!(!queue.valid());
        Ok(())
    }
}
