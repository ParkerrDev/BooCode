//! Turns that another process runs in a thread that is open here, such as the
//! desktop app. They are watched through the store and never touched, and the
//! queue here waits for them. The core lets one process at a time run a
//! thread: a second one is refused before its message is saved.
use super::{
    App,
    desk::{Slot, state_of},
    live::{Live, Runs},
    page::{self, Leaf},
};
use crate::model::{Entry, Pane};
use omarchycode::Store;
use std::time::{Duration, Instant};

/// The words are saved about this often.
const LOOK: Duration = Duration::from_millis(500);
/// After this long without a word it may have died with its process.
const SILENT: Duration = Duration::from_secs(15);

impl App {
    /// Notices that a turn began or ended elsewhere.
    pub fn follow(&mut self, slot: &mut Slot, leaf: &Leaf) {
        if slot.origin.is_some() || slot.live.as_ref().is_some_and(Live::here) {
            return;
        }
        let running = leaf.turn.running() && leaf.turn.turn.is_some();
        let same = slot.live.as_ref().is_some_and(|l| l.turn == leaf.turn.turn);
        if slot.live.is_some() && !(running && same) {
            slot.live = None;
            slot.outbox.finished(leaf.thread.status == "idle");
            self.bell = true;
            let id = slot.id();
            if self.active_id().is_ok_and(|open| open == id) {
                self.seen(id);
            }
            self.loader.beside(id);
        }
        if running && !same {
            let mut live = Live::new(Runs::Outside).since(self.age(slot.id()));
            live.turn.clone_from(&leaf.turn.turn);
            live.stopping = leaf.turn.stopping;
            look(&self.store, slot.id(), &mut live, true);
            slot.live = Some(live);
            self.looked = Some(Instant::now());
        }
    }

    /// Seconds a turn has run, as the list knows it.
    fn age(&self, id: i64) -> u64 {
        let at = self.board.cards.iter().position(|c| c.id == id);
        match at.and_then(|at| self.board.times.get(at)) {
            Some(super::clock::When::Working(at)) => {
                let passed = super::clock::unix().saturating_sub(*at);
                u64::try_from(passed).unwrap_or_default()
            }
            _ => 0,
        }
    }

    /// A conversation can arrive before the list that knows when its turn
    /// began, so its clock is set again once the list is here.
    pub fn date(&mut self) {
        let outside = |s: &Slot| s.live.as_ref().is_some_and(Live::outside);
        let all = self.all().filter(|(s, _)| outside(s));
        let ages: Vec<(i64, u64)> = all.map(|(s, _)| (s.id(), self.age(s.id()))).collect();
        let parked = self.parked.iter_mut();
        for (slot, pane) in parked
            .map(|(s, p)| (s, p))
            .chain(self.slots.iter_mut().zip(&mut self.view.screen.panes))
        {
            let age = ages.iter().find(|(id, _)| *id == slot.id());
            if let Some(((_, age), live)) = age.zip(slot.live.as_mut())
                && live.began.elapsed() < Duration::from_secs(*age)
            {
                live.date(*age);
                pane.started = Some(live.began);
            }
        }
    }

    pub fn look_wait(&self) -> Duration {
        let outside = self
            .all()
            .any(|(s, _)| s.live.as_ref().is_some_and(Live::outside));
        if !outside {
            return Duration::MAX;
        }
        let passed = self.looked.map_or(LOOK, |at| at.elapsed());
        LOOK.saturating_sub(passed)
    }

    /// Reads how far the turns of other processes are.
    pub fn look_outside(&mut self) -> bool {
        if !self.look_wait().is_zero() {
            return false;
        }
        self.looked = Some(Instant::now());
        let mut changed = false;
        let mut silent = false;
        let shown = self.slots.iter_mut();
        for slot in shown.chain(self.parked.iter_mut().map(|(slot, _)| slot)) {
            let id = slot.id();
            let Some(live) = slot.live.as_mut().filter(|l| l.outside()) else {
                continue;
            };
            let asked = live.ask.as_ref().map(|a| a.ticket.clone());
            let (moved, ended) = look(&self.store, id, live, false);
            self.bell |= live.ask.is_some() && live.ask.as_ref().map(|a| a.ticket.clone()) != asked;
            changed |= moved;
            if ended {
                self.loader.leaf(id, slot.pages);
            }
            if live.heard.elapsed() > SILENT {
                live.heard = Instant::now();
                silent = true;
            }
        }
        if silent {
            // Opening the store again frees threads whose process is gone.
            let dir = self.store.directory().to_owned();
            std::thread::spawn(move || drop(Store::at(dir)));
        }
        changed
    }
}

/// Whether something changed, and whether the turn is over.
fn look(store: &Store, id: i64, live: &mut Live, first: bool) -> (bool, bool) {
    let Some(turn) = live.turn.clone() else {
        return (false, true);
    };
    let now = store.inspect(id).ok();
    let now = now.filter(|n| n.running() && n.turn.as_ref() == Some(&turn));
    let Some(now) = now else {
        return (false, true);
    };
    let ask = store.permission(id).ok().flatten();
    let ticket = |a: &Option<omarchycode::Permission>| a.as_ref().map(|a| a.ticket.clone());
    let mut changed = ticket(&ask) != ticket(&live.ask) || now.stopping != live.stopping;
    live.ask = ask;
    live.stopping = now.stopping;
    let tail = store.tail(id, &turn);
    // The calls are saved less often than the words.
    let more = tail.as_ref().is_some_and(|t| t.tools > 0) || first;
    let calls = more.then(|| store.running_tools(id).ok().flatten());
    let calls = calls.flatten().map(|(_, calls)| calls);
    changed |= live.look(tail.as_ref(), calls);
    if changed {
        live.heard = Instant::now();
    }
    (changed, false)
}

/// Puts what a turn says under the conversation.
pub fn show(slot: &Slot, pane: &mut Pane) {
    let at = slot.base.min(pane.entries.len());
    let old = pane.entries.split_off(at);
    let mut new = slot.live.as_ref().map_or_else(Vec::new, Live::entries);
    page::keep_open(&old, &mut new);
    if let Some(report) = &slot.report {
        new.push(Entry::Reply {
            id: i64::MIN,
            body: report.clone(),
        });
    }
    pane.entries.append(&mut new);
    pane.started = slot.live.as_ref().map(|l| l.began);
    let ask = slot.live.as_ref().and_then(Live::asks);
    let same = |a: &crate::model::Ask, b: &crate::model::Ask| a.ticket == b.ticket;
    let kept = pane.ask.as_ref().zip(ask.as_ref());
    if !kept.is_some_and(|(a, b)| same(a, b)) {
        pane.ask = ask;
    }
    pane.card.state = state_of(slot, pane.card.state);
}
