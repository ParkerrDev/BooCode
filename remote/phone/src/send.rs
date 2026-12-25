use crate::files::Pending;
use crate::{
    Page, Query, State,
    net::Delivery,
    send_grace::{MAX_PROMPT_BYTES, local_prompt},
};
use rune::{Key, KeyEvent, Tx};
use std::time::{Duration, Instant};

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

    pub fn send_draft(&mut self) {
        if !self.can_send()
            || !(self.queue().is_none() || self.can_send_separately())
            || !self.valid_draft()
        {
            return;
        }
        let Some(target) = self.transcript.delivery.filter(|_| self.before == 0) else {
            self.error = "Open the latest messages and refresh before sending.".into();
            return;
        };
        self.write_small();
        self.deliver(self.pending(), target, false);
    }

    /// Hands a message to the computer. What is typed is on the phone's disk first.
    pub(super) fn deliver(&mut self, item: Pending, target: Delivery, queued: bool) {
        self.error.clear();
        if !self.protect_draft(self.pending()) {
            self.pause_queue();
            return;
        }
        let id = self.thread;
        let query = match item {
            Pending::Text(body) if queued => Query::Queued(id, body, target),
            Pending::Text(body) => Query::Run(id, body, target),
            item @ Pending::Attached { .. } => {
                let Some(upload) = self.dispatch(item, queued) else {
                    self.pause_queue();
                    self.error = "File unavailable. Check the attachments before resending.".into();
                    return;
                };
                Query::Upload(Box::new(upload))
            }
        };
        self.request(query);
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

    pub fn attention(&mut self, active: bool, _: &mut Tx) {
        if !active {
            self.pause_queue();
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

    pub fn escape_send(&mut self, event: &KeyEvent, tx: &mut Tx) -> bool {
        if event.key == Key::Escape && !self.busy && matches!(self.page, Page::QueueEdit(_)) {
            self.back();
            return true;
        }
        if event.key != Key::Escape || self.busy || self.page != Page::Chat {
            return false;
        }
        if let Some(last) = self.queue().and_then(|q| q.items.len().checked_sub(1)) {
            self.withdraw(last, tx);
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
