mod edit;
pub use edit::Edit;

use crate::{
    Action, Pane, Studio,
    controls::{CAPTION, Icon, named, small},
    layout,
    worker::Submission,
};
use anyhow::{Result, ensure};
use rune::{El, ScrollSpec, Tx, col, row, text};
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;

const LIMIT: usize = 8;
// Keep room for Undo when all eight follow-ups are paused and the user starts a new draft.
const WITH_RECOVERY: usize = LIMIT + 1;

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Queue {
    items: VecDeque<Submission>,
    // A restored window has no live predecessor that could authorize a follow-up.
    #[serde(skip)]
    running: bool,
    #[serde(skip)]
    version: u64,
}

#[derive(Clone, Copy)]
pub enum Input {
    Earlier(usize),
    Later(usize),
    Withdraw(usize),
    Edit(usize),
    Resume,
    Pause,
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

    fn changed(&mut self) {
        self.version = self.version.wrapping_add(1);
        self.running &= !self.is_empty();
    }

    pub fn pause(&mut self) {
        self.running = false;
        self.changed();
    }

    pub(super) fn restore(&mut self, input: Submission) {
        self.items.push_front(input);
        self.pause();
    }

    fn move_item(&mut self, from: usize, to: usize) {
        if from < self.items.len() && to < self.items.len() {
            self.items.swap(from, to);
            self.changed();
        }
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
                !job.stopping()
                    && job.hold.is_none()
                    && !job.input.local()
                    && !job.input.organizer
                    && (job.input.delivery.is_none() || job.live.turn.is_some())
            })
    }

    pub fn queue_followup(&mut self, mut input: Submission) {
        let ready = self.can_queue(&self.active);
        if !ready || input.local() || input.organizer {
            self.note = Some("Wait for the current turn. Your draft is still here.".into());
            return;
        }
        let (Some(store), Some(thread)) = (self.store.as_ref(), self.active.target.thread) else {
            return;
        };
        match store.delivery_target(thread, &self.active.provider) {
            Ok(target) => input.delivery = Some(target),
            Err(error) => {
                self.note = Some(format!("Draft kept. {error}"));
                return;
            }
        }
        input.awaiting = self
            .jobs
            .get(&thread)
            .filter(|job| job.live.turn.is_none() && job.input.delivery.is_none())
            .map(|job| job.handle.thread().id());
        if self.active.queue.items.len() >= LIMIT {
            self.note = Some("Eight messages queued. Your draft is still here.".into());
            return;
        }
        self.typed_left(self.active.number, omarchycode::typed::End::Sent);
        let pane = &mut self.active;
        if pane.queue.is_empty() {
            pane.queue.running = true;
        }
        pane.queue.items.push_back(input);
        pane.queue.changed();
        pane.draft.clear();
        pane.files.clear();
        pane.quotes.clear();
        pane.organizer = false;
        self.note = None;
        self.save_queue();
    }

    fn save_queue(&mut self) {
        if let Err(error) = self.save_workspace() {
            self.note = Some(format!("Queue changes are only in this window. {error}"));
        }
    }

    pub fn return_to_queue(&mut self, id: i64, input: Submission, error: String) {
        if let Some(slot) = layout::SLOTS
            .into_iter()
            .find(|n| self.pane(*n).is_some_and(|p| p.target.thread == Some(id)))
            && let Some(pane) = self.pane_mut(slot)
        {
            pane.queue.restore(input);
            self.note = Some(format!("Queue paused. {error}"));
            self.save_queue();
        } else {
            self.note = Some(error);
        }
    }

    pub(crate) fn queue_slot(&self, id: i64) -> Option<u8> {
        self.panes()
            .find(|p| p.target.thread == Some(id) && !p.queue.is_empty())
            .map(|p| p.number)
    }

    pub fn follow_started(&mut self, id: i64, turn: &str) {
        let Some(n) = self.queue_slot(id) else { return };
        let Some(job) = self.jobs.get(&id) else {
            return;
        };
        let source = job.input.delivery.clone();
        let worker = job.handle.thread().id();
        let Some(pane) = self.pane_mut(n) else { return };
        for item in pane.queue.items.iter_mut().take(WITH_RECOVERY) {
            if source.is_none() && item.awaiting != Some(worker) {
                continue;
            }
            item.awaiting = None;
            if let Some(target) = item.delivery.as_mut() {
                target.follow(source.as_ref(), turn);
            }
        }
        self.save_queue();
    }

    pub fn advance_queue(&mut self, id: i64, success: bool, tx: &mut Tx) {
        let Some(n) = self.queue_slot(id) else { return };
        let allowed = success
            && !self.pending.quit
            && !self.pending.write
            && self.panel.is_none()
            && (!self.expanded || self.active.number == n)
            && self.jobs.len() < 16;
        let Some(pane) = self.pane_mut(n) else { return };
        if !pane.queue.running {
            return;
        }
        if !allowed {
            pane.queue.pause();
            return;
        }
        let Some(input) = pane.queue.items.front().cloned() else {
            return;
        };
        if input.delivery.is_none() {
            pane.queue.pause();
            self.note = Some("Review this saved prompt in the composer before sending.".into());
            return;
        }
        let Some(worker) = self.worker.as_ref() else {
            return;
        };
        match worker.run(id, input) {
            Ok(job) => {
                if let Some(pane) = self.pane_mut(n) {
                    pane.queue.items.pop_front();
                    pane.queue.changed();
                }
                self.jobs.insert(id, job);
                self.find.invalidate(id);
                tx.wake_after(crate::unsend::GRACE);
                self.save_hold(id);
            }
            Err(error) => {
                if let Some(pane) = self.pane_mut(n) {
                    pane.queue.pause();
                }
                self.note = Some(format!("Queue paused. {error}"));
            }
        }
    }

    pub fn withdraw_last(&mut self, id: i64, tx: &mut Tx) -> bool {
        let queue = &self.active.queue;
        let Some(index) = queue.items.len().checked_sub(1) else {
            return false;
        };
        self.queue_input(id, queue.version, Input::Withdraw(index), tx);
        true
    }

    pub fn queue_input(&mut self, id: i64, version: u64, op: Input, tx: &mut Tx) {
        let workspace = self.data.workspace;
        let Some(n) = self.queue_slot(id) else { return };
        if self.panel.is_some() || self.pending.quit {
            return;
        }
        let busy = self.jobs.contains_key(&id);
        let Some(pane) = self.pane_mut(n) else { return };
        if pane.queue.version != version {
            return;
        }
        match op {
            Input::Earlier(i) => pane.queue.move_item(i, i.saturating_sub(1)),
            Input::Later(i) => pane.queue.move_item(i, i.saturating_add(1)),
            Input::Edit(i) => return self.begin_queue_edit(n, id, i, tx),
            Input::Withdraw(i) => {
                if pane.composing() {
                    pane.queue.pause();
                    self.note = Some(
                        "Queue paused. Save your current draft before taking another back.".into(),
                    );
                    return;
                }
                let Some(input) = pane.queue.items.remove(i) else {
                    return;
                };
                pane.queue.changed();
                pane.recover_input(input, workspace);
                self.focus_pane(n, tx);
                self.note = None;
            }
            Input::Resume => {
                pane.queue.running = true;
                pane.queue.changed();
                if !busy {
                    self.advance_queue(id, true, tx);
                    return;
                }
            }
            Input::Pause => pane.queue.pause(),
        }
        self.save_queue();
    }

    pub fn queue_strip(&self, pane: &Pane, card: El) -> El {
        let Some(id) = pane.target.thread.filter(|_| !pane.queue.is_empty()) else {
            return card;
        };
        let c = self.data.colors;
        let q = &pane.queue;
        let op = |input| Action::Queue(id, q.version, input);
        let (label, icon, action) = if q.running {
            ("Pause", Icon::Stop, Input::Pause)
        } else {
            ("Resume", Icon::Send, Input::Resume)
        };
        let title = if q.running { "Queued" } else { "Paused" };
        let header = row()
            .w_full()
            .center_y()
            .child(
                text(format!("{title} · {}", q.items.len()))
                    .font(CAPTION)
                    .color(c.muted)
                    .grow(1.),
            )
            .child(named(format!("queue-toggle-{id}"), label, icon, c, op(action)).h(28.));
        let list = self.queue_list(id, q);
        card.child(
            col()
                .key(format!("queue-{id}"))
                .w_full()
                .child(header)
                .child(list),
        )
    }

    fn queue_list(&self, id: i64, q: &Queue) -> El {
        let c = self.data.colors;
        let op = |input| Action::Queue(id, q.version, input);
        let mut list = col()
            .w_full()
            .max_h(98.)
            .scroll(ScrollSpec::default())
            // A press under way must not land on what another change moved there.
            .key(format!("queued-{id}-{}", q.version))
            .transition(rune::Transition::none());
        for (i, input) in q.items.iter().take(WITH_RECOVERY).enumerate() {
            let key = format!("queued-{id}-{i}");
            let preview = edit::preview(input);
            let mut item = row().w_full().center_y().child(
                text(preview)
                    .font(CAPTION)
                    .color(c.text)
                    .truncate()
                    .min_w(0.)
                    .shrink()
                    .grow(1.),
            );
            if q.items.len() > 1 {
                item = item
                    .child(
                        small(
                            format!("{key}-up"),
                            "Move earlier",
                            Icon::Up,
                            c,
                            op(Input::Earlier(i)),
                        )
                        .disabled(i == 0),
                    )
                    .child(
                        small(
                            format!("{key}-down"),
                            "Move later",
                            Icon::Down,
                            c,
                            op(Input::Later(i)),
                        )
                        .disabled(i.saturating_add(1) == q.items.len()),
                    );
            }
            item = item.child(small(
                format!("{key}-edit"),
                "Edit queued message",
                Icon::Edit,
                c,
                op(Input::Edit(i)),
            ));
            list = list.child(item.child(small(
                format!("{key}-undo"),
                "Return to draft",
                Icon::UndoEdit,
                c,
                op(Input::Withdraw(i)),
            )));
        }
        list
    }
}

#[cfg(test)]
mod tests;
