//! Auto: the model follows the prompt. What can take it, at what price and
//! with how much usage left is the ladder's to know.
use crate::{Action, Change, Pane, Studio, controls::LABEL, settings::switch, worker::Submission};
use omarchycode::{
    auto::{Weight, goes_on, weigh},
    interface::Preset,
};
use rune::{El, Tx, el, row, text};
use std::time::{Duration, Instant};

/// Usage moves slowly. The stops are worked out again after this.
const FRESH: Duration = Duration::from_secs(20);

#[derive(Default)]
pub struct State {
    stops: Vec<Preset>,
    /// The thread and account the stops are for, and when they were read.
    read: Option<(Option<i64>, String, Instant)>,
}

#[cfg(test)]
impl State {
    pub fn set_stops(&mut self, stops: Vec<Preset>) {
        self.stops = stops;
    }
}

impl Studio {
    pub fn toggle_auto(&mut self, tx: &mut Tx) {
        self.prefs.auto = !self.prefs.auto;
        self.auto = State::default();
        self.change_interface();
        self.poll_auto(tx);
    }

    /// A model picked by hand counts, so the next prompt goes to it.
    pub(crate) fn leave_auto(&mut self) {
        if self.prefs.auto {
            self.prefs.auto = false;
            self.change_interface();
        }
    }

    /// Keeps the stops for the open thread at hand.
    pub(crate) fn poll_auto(&mut self, tx: &mut Tx) -> bool {
        if !self.prefs.auto {
            return false;
        }
        let pane = &self.active;
        let fresh = self.auto.read.as_ref().is_some_and(|(id, account, at)| {
            *id == pane.target.thread && *account == pane.provider && at.elapsed() < FRESH
        });
        if fresh {
            return false;
        }
        let now = (pane.target.thread, pane.provider.clone(), Instant::now());
        self.load_scores();
        if self.selector.available.is_empty() && !self.selector.loading() {
            self.read_catalog();
        }
        let stops = self.suggested_presets();
        let changed = stops != self.auto.stops;
        self.auto = State {
            stops,
            read: Some(now),
        };
        tx.wake_after(FRESH);
        changed
    }

    /// The stop a pane's draft would go to. None leaves the model as it is.
    pub(crate) fn auto_pick(&self, pane: &Pane) -> Option<(Weight, &Preset)> {
        let prompt = pane.draft.text.trim();
        let answers = pane.target.thread.is_some() && goes_on(prompt);
        if !self.prefs.auto
            || pane.number != self.active.number
            || prompt.is_empty()
            || answers
            || pane.organizing()
            || !pane.queue.is_empty()
            || self
                .jobs
                .contains_key(&pane.target.thread.unwrap_or_default())
        {
            return None;
        }
        let weight = weigh(prompt, pane.files.len());
        let stops = &self.auto.stops;
        let stop = stops.get(weight.stop(stops.len())?)?;
        self.can_pick(&stop.provider).then_some((weight, stop))
    }

    /// The send on the model Auto chose, unless that is the one it has.
    pub(crate) fn auto_change(&self, input: &Submission) -> Option<Change> {
        if input.local() || input.organizer {
            return None;
        }
        let pane: &Pane = &self.active;
        let (_, stop) = self.auto_pick(pane)?;
        let (model, effort) = self.effective_selection(pane);
        let same = stop.provider == pane.provider
            && model == Some(stop.model.as_str())
            && effort == stop.effort.as_deref();
        (!same).then(|| Change::Auto(pane.target, Box::new(stop.clone()), input.clone()))
    }

    pub(crate) fn auto_switch(&self, key: &'static str) -> El {
        let c = self.data.colors;
        let on = self.prefs.auto;
        let label = if on { "Auto, on" } else { "Auto, off" };
        crate::controls::button(key, label, c, Action::Auto)
            .role("switch")
            .help("Picks a model for each prompt")
            .gap(7.)
            .child(text("Auto").font(LABEL).color(c.text))
            .child(switch(c, on))
    }

    /// Says in the composer that the model there is only for this prompt.
    pub(crate) fn auto_mark(&self, pane: &Pane) -> Option<El> {
        if !self.prefs.auto || pane.number != self.active.number {
            return None;
        }
        let c = self.data.colors;
        let why = self.auto_pick(pane).map_or("Auto", |(w, _)| w.label());
        Some(
            row()
                .h(18.)
                .px(5.)
                .center()
                .radius(c.soft(5.))
                .fill(c.tint)
                .help(why)
                .child(text("Auto").font(crate::controls::CAPTION).color(c.signal))
                .child(el()),
        )
    }
}
