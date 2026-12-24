use crate::files::Pending;
use crate::{
    Page, Query, State,
    net::Delivery,
    send_grace::{MAX_PROMPT_BYTES, SEND_GRACE, local_prompt},
};
use rune::{Key, KeyEvent, Tx};
use std::time::{Duration, Instant};

pub struct Held {
    pub started: Instant,
    pub seconds: u64,
    thread: i64,
    pub item: Pending,
    target: Delivery,
    queued: bool,
}

impl Held {
    pub(super) fn new(thread: i64, item: Pending, target: Delivery, queued: bool) -> Self {
        Self {
            started: Instant::now(),
            seconds: SEND_GRACE.as_secs(),
            thread,
            item,
            target,
            queued,
        }
    }
}

impl State {
    fn can_send(&self) -> bool {
        self.page == Page::Chat
            && !self.busy
            && self.ws.control
            && self.gateway.is_some()
            && !self.transcript.running
            && !self.transcript.stopping
            && self.project().is_some()
    }

    pub fn hold_send(&mut self) {
        if self.can_send()
            && (self.queue().is_none() || self.can_send_separately())
            && self.held.is_none()
            && self.valid_draft()
        {
            let Some(target) = self.transcript.delivery.filter(|_| self.before == 0) else {
                self.error = "Open the latest messages and refresh before sending.".into();
                return;
            };
            self.error.clear();
            let item = self.pending();
            if !self.protect_draft(item.clone()) {
                return;
            }
            self.write_small();
            self.held = Some(Held::new(self.thread, item, target, false));
        }
    }

    pub(super) fn valid_draft(&mut self) -> bool {
        if !self.selected().is_empty() && !self.can_attach() {
            self.error =
                "Open the latest messages on an updated computer before sending files.".into();
            return false;
        }
        if let Some(error) = Self::text_error(&self.draft.text) {
            self.error = error.into();
            return false;
        }
        true
    }

    pub(super) fn text_error(body: &str) -> Option<&'static str> {
        if body.len() > MAX_PROMPT_BYTES || body.contains('\0') {
            return Some("Shorten the message or remove invalid characters.");
        }
        if local_prompt(body) {
            return Some("Run this local command on your computer. Your draft stays here.");
        }
        body.trim().is_empty().then_some("Enter a message.")
    }

    pub fn interrupt_send(&mut self) {
        self.pause_queue();
        if let Some(held) = self.held.take() {
            self.error = if held.queued {
                "Send canceled. Your queue is paused.".into()
            } else {
                "Send canceled. Your message is still a draft.".into()
            };
        }
    }

    pub fn attention(&mut self, active: bool, _: &mut Tx) {
        if !active {
            self.interrupt_send();
            if !matches!(
                self.page,
                Page::Projects | Page::Connect | Page::Disconnect | Page::Start
            ) {
                self.persist_private();
            }
            return;
        }
        // Back in the app: what is on the screen may be old by now.
        self.aside.seen = None;
        self.refresh = self
            .refresh
            .and(Instant::now().checked_sub(Duration::from_secs(60)));
    }

    pub fn undo_send(&mut self, tx: &mut Tx) {
        if let Some(held) = self.held.take() {
            if held.queued {
                self.withdraw(0, tx);
            } else {
                tx.focus("draft", false);
            }
        }
    }

    pub fn escape_send(&mut self, event: &KeyEvent, tx: &mut Tx) -> bool {
        if event.key == Key::Escape && !self.busy && matches!(self.page, Page::QueueEdit(_)) {
            self.back();
            return true;
        }
        if event.key != Key::Escape || self.busy || self.page != Page::Chat {
            return false;
        }
        if self.held.is_some() {
            self.undo_send(tx);
            return true;
        }
        if let Some(last) = self.queue().and_then(|q| q.items.len().checked_sub(1)) {
            self.withdraw(last, tx);
            return true;
        }
        false
    }

    fn matches_hold(&self, held: &Held) -> bool {
        self.can_send()
            && held.thread == self.thread
            && self.before == 0
            && Some(held.target) == self.transcript.delivery
            && (held.item.parts().is_empty() || self.can_attach())
            && if held.queued {
                self.queue().is_some_and(|q| q.running)
                    && self.matches_front(&held.item, held.target)
            } else {
                held.item.text() == self.draft.text
                    && held.item.parts() == self.selected()
                    && (self.queue().is_none() || self.can_send_separately())
            }
    }

    pub fn send_now(&mut self, started: Instant) {
        let Some(held) = &self.held else { return };
        if held.started != started {
            return;
        }
        if !self.matches_hold(held) {
            self.interrupt_send();
            return;
        }
        if !self.protect_draft(self.pending()) {
            self.held = None;
            return;
        }
        if let Some(held) = self.held.take() {
            self.request(match held.item {
                Pending::Text(body) if held.queued => Query::Queued(held.thread, body, held.target),
                Pending::Text(body) => Query::Run(held.thread, body, held.target),
                item @ Pending::Attached { .. } => {
                    let Some(upload) = self.dispatch(item, held.queued) else {
                        self.pause_queue();
                        self.error =
                            "File unavailable. Check the attachments before resending.".into();
                        return;
                    };
                    Query::Upload(Box::new(upload))
                }
            });
        }
    }

    pub fn poll_send(&mut self, now: Instant, tx: &mut Tx) -> bool {
        let Some(held) = &self.held else { return false };
        if !tx.window_visible() || !self.matches_hold(held) {
            self.interrupt_send();
            return true;
        }
        let elapsed = now.saturating_duration_since(held.started);
        if elapsed >= SEND_GRACE {
            self.send_now(held.started);
            return true;
        }
        let next = Duration::from_secs(elapsed.as_secs().saturating_add(1));
        tx.wake_after(next.min(SEND_GRACE).saturating_sub(elapsed));
        let seconds = SEND_GRACE.as_secs().saturating_sub(elapsed.as_secs());
        if let Some(held) = &mut self.held
            && held.seconds != seconds
        {
            held.seconds = seconds;
            return true;
        }
        false
    }

    pub fn sent(&mut self, id: i64, item: &Pending, tx: &mut Tx) {
        if self.page != Page::Chat || self.thread != id {
            return;
        }
        if self.draft.text == item.text() && item.parts() == self.selected() {
            if !item.parts().is_empty() {
                self.files.drafts.remove(&id);
            }
            self.draft.clear();
        }
        self.persist_private();
        self.collect_files();
        self.request(Query::Messages(id, 0));
        tx.scroll_to_bottom("messages");
    }
}
