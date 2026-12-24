mod index;
mod view;
pub use view::Marks;

use crate::{Studio, worker::Event};
use index::Scan;
pub use index::{Hit, Matches, Row, formatted};
use rune::{TextEdit, Tx};
use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

#[derive(Clone, Copy)]
pub enum Input {
    Open,
    Close,
    Step(bool),
    Retry,
}

#[derive(Default, PartialEq)]
enum Status {
    #[default]
    Ready,
    Pending,
    Reply,
    Failed,
}

#[derive(Default)]
pub struct State {
    thread: Option<i64>,
    field: TextEdit,
    query: String,
    plain: bool,
    running: Option<Arc<AtomicBool>>,
    status: Status,
    selected: usize,
    results: Matches,
    landing: bool,
    next_live: Option<Instant>,
}

impl State {
    pub fn open_in(&self, id: Option<i64>) -> bool {
        self.thread.is_some() && self.thread == id
    }

    pub(crate) fn cancel(&mut self) {
        if let Some(flag) = &self.running {
            flag.store(true, Ordering::Relaxed);
        }
        *self = Self {
            running: self.running.take(),
            ..Self::default()
        };
    }

    pub fn invalidate(&mut self, id: i64) {
        if self.thread == Some(id) && !self.query.is_empty() {
            self.status = Status::Pending;
        }
    }

    pub fn update_live(&mut self, id: i64) {
        if self.thread == Some(id) && !self.query.is_empty() && self.status == Status::Ready {
            self.status = Status::Reply;
        }
    }

    fn changed(&mut self, plain: bool) -> bool {
        let query = self.field.text.trim();
        if self.query == query && self.plain == plain {
            return false;
        }
        if let Some(flag) = &self.running {
            flag.store(true, Ordering::Relaxed);
        }
        self.query = query.to_owned();
        self.plain = plain;
        self.status = if query.is_empty() {
            Status::Ready
        } else {
            Status::Pending
        };
        self.results = Matches::default();
        self.landing = !query.is_empty();
        self.next_live = None;
        self.selected = 0;
        true
    }

    fn announce(&self, tx: &mut Tx) {
        let count = self.results.hits.len();
        let position = self.selected.saturating_add(1).min(count);
        let message = if self.results.partial {
            format!("Match {position} of {count} in partial results")
        } else if count == 0 {
            "No matches".into()
        } else {
            format!("Match {position} of {count}")
        };
        tx.announce(message, rune::LiveRegion::Polite);
    }

    fn step(&mut self, back: bool) {
        let last = self.results.hits.len().saturating_sub(1);
        self.selected = if back {
            self.selected.checked_sub(1).unwrap_or(last)
        } else if self.selected >= last {
            0
        } else {
            self.selected.saturating_add(1)
        };
        self.landing = !self.results.hits.is_empty();
    }

    fn replace(&mut self, results: Matches, top: Option<i64>) {
        if results.reply_only {
            self.results.update_reply(results);
            self.selected = self.selected.min(self.results.hits.len().saturating_sub(1));
            return;
        }
        let old = self.results.hits.get(self.selected);
        let row = old.map(|h| h.row).or_else(|| top.map(Row::Saved));
        let start = row.map_or(0, |row| results.hits.partition_point(|h| h.row < row));
        self.selected = if let Some(hit) = old
            && results.hits.get(start).is_some_and(|h| h.row == hit.row)
        {
            let from = self.results.hits.partition_point(|h| h.row < hit.row);
            let end = results.hits.partition_point(|h| h.row <= hit.row);
            start
                .saturating_add(self.selected.saturating_sub(from))
                .min(end.saturating_sub(1))
        } else if start >= results.hits.len() {
            0
        } else {
            start
        };
        self.results = results;
    }
}

impl Studio {
    pub fn sample_find(&mut self) {
        let Some(thread) = self.find.thread else {
            return;
        };
        let Some(page) = self.data.histories.get(&thread) else {
            return;
        };
        self.find.changed(self.display.chat.plain);
        let mut results = Matches::default();
        let scan = Scan {
            query: self.find.query.clone(),
            thread,
            plain: self.find.plain,
            cancel: Arc::default(),
            live: None,
        };
        scan.page(&mut results, page.before, &page.messages);
        self.find.status = Status::Ready;
        self.find
            .replace(results, page.messages.last().map(|m| m.id));
    }

    pub fn thread_find(&mut self, input: Input, tx: &mut Tx) {
        let Some(id) = self.active.target.thread else {
            return;
        };
        match input {
            Input::Open => {
                self.citing.clear_jump();
                if !self.find.open_in(Some(id)) {
                    self.find.cancel();
                    self.find.thread = Some(id);
                }
                let field = &mut self.find.field;
                field.set_selection(0, field.text.len());
            }
            Input::Close => {
                self.find.cancel();
                self.focus_editor(tx);
                return;
            }
            Input::Step(back) => {
                if !self.find.changed(self.display.chat.plain) {
                    self.find.step(back);
                    self.find.announce(tx);
                    self.land_match(id, None, tx);
                }
            }
            Input::Retry => {
                self.find.invalidate(id);
                self.find.landing = true;
            }
        }
        self.active.draft.focused = false;
        tx.focus("thread-query", false);
    }

    pub fn poll_find(&mut self, tx: &mut Tx) -> bool {
        let Some(id) = self.find.thread else {
            return false;
        };
        if self.active.target.thread != Some(id) || self.panel.is_some() {
            self.find.cancel();
            return true;
        }
        let changed = self.find.changed(self.display.chat.plain);
        if !matches!(self.find.status, Status::Pending | Status::Reply)
            || self.find.running.is_some()
        {
            return changed;
        }
        if let Some(wait) = self
            .find
            .next_live
            .and_then(|at| at.checked_duration_since(Instant::now()))
        {
            tx.wake_after(wait);
            return changed;
        }
        let Some(worker) = &self.worker else {
            return changed;
        };
        let reply = self.find.status == Status::Reply;
        let landing =
            self.find.landing && self.reading.get(&id).is_some_and(|r| r.before.is_none());
        self.find.status = Status::Ready;
        let cancel = Arc::new(AtomicBool::new(false));
        let scan = Scan {
            query: self.find.query.clone(),
            thread: id,
            plain: self.find.plain,
            cancel: cancel.clone(),
            live: self
                .jobs
                .get(&id)
                .map(|j| (j.input.prompt.clone(), j.live.reply.clone())),
        };
        self.find.next_live = scan
            .live
            .as_ref()
            .and_then(|_| Instant::now().checked_add(Duration::from_millis(250)));
        if worker
            .task(move |store| {
                Event::ThreadMatches(if reply {
                    Some(scan.reply())
                } else {
                    scan.run(store, landing).ok()
                })
            })
            .is_ok()
        {
            self.find.running = Some(cancel);
        } else {
            self.find.status = Status::Failed;
        }
        true
    }

    pub fn thread_matches(&mut self, results: Option<Matches>, tx: &mut Tx) {
        let Some(ticket) = self.find.running.take() else {
            return;
        };
        let Some(id) = self.find.thread else { return };
        if ticket.load(Ordering::Relaxed)
            || self.active.target.thread != Some(id)
            || self.panel.is_some()
            || self.find.changed(self.display.chat.plain)
        {
            return;
        }
        let Some(mut results) = results else {
            tx.announce("Search failed", rune::LiveRegion::Polite);
            self.find.status = Status::Failed;
            return;
        };
        let top = self
            .reading
            .get(&id)
            .and_then(|r| r.map.visible.first().copied());
        let page = results.page.take().filter(|_| {
            self.find.status != Status::Pending
                && self.pending.read == crate::RequestState::Idle
                && !self.pending.write
                && self.reading.get(&id).is_some_and(|r| r.before.is_none())
        });
        self.find.replace(results, top);
        if self.find.landing {
            self.find.announce(tx);
        }
        self.find.landing &= !self.find.results.hits.is_empty();
        self.land_match(id, page, tx);
    }

    fn land_match(&mut self, id: i64, target: Option<Box<crate::worker::History>>, tx: &mut Tx) {
        let Some(hit) = self.find.results.hits.get(self.find.selected) else {
            return;
        };
        if !self.find.landing {
            return;
        }
        let Some(page) = self.data.histories.get(&id) else {
            return;
        };
        let loaded = match hit.row {
            Row::Saved(n) => page
                .messages
                .iter()
                .any(|m| m.id == n && m.version == hit.version),
            Row::Prompt | Row::Reply => page.before.is_none(),
        };
        let Some(read) = self.reading.get(&id) else {
            return;
        };
        let row = match hit.row {
            Row::Saved(n) => format!("message-{n}"),
            Row::Prompt => format!("live-prompt-{id}"),
            Row::Reply => format!("live-reply-{id}"),
        };
        self.find.landing = false;
        if !loaded || read.before != page.before {
            let before = hit.before;
            if let Some(target) = target.filter(|h| h.before == before) {
                self.position_page(id, before);
                self.data.histories.insert(id, *target);
                self.check_reading_source();
            } else {
                self.read_page(id, before);
            }
            self.reading.entry(id).or_default().match_row.set(Some(row));
        } else {
            tx.scroll_center_highlight_in_instant(read.key(id), row, "current-match");
        }
    }
}

#[cfg(test)]
mod tests;
