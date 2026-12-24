use super::{Citation, Hit, Marks, QuoteSource, Row, Studio, Target, Tx, selection};
use crate::worker::Event;

impl Studio {
    pub(super) fn open_quote(&mut self, n: u8, message: Option<i64>, index: usize, tx: &mut Tx) {
        let Some(pane) = self.pane(n) else { return };
        let quote = match message {
            Some(id) => pane
                .target
                .thread
                .and_then(|t| self.data.histories.get(&t))
                .and_then(|h| h.messages.iter().find(|m| m.id == id))
                .and_then(|m| m.citations.get(index)),
            None => pane.quotes.get(index).map(|d| &d.quote),
        };
        let Some(quote) = quote.cloned() else { return };
        let project = pane.target.project;
        if self
            .thread(quote.thread)
            .is_none_or(|t| t.project != project)
        {
            self.note = Some("Source thread unavailable. Your quote is saved.".into());
            return;
        }
        self.activate(n);
        let thread = quote.thread;
        let target = Target {
            project,
            thread: Some(thread),
            parent: None,
        };
        self.select(target, tx);
        if self.active.target != target {
            return;
        }
        self.find.cancel();
        self.citing.clear_jump();
        match &quote.source {
            QuoteSource::Message { message, .. } => self.saved_source(*message, quote, tx),
            QuoteSource::Stream { turn } => {
                if self.source_text(thread, &quote.source).is_some() {
                    self.live_source(quote, tx);
                } else if let Some(reply) = self.data.histories.get(&thread).and_then(|h| {
                    h.messages.iter().find(|m| {
                        m.role == "assistant" && m.work.as_ref().is_some_and(|w| &w.turn == turn)
                    })
                }) {
                    self.saved_source(reply.id, quote, tx);
                } else {
                    self.lookup_source(quote);
                }
            }
        }
    }

    fn lookup_source(&mut self, quote: Citation) {
        let QuoteSource::Stream { turn } = &quote.source else {
            return;
        };
        let Some(worker) = &self.worker else {
            self.note = Some("Source unavailable. Your quote is saved.".into());
            return;
        };
        self.citing.sequence = self.citing.sequence.saturating_add(1);
        let seq = self.citing.sequence;
        let turn = turn.clone();
        let thread = quote.thread;
        match worker.task(move |db| {
            Event::QuoteLocation(
                seq,
                db.reply_for_turn(thread, &turn).map_err(|e| e.to_string()),
            )
        }) {
            Ok(()) => self.citing.resolving = Some(quote),
            Err(e) => self.note = Some(e.to_string()),
        }
    }

    pub fn quote_location(&mut self, seq: u64, result: Result<Option<i64>, String>, tx: &mut Tx) {
        if seq != self.citing.sequence {
            return;
        }
        let Some(q) = self.citing.resolving.take() else {
            return;
        };
        if self.active.target.thread != Some(q.thread)
            || self.panel.is_some()
            || self.find.open_in(Some(q.thread))
        {
            return;
        }
        match result {
            Ok(Some(message)) => self.saved_source(message, q, tx),
            Ok(None) => {
                self.note = Some("This turn has no saved reply. Your quote is saved.".into());
            }
            Err(e) => self.note = Some(e),
        }
    }

    fn live_source(&mut self, quote: Citation, tx: &mut Tx) {
        let thread = quote.thread;
        let row = format!("live-reply-{thread}");
        let mark = Hit {
            row: Row::Reply,
            before: None,
            version: 0,
            ranges: std::iter::once(quote.span.clone()).collect(),
        };
        self.citing.live = Some((quote, mark));
        if self
            .data
            .histories
            .get(&thread)
            .is_some_and(|h| h.before.is_none())
            && let Some(read) = self.reading.get(&thread).filter(|r| r.before.is_none())
        {
            tx.scroll_center_highlight_in_instant(read.key(thread), row, "current-match");
        } else {
            self.read_page(thread, None);
            self.reading
                .entry(thread)
                .or_default()
                .match_row
                .set(Some(row));
        }
    }

    pub fn live_marks(&self, thread: i64, job: &crate::Job) -> Marks<'_> {
        if self.find.open_in(Some(thread)) {
            return self.find.marks(Row::Reply, 0);
        }
        if let Some((q, hit)) = &self.citing.live
            && q.thread == thread
            && let QuoteSource::Stream { turn } = &q.source
            && job.live.turn.as_ref() == Some(turn)
        {
            return Marks::quote(hit);
        }
        Marks::default()
    }

    pub fn reconcile_live_source(&mut self) {
        let Some((q, _)) = &self.citing.live else {
            return;
        };
        if self.source_text(q.thread, &q.source).is_some() {
            return;
        }
        let Some((q, _)) = self.citing.live.take() else {
            return;
        };
        let QuoteSource::Stream { turn } = &q.source else {
            return;
        };
        if self.active.target.thread != Some(q.thread)
            || self.panel.is_some()
            || self.find.open_in(Some(q.thread))
        {
            return;
        }
        let Some(h) = self
            .data
            .histories
            .get(&q.thread)
            .filter(|h| h.before.is_none())
        else {
            return;
        };
        let reply = h
            .messages
            .iter()
            .find(|m| m.role == "assistant" && m.work.as_ref().is_some_and(|w| &w.turn == turn));
        if let Some(row) = reply {
            self.citing.jump = Some((q, row.id));
            self.resume_quote(false);
        } else {
            self.note = Some("This turn has no saved reply. Your quote is saved.".into());
        }
    }

    fn saved_source(&mut self, message: i64, quote: Citation, tx: &mut Tx) {
        let thread = quote.thread;
        self.citing.jump = Some((quote, message));
        if self.data.histories.get(&thread).is_some_and(|h| {
            h.messages.iter().any(|m| m.id == message)
                && self
                    .reading
                    .get(&thread)
                    .is_some_and(|r| r.before == h.before)
        }) {
            self.resume_quote(false);
            if let Some(read) = self.reading.get(&thread) {
                let key = format!("message-{message}");
                if self.citing.mark.is_some() {
                    tx.scroll_center_highlight_in_instant(read.key(thread), key, "current-match");
                } else {
                    tx.scroll_key_to(key, 24.);
                }
            }
        } else {
            self.read_page(thread, message.checked_add(1));
        }
    }

    pub fn resume_quote(&mut self, on_mount: bool) {
        let Some((q, message)) = self.citing.jump.take() else {
            return;
        };
        if self.active.target.thread != Some(q.thread) {
            return;
        }
        let Some(read) = self.reading.get(&q.thread) else {
            return;
        };
        let Some(m) = self.data.histories.get(&q.thread).and_then(|h| {
            h.messages
                .iter()
                .find(|m| m.id == message && m.role == "assistant")
        }) else {
            self.note = Some("Source unavailable. Your quote is saved.".into());
            return;
        };
        let Some(ranges) = selection::locate(&q, m, self.display.chat.plain) else {
            self.note = Some("The source changed. Your original quote is saved.".into());
            if on_mount {
                read.landing.set(Some(message));
            }
            return;
        };
        self.citing.mark = Some(Hit {
            row: Row::Saved(message),
            version: m.version,
            before: read.before,
            ranges,
        });
        if on_mount {
            read.match_row.set(Some(format!("message-{message}")));
        }
    }
}
