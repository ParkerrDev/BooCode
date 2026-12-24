use crate::{
    Action, Change, Job, Pane, Studio,
    controls::{CAPTION, Icon, named},
};
use rune::{El, Tx, el, row, text};
use std::{
    sync::mpsc::SyncSender,
    time::{Duration, Instant},
};

pub use omarchycode::SEND_GRACE as GRACE;

pub struct Hold {
    started: Instant,
    sender: SyncSender<()>,
    seconds: u64,
}

impl Hold {
    pub fn new(sender: SyncSender<()>) -> Self {
        Self {
            started: Instant::now(),
            sender,
            seconds: GRACE.as_secs(),
        }
    }

    fn tick(&mut self, left: Duration, tx: &mut Tx) -> bool {
        let seconds = left
            .as_secs()
            .saturating_add(u64::from(left.subsec_nanos() != 0));
        let next = Duration::from_secs(seconds.saturating_sub(1));
        tx.wake_after(left.saturating_sub(next));
        std::mem::replace(&mut self.seconds, seconds) != seconds
    }
}

pub enum Stage {
    Preparing,
    Cancelled,
}

impl Job {
    pub fn dispatch(&mut self) -> bool {
        if let Some(hold) = &self.hold
            && hold.sender.try_send(()).is_ok()
        {
            self.live = crate::work::Live::new();
            self.hold = None;
            return true;
        }
        false
    }
}

impl Studio {
    pub fn undo_pressed(&mut self, id: i64, worker: std::thread::ThreadId, tx: &mut Tx) {
        if self.matches_hold(id, worker) {
            self.undo_held(id, tx);
        }
    }

    pub fn now_pressed(&mut self, id: i64, worker: std::thread::ThreadId) {
        if self.matches_hold(id, worker) {
            self.release_hold(id);
        }
    }

    fn matches_hold(&self, id: i64, worker: std::thread::ThreadId) -> bool {
        self.jobs
            .get(&id)
            .is_some_and(|job| job.hold.is_some() && job.handle.thread().id() == worker)
    }

    pub fn save_hold(&mut self, id: i64) {
        if let Err(error) = self.save_workspace() {
            self.cancel_unsaved(id, &error);
        } else if let Some(hold) = self.jobs.get_mut(&id).and_then(|job| job.hold.as_mut()) {
            // A slow workspace write must not consume the user's time to undo.
            hold.started = Instant::now();
        }
    }

    fn cancel_unsaved(&mut self, id: i64, error: &anyhow::Error) {
        self.reclaim_send(id);
        self.note = Some(format!("Send canceled. Could not save the draft. {error}"));
    }

    fn reclaim_send(&mut self, id: i64) {
        let number = self
            .panes()
            .find(|p| p.target.thread == Some(id))
            .map(|p| p.number);
        if let Some(slot) = number {
            self.restore_held(slot);
        } else if self.jobs.get(&id).is_some_and(|job| job.hold.is_some()) {
            self.jobs.remove(&id);
        }
    }

    fn release_hold(&mut self, id: i64) {
        // Remove only this countdown from the saved session before unblocking its worker.
        if let Err(error) = self.save_before_dispatch(Some(id)) {
            self.cancel_unsaved(id, &error);
            return;
        }
        if let Some(job) = self.jobs.get_mut(&id)
            && !job.dispatch()
        {
            self.reclaim_send(id);
            self.note = Some("The send worker stopped before delivery. Draft restored.".into());
            if let Err(error) = self.save_workspace() {
                self.note = Some(format!(
                    "Send canceled. Draft is only in this window. {error}"
                ));
            }
        }
    }
    pub fn release_sends(&mut self, tx: &mut Tx) -> bool {
        if self.pending.quit
            || matches!(self.panel, Some(crate::Panel::Quit | crate::Panel::Discard))
        {
            return false;
        }
        let mut changed = false;
        let mut due = Vec::new();
        for (&id, job) in self.jobs.iter_mut().take(16) {
            let Some(hold) = &mut job.hold else {
                continue;
            };
            let left = GRACE.saturating_sub(hold.started.elapsed());
            if left.is_zero() {
                due.push(id);
            } else {
                changed |= hold.tick(left, tx);
            }
        }
        for id in due {
            self.release_hold(id);
            changed = true;
        }
        changed
    }

    pub fn undo_held(&mut self, id: i64, tx: &mut Tx) {
        if self.jobs.get(&id).is_none_or(|job| job.hold.is_none()) {
            return;
        }
        let number = self
            .panes()
            .find(|p| p.target.thread == Some(id))
            .map(|p| p.number);
        let Some(number) = number else { return };
        let typing = self.pane(number).is_some_and(Pane::composing);
        self.restore_held(number);
        let note = if typing {
            "Send undone. Your message is paused above the current draft."
        } else {
            "Send undone. Nothing reached the provider."
        };
        self.note = Some(note.into());
        self.focus_pane(number, tx);
        self.persist();
        if let Err(e) = self.save_workspace() {
            self.note = Some(e.to_string());
        }
    }

    pub fn restore_held(&mut self, number: u8) {
        let workspace = self.data.workspace;
        let Some(id) = self.pane(number).and_then(|p| p.target.thread) else {
            return;
        };
        if self.jobs.get(&id).is_none_or(|job| job.hold.is_none()) {
            return;
        }
        let Some(job) = self.jobs.remove(&id) else {
            return;
        };
        // Dropping the sender releases the worker without opening the provider.
        drop(job.hold);
        if let Some(pane) = self.pane_mut(number) {
            if pane.composing() {
                pane.queue.restore(job.input);
            } else {
                pane.queue.pause();
                pane.recover_input(job.input, workspace);
            }
        }
    }

    pub fn send_strip(&self, pane: &Pane, card: El) -> El {
        let Some(id) = pane.target.thread else {
            return card;
        };
        let Some(job) = self.jobs.get(&id) else {
            return card;
        };
        let c = self.data.colors;
        let mut bar = row().center_y().w_full().gap(4.);
        if let Some(hold) = &job.hold {
            let worker = job.handle.thread().id();
            bar = bar
                .key(format!("countdown-{worker:?}"))
                .child(
                    named(
                        format!("undo-send-{id}"),
                        "Undo send",
                        Icon::UndoEdit,
                        c,
                        Action::UndoSend(id, worker),
                    )
                    .help("Esc · Return to the draft before the provider sees it"),
                )
                .child(
                    text(format!("{}s", hold.seconds))
                        .font(CAPTION.mono())
                        .color(c.muted),
                )
                .child(el().grow(1.))
                .child(named(
                    format!("now-{id}"),
                    "Send now",
                    Icon::Send,
                    c,
                    Action::SendNow(id, worker),
                ));
        } else if let Some(turn) = &job.live.turn {
            bar = bar.child(named(format!("rewind-{id}"),"Rewind",Icon::UndoEdit,c,Action::Rewind(id,turn.clone()))
                .help("Stop and continue before this prompt. Files and external actions stay unchanged."))
                .child(text("Keep original in history").font(CAPTION).color(c.muted).truncate().shrink());
        } else {
            return card;
        }
        card.child(bar)
    }

    pub fn open_rewind(&mut self, thread: omarchycode::Thread, tx: &mut Tx) {
        self.select(
            crate::Target {
                project: thread.project,
                thread: Some(thread.id),
                parent: None,
            },
            tx,
        );
        if self.active.target.thread == Some(thread.id) {
            self.active.provider = thread.provider;
            self.note = Some("Rewound. The original is in history. File changes remain.".into());
        }
    }

    pub fn rewind(&mut self, id: i64, turn: String, tx: &mut Tx) {
        let slot = self
            .panes()
            .find(|p| p.target.thread == Some(id))
            .map(|p| p.number);
        if let Some(n) = slot {
            self.activate(n);
            if self.active.target.thread == Some(id) {
                self.write(Change::Rewind(id, turn));
                self.focus_editor(tx);
            }
        }
    }

    pub fn composer_escape(&mut self, event: &rune::KeyEvent, tx: &mut Tx) -> bool {
        if event.key != rune::Key::Escape || self.panel.is_some() {
            return false;
        }
        // Escape while dictating throws the recording away and nothing else.
        if self.speech.dictation.recording() {
            self.dictate(crate::dictation::Input::Discard, tx);
            return true;
        }
        if self.pending.sending.is_some() {
            self.pending.sending = Some(Stage::Cancelled);
            self.note = Some("Send undone. Nothing reached the provider.".into());
            return true;
        }
        // A long prompt gets small first. Another Escape stops the agent.
        self.shrink_first(tx) || self.escape_send(tx)
    }

    pub fn escape_send(&mut self, tx: &mut Tx) -> bool {
        let Some(id) = self.active.target.thread else {
            return false;
        };
        let Some(job) = self.jobs.get(&id) else {
            return self.withdraw_last(id, tx);
        };
        if job.hold.is_some() {
            self.undo_held(id, tx);
        } else if !self.withdraw_last(id, tx)
            && !self.active.composing()
            && let Some(job) = self.jobs.get(&id)
        {
            job.stop();
        }
        true
    }
}
