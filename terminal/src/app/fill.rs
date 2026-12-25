//! Puts what was read from the store on the screen.
use super::{App, board::number, clock, clock::When, desk::state_of, load::Beside};
use crate::model::{Aside, Card, State, TaskState};
use omarchycode::tasks;
use std::collections::BTreeMap;

impl App {
    pub fn fill_board(&mut self) {
        self.view.screen.rail.meters.clone_from(&self.board.meters);
        if self.view.usage.days > 0 {
            // What was used is counted when the page opens. What is left is
            // always the newest.
            self.view.usage.meters.clone_from(&self.board.meters);
            self.view.usage.notes.clone_from(&self.board.notes);
        }
        self.fill_cards();
        self.fill_palette();
    }

    /// The list, with what this window knows better than the store.
    pub fn fill_cards(&mut self) {
        let all = self.all().map(|(slot, pane)| {
            let state = slot.live.is_some().then(|| state_of(slot, State::Working));
            let began = pane.started.map(|at| at.elapsed().as_secs());
            (slot.id(), (state, began))
        });
        let known: BTreeMap<i64, (Option<State>, Option<u64>)> = all.collect();
        let mut cards = self.board.cards.clone();
        for card in &mut cards {
            if let Some((Some(state), _)) = known.get(&card.id) {
                card.state = *state;
            }
        }
        let rail = &mut self.view.screen.rail;
        let at = rail.cards.get(rail.at).map(|c| c.id);
        let found = at.and_then(|id| cards.iter().position(|c| c.id == id));
        rail.at = found.unwrap_or(rail.at).min(cards.len().saturating_sub(1));
        rail.cards = cards;
        let own = self.board.projects.iter();
        let own = own.filter(|p| !self.board.loose.contains(&p.id));
        rail.projects = own.map(|p| (p.id, p.name.clone())).collect();
        self.fill_panes();
        self.fill_aside();
    }

    fn fill_panes(&mut self) {
        let board = &self.board;
        let here = &self.view.screen.rail.computer;
        for (slot, pane) in self.slots.iter().zip(&mut self.view.screen.panes) {
            let id = slot.id();
            let mut all = board.cards.iter().chain(&board.threads);
            let known = all.find(|c| c.id == id).cloned();
            let mut card = known.unwrap_or_else(|| Card {
                id,
                project: pane.card.project.clone(),
                agent: pane.card.agent.clone(),
                branch: pane.card.branch.clone(),
                computer: pane.card.computer.clone(),
                ..Card::default()
            });
            card.title.clone_from(&slot.thread.title);
            card.state = state_of(slot, stored(slot.thread.status.as_str(), card.state));
            pane.card = card;
            pane.here.clone_from(here);
        }
    }

    fn fill_aside(&mut self) {
        let Ok(id) = self.active_id() else { return };
        let list = self.board.tasks.get(&id);
        let tasks = list.into_iter().flatten().map(|task| {
            let state = match task.state {
                tasks::State::Doing => TaskState::Running,
                tasks::State::Done => TaskState::Done,
                tasks::State::Todo | tasks::State::Waiting => TaskState::Waiting,
            };
            (task.title.clone(), state)
        });
        let agents = self.board.threads.iter().filter(|c| c.parent == Some(id));
        let aside = &mut self.view.screen.aside;
        aside.tasks = tasks.collect();
        aside.agents = agents.cloned().collect();
        let slot = self.slots.get(self.view.screen.active);
        let folder = slot.and_then(|s| {
            let own = s.thread.folder.clone();
            let mut projects = self.board.projects.iter();
            own.or_else(|| {
                let project = projects.find(|p| p.id == s.thread.project)?;
                project.roots.first().cloned()
            })
        });
        aside.folder = folder.unwrap_or_default();
        let pane = self.view.screen.panes.get(self.view.screen.active);
        aside.branch = pane.and_then(|p| p.card.branch.clone());
    }

    /// Nothing of the thread before this one stays in the panel.
    pub fn clear_aside(&mut self) {
        let old = std::mem::take(&mut self.view.screen.aside);
        self.view.screen.aside = Aside {
            closed: old.closed,
            ..Aside::default()
        };
    }

    pub fn fill_beside(&mut self, found: Beside) {
        let pull = found.links.iter().find(|l| l.url.contains("/pull/"));
        let aside = &mut self.view.screen.aside;
        aside.pull = pull.and_then(|l| Some((number(&l.url)?, l.title.clone())));
        aside.pull_link = pull.map(|l| l.url.clone());
        aside.pull_state = pull.and_then(|l| l.status.clone()).unwrap_or_default();
        aside.changed.clone_from(&found.files);
        if self.versions.open.is_none() {
            let title = self.slots.get(self.view.screen.active);
            let changes = &mut self.view.changes;
            changes.title = title.map_or_else(String::new, |s| s.thread.title.clone());
            changes.files = found.files;
            changes.diff = found.diff;
        }
    }

    /// Writes the times of the cards again: all of them, or only of the
    /// turns that run.
    pub fn say_times(&mut self, running: bool) {
        let now = clock::unix();
        let words = |when: &When| match when {
            When::Working(_) => Some(when.words(now)),
            _ => (!running).then(|| when.words(now)),
        };
        let times = self.board.times.iter();
        for (card, when) in self.board.cards.iter_mut().zip(times) {
            if let Some(words) = words(when) {
                card.time = words;
            }
        }
        let known: BTreeMap<i64, &String> =
            self.board.cards.iter().map(|c| (c.id, &c.time)).collect();
        let screen = &mut self.view.screen;
        let panes = screen.panes.iter_mut().map(|p| &mut p.card);
        for card in screen.rail.cards.iter_mut().chain(panes) {
            if let Some(time) = known.get(&card.id)
                && card.time != **time
            {
                card.time.clone_from(time);
            }
        }
    }
}

/// The thread itself was read after the list.
fn stored(status: &str, listed: State) -> State {
    match (status, listed) {
        ("failed", _) => State::Failed,
        ("running", State::Waiting) => State::Waiting,
        ("running", _) => State::Working,
        // The person has it in front of them, so it is not unread.
        (_, State::Working | State::Waiting | State::Failed | State::Fresh) => State::Idle,
        (_, listed) => listed,
    }
}
