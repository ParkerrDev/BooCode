use super::{Page, Query, State, net::Delivery};
use crate::files::Pending;
use rune::{TextEdit, Tx};
use std::{collections::VecDeque, time::Instant};

pub(super) const LIMIT: usize = 8;
pub(super) const THREADS: usize = 16;

#[derive(PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Queue {
    pub items: VecDeque<Pending>,
    #[serde(skip)]
    pub running: bool,
    #[serde(skip)]
    retry: bool,
    target: Delivery,
}

impl State {
    pub fn queue(&self) -> Option<&Queue> {
        self.queues.get(&self.thread)
    }

    pub fn queue_changed(&self) -> bool {
        self.before == 0
            && self.queue().is_some_and(|queue| {
                self.transcript
                    .delivery
                    .is_some_and(|current| current != queue.target)
            })
    }

    pub fn can_send_separately(&self) -> bool {
        self.queue().is_some_and(|q| !q.running)
            && self.queue_changed()
            && !self.transcript.running
            && !self.transcript.stopping
    }

    pub fn queue_note(&self) -> &'static str {
        if !self.queue_changed() {
            return "Paused for review. Return to the chat to resume.";
        }
        if !self.draft.text.is_empty() || !self.selected().is_empty() {
            return "The chat changed. Finish your draft first. These follow-ups will stay paused.";
        }
        "The chat changed. Use Take back to review and send one message at a time."
    }

    pub fn pause_queue(&mut self) {
        if let Some(queue) = self.queues.get_mut(&self.thread) {
            queue.running = false;
            queue.retry = false;
        }
    }

    pub fn can_queue(&self) -> bool {
        self.page == Page::Chat
            && self.ws.control
            && self.gateway.is_some()
            && self.project().is_some()
            && self.before == 0
            && !self.transcript.stopping
            && !self.queue_changed()
            && self.transcript.delivery.is_some_and(|d| d.after.is_some())
            && (self.transcript.running || self.queue().is_some())
    }

    pub fn enqueue(&mut self) {
        if self.busy || !self.can_queue() || !self.valid_draft() {
            return;
        }
        let Some(target) = self.transcript.delivery else {
            return;
        };
        if self.queue().is_none() && self.queues.len() >= THREADS {
            self.error = "Finish a queue in another chat first.".into();
            return;
        }
        let item = self.pending();
        self.write_small();
        let queue = self.queues.entry(self.thread).or_insert_with(|| Queue {
            items: VecDeque::new(),
            running: self.transcript.running,
            retry: false,
            target,
        });
        if queue.target != target {
            self.error = "Conversation changed. Review the paused messages first.".into();
        } else if queue.items.len() >= LIMIT {
            self.error = "Eight messages queued. Your draft stays here.".into();
        } else {
            self.error.clear();
            queue.items.push_back(item);
            if self.protect_draft(Pending::Text(String::new())) {
                self.draft.clear();
                self.files.drafts.remove(&self.thread);
            } else if let Some(q) = self.queues.get_mut(&self.thread) {
                q.items.pop_back();
                if q.items.is_empty() {
                    self.queues.remove(&self.thread);
                }
            }
        }
    }

    pub fn review_queue(&mut self) {
        if self.page == Page::Chat && self.queue().is_some() && !self.busy {
            self.pause_queue();
            self.error.clear();
            self.page = Page::Outbox;
        }
    }

    pub fn toggle_queue(&mut self) {
        if self.busy || self.page != Page::Chat {
            return;
        }
        if self.queue_changed() {
            self.review_queue();
            return;
        }
        let Some(queue) = self.queues.get_mut(&self.thread) else {
            return;
        };
        queue.running = !queue.running;
        queue.retry = queue.running && !self.transcript.running && !self.transcript.succeeded;
        if queue.running {
            // Resume always reads the latest page. It never trusts a cached idle state.
            self.request(Query::Messages(self.thread, 0));
        }
    }

    /// Whether the agent can be stopped to take the next message now.
    pub fn can_hurry(&self) -> bool {
        !self.busy
            && self.transcript.turn.is_some()
            && self.transcript.running
            && !self.queue_changed()
            && self.queue().is_some()
    }

    /// Stops the agent. The first message in line goes as soon as it has.
    pub fn hurry_queue(&mut self) {
        let Some(turn) = self.transcript.turn.clone().filter(|_| self.can_hurry()) else {
            return;
        };
        self.request(Query::Stop(self.thread, turn));
        if let Some(queue) = self.queues.get_mut(&self.thread) {
            queue.running = true;
            queue.retry = true;
        }
    }

    pub fn move_queued(&mut self, index: usize, up: bool) {
        if self.page != Page::Outbox || self.busy {
            return;
        }
        let Some(queue) = self.queues.get_mut(&self.thread) else {
            return;
        };
        let to = if up {
            index.checked_sub(1)
        } else {
            index.checked_add(1)
        };
        if let Some(to) = to
            && to < queue.items.len()
            && index < queue.items.len()
        {
            queue.items.swap(index, to);
            if !self.checkpoint()
                && let Some(q) = self.queues.get_mut(&self.thread)
            {
                q.items.swap(index, to);
            }
        }
    }

    pub fn withdraw(&mut self, index: usize, tx: &mut Tx) {
        if self.busy || !matches!(self.page, Page::Chat | Page::Outbox) {
            return;
        }
        self.pause_queue();
        if !self.draft.text.is_empty() || !self.selected().is_empty() {
            self.page = Page::Chat;
            self.error =
                "Queue paused. Open Follow-ups to edit without replacing your draft.".into();
            return;
        }
        let Some(queue) = self.queues.get_mut(&self.thread) else {
            return;
        };
        let Some(body) = queue.items.remove(index) else {
            return;
        };
        if !self.protect_draft(body.clone()) {
            if let Some(q) = self.queues.get_mut(&self.thread) {
                q.items.insert(index, body);
            }
            return;
        }
        if self.queue().is_some_and(|q| q.items.is_empty()) {
            self.queues.remove(&self.thread);
        }
        self.page = Page::Chat;
        self.error.clear();
        if let Pending::Attached { files, .. } = &body {
            self.files.drafts.insert(self.thread, files.clone());
        }
        self.draft = TextEdit::new(body.text().to_owned());
        self.draft.set_caret(self.draft.text.len());
        self.focus("draft", tx);
    }

    pub fn advance_queue(&mut self) {
        let Some(queue) = self.queue().filter(|q| q.running) else {
            return;
        };
        if self.transcript.stopping && queue.retry {
            return;
        }
        if !self.can_queue() || Some(queue.target) != self.transcript.delivery {
            self.pause_queue();
            self.error = "The chat changed. Review your paused follow-ups.".into();
        } else if !self.transcript.running {
            if !self.transcript.succeeded && !queue.retry {
                self.pause_queue();
            } else if let Some(body) = queue.items.front() {
                if !body.parts().is_empty() && !self.can_attach() {
                    self.pause_queue();
                    self.error = "Update the computer to send queued files.".into();
                    return;
                }
                let (item, target) = (body.clone(), queue.target);
                self.deliver(item, target, true);
            }
        }
    }

    pub fn matches_front(&self, body: &Pending, target: Delivery) -> bool {
        self.queue()
            .is_some_and(|q| q.target == target && q.items.front().is_some_and(|v| v == body))
    }

    pub fn delivered(
        &mut self,
        id: i64,
        body: &Pending,
        (prior, next): (Delivery, Delivery),
        tx: &mut Tx,
    ) {
        if self.thread != id || !self.matches_front(body, prior) {
            return;
        }
        if let Some(queue) = self.queues.get_mut(&id) {
            queue.items.pop_front();
            queue.target = next;
            queue.retry = false;
            if queue.items.is_empty() {
                self.queues.remove(&id);
            }
        }
        if self.checkpoint() {
            if !body.parts().is_empty() {
                self.collect_files();
            }
            self.request(Query::Messages(id, 0));
        }
        tx.scroll_to_bottom("messages");
    }
}

pub(super) struct Edit {
    thread: i64,
    index: usize,
    target: Delivery,
    original: Pending,
}

impl State {
    pub(super) fn edit_queued(&mut self, index: usize, tx: &mut Tx) {
        if self.busy || self.page != Page::Outbox {
            return;
        }
        let Some(queue) = self.queue().filter(|q| !q.running) else {
            return;
        };
        let Some(item) = queue.items.get(index) else {
            return;
        };
        let draft = TextEdit::new(item.text().to_owned());
        self.queue_edit = Some(Edit {
            thread: self.thread,
            index,
            target: queue.target,
            original: item.clone(),
        });
        self.edits = draft;
        self.edits.set_caret(self.edits.text.len());
        self.error.clear();
        self.page = Page::QueueEdit(Instant::now());
        self.focus("queue-body", tx);
    }

    pub(super) fn editing_queued(&self) -> Option<&Pending> {
        let edit = self.queue_edit.as_ref()?;
        let queue = self.queue()?;
        if edit.thread != self.thread || queue.running || queue.target != edit.target {
            return None;
        }
        queue
            .items
            .get(edit.index)
            .filter(|item| **item == edit.original)
    }

    pub(super) fn save_queued(&mut self, opened: Instant) {
        if self.busy || self.page != Page::QueueEdit(opened) {
            return;
        }
        if self.editing_queued().is_none() {
            self.error = "The queue changed. Copy your text and reopen the message.".into();
            return;
        }
        if let Some(error) = Self::text_error(&self.edits.text) {
            self.error = error.into();
            return;
        }
        let Some(edit) = self.queue_edit.as_ref() else {
            return;
        };
        let index = edit.index;
        let Some(item) = self
            .queues
            .get_mut(&self.thread)
            .and_then(|q| q.items.get_mut(index))
        else {
            return;
        };
        let old = item.replace_text(self.edits.text.clone());
        if self.checkpoint() {
            self.back();
        } else if let Some(item) = self
            .queues
            .get_mut(&self.thread)
            .and_then(|q| q.items.get_mut(index))
        {
            item.replace_text(old);
        }
    }
}
