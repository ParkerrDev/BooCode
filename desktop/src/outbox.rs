//! What was written while the agent works. It waits in line at the end of the
//! conversation, goes out by itself, and can be sent at once instead.

mod edit;
mod hand;
mod view;

use crate::{Pane, Studio, worker::Submission};
use anyhow::{Result, ensure};
use rune::Tx;
use serde::{Deserialize, Serialize};
use std::{
    collections::VecDeque,
    sync::atomic::{AtomicU64, Ordering},
};

const LIMIT: usize = 8;
// Room for a message that comes back unsent to a full line.
const WITH_RECOVERY: usize = LIMIT + 1;

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Queue {
    items: VecDeque<Submission>,
    // A restored window has no live predecessor that could authorize a follow-up.
    #[serde(skip)]
    running: bool,
    // The first message was sent over the running turn, which is stopping.
    #[serde(skip)]
    urgent: bool,
}

/// One queued message for as long as the window is open, wherever it moves.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Tag(u64);

impl Default for Tag {
    fn default() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        Self(NEXT.fetch_add(1, Ordering::Relaxed))
    }
}

impl std::fmt::Display for Tag {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.0.fmt(f)
    }
}

#[derive(Clone, Copy)]
pub enum Input {
    /// Send it over what the agent is doing.
    Now,
    Earlier,
    Later,
    Edit,
    Remove,
}

impl Submission {
    pub fn original_prompt(&self) -> &str {
        self.empty_draft
            .as_deref()
            .filter(|draft| {
                draft.trim().is_empty()
                    && self.prompt == "Review the attached files."
                    && !self.files.is_empty()
                    && self.quotes.is_empty()
            })
            .unwrap_or(&self.prompt)
    }

    pub fn local(&self) -> bool {
        self.reviewed.is_some() || omarchycode::local_prompt(&self.prompt)
    }
}

impl Queue {
    pub fn len(&self) -> usize {
        self.items.len()
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    pub fn recovery_full(&self) -> bool {
        self.items.len() >= WITH_RECOVERY
    }

    pub fn validate(&self, thread: Option<i64>) -> Result<()> {
        ensure!(
            self.is_empty() || thread.is_some(),
            "Missing queue destination"
        );
        ensure!(
            self.items.len() <= WITH_RECOVERY
                && (self.items.len() <= LIMIT
                    || self.items.iter().any(|item| item.delivery.is_none())),
            "Too many queued prompts"
        );
        for input in self.items.iter().take(WITH_RECOVERY) {
            omarchycode::validate_body(&input.prompt)?;
            let prefix = omarchycode::Citation::prefix(&input.quotes)?;
            ensure!(
                !input.local()
                    && (!input.organizer || input.delivery.is_none())
                    && input.files.len() <= omarchycode::MAX_FILES
                    && input.prompt.starts_with(&prefix),
                "Invalid queued prompt"
            );
        }
        Ok(())
    }

    pub fn pause(&mut self) {
        self.running = false;
        self.urgent = false;
    }

    pub(super) fn restore(&mut self, input: Submission) {
        self.items.push_front(input);
        self.pause();
    }

    fn at(&self, tag: Tag) -> Option<usize> {
        self.items.iter().position(|item| item.tag == tag)
    }

    fn item_mut(&mut self, tag: Tag) -> Option<&mut Submission> {
        self.items.iter_mut().find(|item| item.tag == tag)
    }

    fn swap(&mut self, from: usize, to: usize) {
        if from < self.items.len() && to < self.items.len() {
            self.items.swap(from, to);
        }
    }

    fn take(&mut self, at: usize) -> Option<Submission> {
        let item = self.items.remove(at);
        self.running &= !self.is_empty();
        self.urgent &= self.running;
        item
    }

    /// The next one that may go out by itself. One that may have arrived
    /// waits for the person.
    fn next(&self) -> Option<usize> {
        self.items.iter().position(|item| item.doubt.is_none())
    }

    /// Drops messages that turned out to be there.
    pub fn found(&mut self, tags: &[Tag]) -> bool {
        let before = self.items.len();
        self.items.retain(|item| !tags.contains(&item.tag));
        self.running &= !self.is_empty();
        before != self.items.len()
    }

    /// What may have arrived, to look for it there.
    pub fn doubtful(&self) -> Vec<(Tag, i64, String)> {
        let all = self.items.iter().take(WITH_RECOVERY);
        all.filter_map(|item| {
            let doubt = item.doubt.as_ref()?;
            Some((item.tag, doubt.after, item.prompt.clone()))
        })
        .collect()
    }

    /// Puts a message first in line and lets the line run.
    fn hurry(&mut self, at: usize) -> bool {
        let Some(mut item) = self.items.remove(at) else {
            return false;
        };
        item.doubt = None;
        self.items.push_front(item);
        self.running = true;
        self.urgent = true;
        true
    }
}

impl Pane {
    pub fn recover_input(&mut self, input: Submission, workspace: Option<u128>) {
        let prompt = input.original_prompt().to_owned();
        self.restore_prompt(&prompt, input.quotes, workspace);
        self.draft.set_caret(self.draft.text.len());
        self.files = input.files;
        self.organizer = input.organizer;
    }
}

impl Studio {
    pub fn can_queue(&self, pane: &Pane) -> bool {
        pane.target
            .thread
            .and_then(|id| self.jobs.get(&id))
            .is_some_and(|job| {
                !job.input.local()
                    && !job.input.organizer
                    && (job.input.delivery.is_none() || job.live.turn.is_some())
            })
    }

    /// Puts what was written behind the running turn. False when it could not.
    pub fn queue_followup(&mut self, mut input: Submission) -> bool {
        let ready = self.can_queue(&self.active);
        if !ready || input.local() || input.organizer {
            self.note = Some("Wait for the current turn. Your draft is still here.".into());
            return false;
        }
        let (Some(store), Some(thread)) = (self.store.as_ref(), self.active.target.thread) else {
            return false;
        };
        let target = if self.origin(thread).is_some() {
            Ok(crate::guests::nowhere())
        } else {
            store.delivery_target(thread, &self.active.provider)
        };
        match target {
            Ok(target) => input.delivery = Some(target),
            Err(error) => {
                self.note = Some(format!("Draft kept. {error}"));
                return false;
            }
        }
        input.awaiting = self
            .jobs
            .get(&thread)
            .filter(|job| job.live.turn.is_none() && job.input.delivery.is_none())
            .map(|job| job.handle.thread().id());
        if self.active.queue.items.len() >= LIMIT {
            self.note = Some("Eight messages queued. Your draft is still here.".into());
            return false;
        }
        self.typed_left(self.active.number, omarchycode::typed::End::Sent);
        let pane = &mut self.active;
        if pane.queue.next().is_none() {
            pane.queue.running = true;
        }
        pane.queue.items.push_back(input);
        pane.draft.clear();
        pane.files.clear();
        pane.quotes.clear();
        pane.organizer = false;
        self.note = None;
        self.save_queue();
        true
    }

    fn save_queue(&mut self) {
        if let Err(error) = self.save_workspace() {
            self.note = Some(format!("Queue changes are only in this window. {error}"));
        }
    }

    pub fn return_to_queue(&mut self, id: i64, input: Submission, error: String) {
        if let Some(pane) = self.home_or_new(id) {
            pane.queue.restore(input);
            self.note = Some(format!("Not sent. {error}"));
            self.save_queue();
        } else {
            self.note = Some(error);
        }
    }

    pub fn follow_started(&mut self, id: i64, turn: &str) {
        let Some(job) = self.jobs.get(&id) else {
            return;
        };
        let source = job.input.delivery.clone();
        let worker = job.handle.thread().id();
        let Some(pane) = self.home_mut(id).filter(|p| !p.queue.is_empty()) else {
            return;
        };
        for item in pane.queue.items.iter_mut().take(WITH_RECOVERY) {
            if source.is_none() && item.awaiting != Some(worker) {
                continue;
            }
            item.awaiting = None;
            if let Some(target) = item.delivery.as_mut() {
                target.follow(source.as_ref(), turn);
            }
        }
        let urgent = pane.queue.urgent;
        self.save_queue();
        if urgent && let Some(job) = self.jobs.get(&id) {
            job.stop();
        }
    }

    /// A turn ended. The line goes on, or waits for the person after a stop.
    pub fn turn_ended(&mut self, id: i64, success: bool) {
        if let Some(pane) = self.home_mut(id)
            && !success
            && !pane.queue.urgent
        {
            pane.queue.pause();
        }
    }

    /// Sends the next message of every line whose agent is free.
    pub fn drive_queues(&mut self) -> bool {
        if self.pending.quit || self.pending.write || self.worker.is_none() {
            return false;
        }
        let ready: Vec<i64> = self
            .panes()
            .chain(&self.drafts)
            .filter(|p| p.queue.running)
            .filter(|p| {
                let first = p.queue.next().and_then(|at| p.queue.items.get(at));
                let first = first.map(|item| item.tag);
                first.is_some() && first != self.editing_queued()
            })
            .filter_map(|p| p.target.thread)
            .filter(|id| !self.jobs.contains_key(id))
            .take(crate::layout::DRAFT_LIMIT)
            .collect();
        let any = !ready.is_empty();
        for id in ready {
            if self.jobs.len() < 16 {
                self.send_next(id);
            }
        }
        any
    }

    fn send_next(&mut self, id: i64) {
        let Some(pane) = self.home_mut(id) else {
            return;
        };
        let Some(at) = pane.queue.next() else {
            return;
        };
        let Some(input) = pane.queue.items.get(at).cloned() else {
            return;
        };
        if input.delivery.is_none() {
            pane.queue.pause();
            self.note = Some("Look at this saved message before you send it.".into());
            return;
        }
        let Some(worker) = self.worker.as_ref() else {
            return;
        };
        match worker.run(id, input) {
            Ok(job) => {
                if let Some(pane) = self.home_mut(id) {
                    pane.queue.take(at);
                    pane.queue.urgent = false;
                }
                self.jobs.insert(id, job);
                self.find.invalidate(id);
                self.dispatch(id);
            }
            Err(error) => {
                if let Some(pane) = self.home_mut(id) {
                    pane.queue.pause();
                }
                self.note = Some(format!("Not sent. {error}"));
            }
        }
    }

    /// Takes the last waiting message back into an empty draft.
    pub fn withdraw_last(&mut self, id: i64, tx: &mut Tx) -> bool {
        let workspace = self.data.workspace;
        let pane = &mut self.active;
        let Some(last) = pane.queue.items.len().checked_sub(1) else {
            return false;
        };
        let doubtful = |item: &Submission| item.doubt.is_some();
        if pane.target.thread != Some(id)
            || pane.composing()
            || pane.queue.items.back().is_some_and(doubtful)
        {
            return false;
        }
        let Some(input) = pane.queue.take(last) else {
            return false;
        };
        pane.recover_input(input, workspace);
        self.note = None;
        self.save_queue();
        self.focus_editor(tx);
        true
    }

    /// Ctrl Shift Enter: what is written, or what waits first, goes out now.
    pub fn send_now(&mut self, tx: &mut Tx) {
        if self.pending.write || self.panel.is_some() {
            return;
        }
        let before = self.active.queue.items.len();
        if self.active.composing() {
            self.submit();
            if self.active.queue.items.len() <= before {
                return;
            }
        }
        let queue = &self.active.queue;
        let item = if queue.items.len() > before {
            queue.items.back()
        } else {
            queue.items.front()
        };
        if let (Some(id), Some(tag)) = (self.active.target.thread, item.map(|item| item.tag)) {
            self.queue_input(id, tag, Input::Now, tx);
        }
    }

    pub fn queue_input(&mut self, id: i64, tag: Tag, op: Input, tx: &mut Tx) {
        if self.panel.is_some() || self.pending.quit {
            return;
        }
        let there = self.origin(id).is_some();
        let Some(queue) = self.home_mut(id).map(|p| &mut p.queue) else {
            return;
        };
        let Some(at) = queue.at(tag) else { return };
        match op {
            Input::Earlier => queue.swap(at, at.saturating_sub(1)),
            Input::Later => queue.swap(at, at.saturating_add(1)),
            Input::Edit => return self.edit_queued(id, tag, tx),
            Input::Remove => {
                queue.take(at);
            }
            Input::Now => {
                if !queue.hurry(at) {
                    return;
                }
                // The other computer checks its destination.
                if there && let Some(item) = queue.items.front_mut() {
                    item.delivery.get_or_insert_with(crate::guests::nowhere);
                }
                // Before its turn has a name, the message could not follow it.
                if let Some(job) = self.jobs.get(&id).filter(|job| job.live.turn.is_some()) {
                    job.stop();
                }
            }
        }
        self.save_queue();
        self.drive_queues();
    }
}

#[cfg(test)]
mod tests;
