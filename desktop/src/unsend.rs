//! A message goes out the moment it is sent. The window is saved first, so
//! nothing typed is lost if the send stops halfway.

use crate::{Change, Job, Studio};
use rune::Tx;

pub enum Stage {
    Preparing,
    Cancelled,
}

impl Job {
    /// Lets the waiting worker reach the provider.
    pub fn dispatch(&mut self) -> bool {
        self.gate
            .take()
            .is_some_and(|gate| gate.try_send(()).is_ok())
    }
}

impl Studio {
    /// Saves the window, then lets the message go to the provider.
    pub fn dispatch(&mut self, id: i64) {
        if let Err(error) = self.save_workspace() {
            self.take_back(id);
            self.note = Some(format!("Not sent. Could not save the draft. {error}"));
            return;
        }
        if self.jobs.get_mut(&id).is_some_and(|job| !job.dispatch()) {
            self.take_back(id);
            self.note = Some("Not sent. Your message is back in the draft.".into());
            if let Err(error) = self.save_workspace() {
                self.note = Some(format!(
                    "Not sent. The draft is only in this window. {error}"
                ));
            }
        }
    }

    /// Puts an unsent message back where the person wrote it.
    pub fn take_back(&mut self, id: i64) {
        let workspace = self.data.workspace;
        // Dropping the job ends its worker without opening the provider.
        let Some(job) = self.jobs.remove(&id) else {
            return;
        };
        if let Some(pane) = self.home_or_new(id) {
            if pane.composing() || job.input.delivery.is_some() {
                pane.queue.restore(job.input);
            } else {
                pane.queue.pause();
                pane.recover_input(job.input, workspace);
            }
        }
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
            self.note = Some("Not sent. Nothing reached the provider.".into());
            return true;
        }
        // A long prompt gets small first. Another Escape stops the agent.
        self.shrink_first(tx) || self.escape_send(tx)
    }

    pub fn escape_send(&mut self, tx: &mut Tx) -> bool {
        let Some(id) = self.active.target.thread else {
            return false;
        };
        if self.withdraw_last(id, tx) {
            return true;
        }
        let Some(job) = self.jobs.get(&id) else {
            return false;
        };
        if !self.active.composing() {
            job.stop();
        }
        true
    }
}
