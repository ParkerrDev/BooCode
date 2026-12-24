//! The line of waiting messages, on its way to the terminal app and back.
use super::{Queue, WITH_RECOVERY};
use crate::worker::Submission;
use omarchycode::seat::Waiting;

impl Queue {
    /// The line as the terminal app keeps it, and whether it goes on by itself.
    pub fn waiting(&self) -> (Vec<Waiting>, bool) {
        (self.items.iter().map(Waiting::from).collect(), self.running)
    }

    /// The first message goes out over the running turn at any moment.
    pub fn leaving(&self) -> bool {
        self.urgent || self.items.iter().any(|item| item.awaiting.is_some())
    }

    /// Stops the line for a while, and lets it go on as it was.
    pub fn set_running(&mut self, running: bool) {
        self.running = running && !self.items.is_empty();
    }

    /// Whether these fit behind what waits here already.
    pub fn fits(&self, more: &[Waiting]) -> bool {
        let new = more.iter().filter(|item| !self.has(item)).count();
        self.items.len().saturating_add(new) <= WITH_RECOVERY
    }

    fn has(&self, item: &Waiting) -> bool {
        self.items.iter().any(|own| Waiting::from(own) == *item)
    }

    /// Takes back what a terminal left. A message that is here stays one.
    pub fn rejoin(&mut self, items: Vec<Waiting>, running: bool) {
        let alone = self.items.is_empty();
        for item in items.into_iter().take(WITH_RECOVERY) {
            if !self.has(&item) {
                self.items.push_back(Submission::from(item));
            }
        }
        if alone {
            self.set_running(running);
        }
    }
}
