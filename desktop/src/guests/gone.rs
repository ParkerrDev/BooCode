//! Taking copies off this computer. The threads stay where they are.
use crate::{Pane, Studio};
use omarchycode::{Store, away::Copies};
use omarchycode_remote::Stand;

const UNSENT: &str = "Send or clear what you wrote there first.";

impl Studio {
    /// Copies of one computer's threads.
    pub fn copies_from(&self, device: &str) -> Vec<i64> {
        let all = self.data.copies.threads.iter();
        all.filter(|(_, at)| at.device == device)
            .map(|(id, _)| *id)
            .collect()
    }

    /// Why these cannot go now: something in them is not sent yet.
    pub fn copies_in_use(&self, ids: &[i64]) -> Option<&'static str> {
        let on_its_way = |id: &i64| {
            self.jobs.get(id).is_some_and(|job| {
                let stand = job.input.way.stand();
                !job.input.listens && matches!(stand, Stand::Waiting | Stand::Sending)
            })
        };
        let written = |id: &i64| self.home(*id).is_some_and(Pane::has_draft);
        ids.iter()
            .any(|id| on_its_way(id) || written(id))
            .then_some(UNSENT)
    }

    pub(super) fn remove_guest(&mut self, id: i64) {
        self.close_menus();
        self.references.menu = None;
        if let Some(why) = self.copies_in_use(&[id]) {
            self.note = Some(why.into());
            return;
        }
        self.errand(true, move |store| {
            let done = removed(store, |s| s.remove_copy(id));
            Box::new(move |s, _| match done {
                Ok(copies) => s.copies_gone(&[id], copies),
                Err(error) => s.note = Some(error),
            })
        });
    }

    /// Leaves what was removed and stops following it.
    pub fn copies_gone(&mut self, ids: &[i64], copies: Copies) {
        for id in ids {
            if let Some(job) = self.jobs.remove(id) {
                job.leave();
            }
            self.leave_deleted(*id);
        }
        self.data.overview.threads.retain(|t| !ids.contains(&t.id));
        self.data.copies = copies;
        self.track_threads();
        self.persist();
        self.refresh();
        if let Err(error) = self.save_workspace() {
            self.note = Some(format!("Could not save desktop session. {error}"));
        }
    }

    /// Stops following computers that are no longer paired. The agents there
    /// work on.
    pub(super) fn leave_unpaired(&self) {
        for (id, job) in &self.jobs {
            if let Some(at) = self.origin(*id)
                && self.devices.computers.get(&at.device).is_none()
            {
                job.leave();
            }
        }
    }
}

/// Removes and says what is left.
pub fn removed<T>(
    store: &Store,
    work: impl FnOnce(&Store) -> omarchycode::Result<T>,
) -> Result<Copies, String> {
    work(store)
        .and_then(|_| store.copies())
        .map_err(|e| e.to_string())
}
