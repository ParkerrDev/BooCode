//! Messages on their way to another computer. One that may be there already is
//! never sent again by itself, and never goes back into the draft.
use super::nowhere;
use crate::{Pane, Studio, Target, layout::DRAFT_LIMIT, worker::Submission};
pub use omarchycode::seat::Doubt;
use omarchycode_remote::Stand;
use std::time::{Duration, Instant};

/// How long a closing window waits for messages that just left.
const PARTING: Duration = Duration::from_secs(3);

impl Studio {
    /// The pane of a thread. One that was closed waits in the sidebar, so what
    /// comes back has a place.
    pub fn home_or_new(&mut self, id: i64) -> Option<&mut Pane> {
        if self.home(id).is_none() && self.drafts.len() < DRAFT_LIMIT {
            let known = self.thread(id).cloned();
            let stored = || self.store.as_ref()?.thread_by_id(id).ok();
            let thread = known.or_else(stored)?;
            let target = Target {
                project: thread.project,
                thread: Some(id),
                parent: None,
            };
            self.drafts.push(Pane::new(1, target, thread.provider));
        }
        self.home_mut(id)
    }

    /// Nobody can tell whether a message arrived. It stays in sight, and the
    /// person says whether it goes again.
    pub fn may_have_arrived(&mut self, id: i64, doubt: Doubt) {
        self.follow_work(id);
        let Some(job) = self.jobs.remove(&id) else {
            return;
        };
        self.keep_doubtful(id, job.input, doubt);
        if let Err(error) = self.save_workspace() {
            self.note = Some(format!("Queue changes are only in this window. {error}"));
        }
        self.look_again(Some(id));
        self.refresh();
    }

    pub(super) fn keep_doubtful(&mut self, id: i64, mut input: Submission, doubt: Doubt) {
        input.doubt = Some(doubt);
        input.delivery = Some(nowhere());
        input.awaiting = None;
        if let Some(pane) = self.home_or_new(id) {
            pane.queue.restore(input);
        } else {
            self.note = Some("Your message may have arrived. Look at the thread there.".into());
        }
    }

    /// Drops messages that did arrive after all.
    pub(super) fn found_there(&mut self, id: i64, tags: &[crate::outbox::Tag]) {
        let gone = self.home_mut(id).is_some_and(|p| p.queue.found(tags));
        if gone && let Err(error) = self.save_workspace() {
            self.note = Some(format!("Queue changes are only in this window. {error}"));
        }
    }

    /// Where a message may have gone, in words for its bubble, and why nobody
    /// knows, for who asks.
    pub fn doubt_words(&self, thread: i64, doubt: &Doubt) -> (String, String) {
        let at = self.origin(thread);
        let name = at.map_or("the other computer", |at| self.computer_name(&at.device));
        (format!("It may have arrived on {name}."), doubt.why.clone())
    }

    /// The turn of a message that arrived there is over. The message is in the
    /// conversation, so it does not come back whatever happened since.
    pub fn answered(&mut self, id: i64, job: &crate::Job, error: Option<String>) {
        self.turn_ended(id, error.is_none() && !job.stopping());
        if !job.stopping() && !job.left() {
            self.post_turn(id, error.as_deref());
            self.note = error.or(self.note.take());
        }
        self.look_again(Some(id));
        self.refresh();
    }

    /// Gives messages that just left a moment to arrive before the window is
    /// gone. What did not leave goes back to where it was written.
    pub fn settle_post(&mut self) {
        let sent = |id: &i64, job: &crate::Job| {
            !job.input.listens && self.data.copies.threads.contains_key(id)
        };
        let sent: Vec<i64> = self
            .jobs
            .iter()
            .filter(|(id, job)| sent(id, job))
            .map(|(id, _)| *id)
            .collect();
        let start = Instant::now();
        let open = |s: &Self| {
            sent.iter().filter_map(|id| s.jobs.get(id)).any(|job| {
                let stand = job.input.way.stand();
                job.gate.is_none()
                    && !job.handle.is_finished()
                    && matches!(stand, Stand::Waiting | Stand::Sending)
            })
        };
        while open(self) && start.elapsed() < PARTING {
            std::thread::sleep(Duration::from_millis(20));
        }
        let mut kept = false;
        for id in sent {
            kept |= self.part_with(id);
        }
        if kept && let Err(error) = self.save_workspace() {
            self.note = Some(format!("Could not save desktop session. {error}"));
        }
    }

    /// True when the message has to be saved with the window.
    fn part_with(&mut self, id: i64) -> bool {
        let Some(way) = self.jobs.get(&id).map(|job| job.input.way.clone()) else {
            return false;
        };
        if way.stand() == Stand::Arrived {
            return false;
        }
        if way.hold() {
            self.take_back(id);
            return true;
        }
        let Some(job) = self.jobs.remove(&id) else {
            return false;
        };
        job.leave();
        let newest = self.store.as_ref().and_then(|s| s.copied_to(id).ok());
        let doubt = Doubt {
            after: newest.flatten().unwrap_or_default(),
            why: "The window was closed before it answered.".into(),
        };
        self.keep_doubtful(id, job.input, doubt);
        true
    }
}
