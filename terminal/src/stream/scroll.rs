//! Where the view stands. It is kept as the row at the top, not as a distance
//! from the end, so nothing moves while text arrives below, and only what is
//! passed on the way has to be laid out.
use super::cache::{Anchor, Cache};
use crate::model::Pane;

/// A step further than this goes to the first message.
const FAR: usize = 1_000_000;

impl Cache {
    fn height(&self, slot: usize) -> usize {
        self.slots.get(slot).map_or(0, super::cache::Slot::height)
    }

    /// Finds the first row to draw and returns how many rows are below the
    /// view.
    pub(super) fn place(&mut self, pane: &Pane, high: usize) -> usize {
        self.high = high.max(1);
        let held = std::mem::take(&mut self.held);
        if pane.back == 0 && !held {
            self.top = None;
        } else {
            let from = self.top.unwrap_or(self.was);
            let top = if pane.back > self.given {
                self.up(pane, from, pane.back.saturating_sub(self.given))
            } else {
                self.down(pane, from, self.given.saturating_sub(pane.back))
            };
            self.top = Some(top);
        }
        let end = self.end(pane);
        if self.top.is_some_and(|top| self.past(pane, top)) {
            self.top = None;
        }
        self.was = self.top.unwrap_or(end);
        if self.top.is_none() {
            self.fresh = false;
        }
        self.given = self.top.map_or(0, |top| self.below(top));
        self.given
    }

    /// The first row when the newest is at the bottom.
    fn end(&mut self, pane: &Pane) -> Anchor {
        let mut left = self.high;
        for slot in (0..self.slots.len()).rev() {
            self.ready(pane, slot);
            let height = self.height(slot);
            if height >= left {
                let row = height.saturating_sub(left);
                return Anchor { slot, row };
            }
            left = left.saturating_sub(height);
        }
        Anchor::default()
    }

    /// Whether everything from here on fits in the view.
    fn past(&mut self, pane: &Pane, top: Anchor) -> bool {
        self.ready(pane, top.slot);
        let mut found = self.height(top.slot).saturating_sub(top.row);
        for slot in top.slot.saturating_add(1)..self.slots.len() {
            if found > self.high {
                return false;
            }
            self.ready(pane, slot);
            found = found.saturating_add(self.height(slot));
        }
        found <= self.high
    }

    fn below(&self, top: Anchor) -> usize {
        let slots = self.slots.iter().skip(top.slot);
        let all = slots.fold(0_usize, |sum, s| sum.saturating_add(s.height()));
        let seen = top.row.saturating_add(self.high);
        all.saturating_sub(seen).max(1)
    }

    pub(super) fn up(&mut self, pane: &Pane, from: Anchor, rows: usize) -> Anchor {
        if rows >= FAR {
            return Anchor::default();
        }
        let (mut at, mut left) = (from, rows);
        self.ready(pane, at.slot);
        at.row = at.row.min(self.height(at.slot).saturating_sub(1));
        while left > at.row {
            left = left.saturating_sub(at.row);
            let Some(slot) = at.slot.checked_sub(1) else {
                return Anchor::default();
            };
            self.ready(pane, slot);
            let row = self.height(slot);
            at = Anchor { slot, row };
        }
        at.row = at.row.saturating_sub(left);
        at
    }

    pub(super) fn down(&mut self, pane: &Pane, from: Anchor, rows: usize) -> Anchor {
        let (mut at, mut left) = (from, rows);
        while at.slot < self.slots.len() {
            self.ready(pane, at.slot);
            let rest = self.height(at.slot).saturating_sub(at.row).max(1);
            if left < rest {
                at.row = at.row.saturating_add(left);
                return at;
            }
            left = left.saturating_sub(rest);
            at = Anchor {
                slot: at.slot.saturating_add(1),
                row: 0,
            };
        }
        at.slot = self.slots.len().saturating_sub(1);
        at
    }
}
