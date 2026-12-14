use super::{Desk, Exit, grid, picker};
use anyhow::{Context, Result, ensure};
use std::{
    sync::atomic::Ordering,
    time::{Duration, Instant},
};

pub(super) struct Hold {
    until: Instant,
    target: omarchycode::DeliveryTarget,
}

impl Desk {
    pub(super) fn next_wake(&self) -> Option<Duration> {
        let now = Instant::now();
        self.panes
            .iter()
            .take(grid::MAX_PANES)
            .filter_map(|pane| {
                pane.hold
                    .as_ref()
                    .map(|hold| hold.until)
                    .or(pane.outbox.deadline())
            })
            .map(|deadline| deadline.saturating_duration_since(now))
            .chain(self.picker.as_ref().and_then(picker::Picker::wait))
            .chain(self.draft_save.wait())
            .min()
    }

    pub(super) fn release_due(&mut self) {
        if self.exit != Exit::Open {
            return;
        }
        let now = Instant::now();
        self.release_queue(now);
        for index in 0..self.panes.len().min(grid::MAX_PANES) {
            let hold = self.panes.get(index).and_then(|pane| pane.hold.as_ref());
            if hold.is_some_and(|pending| pending.until <= now)
                && let Err(error) = self.dispatch_draft(index)
            {
                self.notice = error.to_string();
            }
        }
    }

    pub(super) fn escape_turn(&mut self) {
        let Some(pane) = self.panes.get_mut(self.active) else {
            return;
        };
        if pane.hold.take().is_some() {
            self.notice = " Send undone. Draft restored.".into();
        } else if pane.draft.is_empty()
            && pane.files.is_empty()
            && let Some(token) = &pane.cancel
        {
            token.store(true, Ordering::Release);
        }
    }
}

impl Desk {
    pub(super) fn submit_draft(&mut self) -> Result<()> {
        let pane = self.panes.get_mut(self.active).context("Select a pane")?;
        ensure!(
            pane.draft.len() <= omarchycode::MAX_PROMPT_BYTES,
            "Shorten the recovered draft to 128 KiB before sending"
        );
        omarchycode::validate_body(&pane.draft)?;
        let local = omarchycode::local_prompt(&pane.draft);
        ensure!(
            !local || pane.files.is_empty(),
            "Clear attachments with Ctrl+C first"
        );
        pane.history.latest(&self.store, pane.id)?;
        if local {
            let input = pane.take_draft();
            pane.send_input(self.store.clone(), self.tx.clone(), input);
            return Ok(());
        }
        if pane.hold.is_some() {
            return self.dispatch_draft(self.active);
        }
        let target = self.store.delivery_target(pane.id, &pane.provider)?;
        // The persisted draft carries no deadline or permission to send.
        self.save()
            .context("Send canceled. Could not save the draft.")?;
        let pane = self.panes.get_mut(self.active).context("Select a pane")?;
        pane.hold = Some(Hold {
            until: Instant::now()
                .checked_add(omarchycode::SEND_GRACE)
                .context("Send deadline unavailable")?,
            target,
        });
        Ok(())
    }

    fn dispatch_draft(&mut self, index: usize) -> Result<()> {
        let pane = self.panes.get_mut(index).context("Missing pane")?;
        let hold = pane.hold.take().context("The countdown ended")?;
        let mut input = pane.take_draft();
        input.target = Some(hold.target);
        let saved = self.save();
        let pane = self.panes.get_mut(index).context("Missing pane")?;
        if let Err(error) = saved {
            pane.recover(input);
            return Err(error.context("Send canceled. Could not update the session."));
        }
        pane.send_input(self.store.clone(), self.tx.clone(), input);
        Ok(())
    }
}
