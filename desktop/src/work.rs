mod rows;
mod view;

use crate::{Studio, worker::Event};
use omarchycode::{Output, Tool, ToolState};
use rune::Tx;
use std::{
    collections::{BTreeMap, VecDeque},
    time::{Duration, Instant},
};

pub enum Update {
    Start(String),
    Text(String),
    Progress(String),
    Tool(Tool),
}

fn label(raw: &str) -> String {
    raw.chars()
        .take(256)
        .map(|ch| if ch.is_control() { ' ' } else { ch })
        .collect::<String>()
        .trim()
        .to_owned()
}

impl Update {
    pub fn event(id: i64, output: Output<'_>) -> Option<Event> {
        let update = match output {
            Output::Text(text) | Output::Preview(text) => Self::Text(text.into()),
            Output::Progress(text) => Self::Progress(label(text)),
            Output::Tool(tool) => Self::Tool(tool.clone()),
            Output::Permission(p) => return Some(Event::Permission(id, p.cloned())),
            Output::Confirmed(_) | Output::Context(_) => return None,
        };
        Some(Event::Stream(id, update))
    }
}

pub struct Live {
    pub turn: Option<String>,
    pub reply: String,
    pub tools: VecDeque<Tool>,
    recent: Option<String>,
    total: usize,
    issues: u32,
    started: Instant,
    seconds: u64,
}

impl Live {
    pub fn new() -> Self {
        Self {
            turn: None,
            reply: String::new(),
            tools: VecDeque::new(),
            recent: None,
            total: 0,
            issues: 0,
            started: Instant::now(),
            seconds: 0,
        }
    }

    fn apply(&mut self, update: Update) -> bool {
        match update {
            Update::Start(turn) => self.turn = Some(turn),
            Update::Text(text) => {
                let remaining = omarchycode::MAX_REPLY_BYTES.saturating_sub(self.reply.len());
                let end = text.floor_char_boundary(remaining.min(text.len()));
                if let Some(delta) = text.get(..end).filter(|d| !d.is_empty()) {
                    self.reply.push_str(delta);
                    self.recent = None;
                    return true;
                }
            }
            Update::Progress(note) => self.recent = Some(note),
            Update::Tool(tool) => {
                self.recent = None;
                self.issues = self.issues.saturating_add(u32::from(tool.state.problem()));
                let n = usize::try_from(tool.number).unwrap_or(usize::MAX);
                if n > self.total {
                    self.total = n;
                    if self.tools.len() >= 64 {
                        self.tools.pop_front();
                    }
                    self.tools.push_back(tool);
                } else if let Some(row) = self.tools.iter_mut().find(|t| t.number == tool.number) {
                    *row = tool;
                }
            }
        }
        false
    }

    fn tick(&mut self, tx: &mut Tx) -> bool {
        let elapsed = self.started.elapsed();
        let seconds = elapsed.as_secs();
        let next = Duration::from_secs(seconds.saturating_add(1));
        tx.wake_after(next.saturating_sub(elapsed));
        std::mem::replace(&mut self.seconds, seconds) != seconds
    }
}

#[derive(Default)]
pub struct State {
    expanded: BTreeMap<i64, Option<Details>>,
    follow: BTreeMap<i64, String>,
}

pub type Details = Result<Vec<Tool>, String>;

impl Studio {
    pub fn stream_update(&mut self, id: i64, update: Update) {
        if let Update::Start(turn) = &update {
            self.follow_started(id, turn);
        }
        let Some(job) = self.jobs.get_mut(&id) else {
            return;
        };
        let starting = matches!(update, Update::Start(_));
        if job.live.apply(update) {
            self.find.update_live(id);
        }
        if starting {
            self.refresh();
        }
    }

    pub fn tick_work(&mut self, tx: &mut Tx) -> bool {
        if self.jobs.is_empty() || self.panel.is_some() {
            return false;
        }
        let mut changed = false;
        for (&id, job) in self.jobs.iter_mut().take(16) {
            if self
                .data
                .histories
                .get(&id)
                .is_some_and(|page| page.before.is_none())
            {
                changed |= job.live.tick(tx);
            }
        }
        changed
    }

    pub fn follow_work(&mut self, id: i64) {
        if let Some(turn) = self
            .jobs
            .get(&id)
            .filter(|job| job.expanded)
            .and_then(|job| job.live.turn.as_ref())
        {
            self.work.follow.insert(id, turn.clone());
        }
    }

    pub fn restore_work(&mut self) {
        for (thread, turn) in std::mem::take(&mut self.work.follow).into_iter().take(16) {
            if let Some(reply) = self.data.histories.get(&thread).and_then(|h| {
                h.messages
                    .iter()
                    .find(|m| m.work.as_ref().is_some_and(|w| w.turn == turn))
            }) && !self.work.expanded.contains_key(&reply.id)
            {
                self.toggle_work(thread, Some(reply.id));
            }
        }
    }

    pub fn toggle_work(&mut self, thread: i64, reply: Option<i64>) {
        let Some(id) = reply else {
            if let Some(job) = self.jobs.get_mut(&thread) {
                job.expanded = !job.expanded;
            }
            return;
        };
        if self.work.expanded.remove(&id).is_some() {
            return;
        }
        let Some(work) = self
            .data
            .histories
            .get(&thread)
            .and_then(|page| page.messages.iter().find(|m| m.id == id))
            .and_then(|m| m.work.as_ref())
        else {
            return;
        };
        if self.work.expanded.len() >= 64 {
            self.work.expanded.pop_first();
        }
        let turn = work.turn.clone();
        let Some(worker) = &self.worker else { return };
        match worker.task(move |store| {
            Event::Tools(
                id,
                store.reply_tools(thread, &turn).map_err(|e| e.to_string()),
            )
        }) {
            Ok(()) => {
                self.work.expanded.insert(id, None);
            }
            Err(e) => self.note = Some(e.to_string()),
        }
    }

    pub fn accept_tools(&mut self, id: i64, items: Details) {
        if let Some(slot) = self.work.expanded.get_mut(&id) {
            *slot = Some(items);
        }
    }
}

impl State {
    pub fn sample(&mut self, id: i64) {
        let items = [
            (1, "Read", "session.rs", 24, ToolState::Completed),
            (2, "Shell", "Exit 1", 720, ToolState::Failed),
            (3, "Edit file", "session.rs", 360, ToolState::Completed),
            (4, "Shell", "Exit 0", 2340, ToolState::Completed),
        ]
        .into_iter()
        .map(|(number, name, detail, elapsed, state)| {
            let mut tool = Tool::new(name, state).describe(detail);
            tool.number = number;
            tool.elapsed_ms = Some(elapsed);
            tool
        })
        .collect();
        self.expanded.insert(id, Some(Ok(items)));
    }

    #[cfg(test)]
    pub fn ready(&self, id: i64) -> bool {
        matches!(self.expanded.get(&id), Some(Some(Ok(_))))
    }

    #[cfg(test)]
    pub fn has_read(&self, id: i64) -> bool {
        let Some(Some(Ok(rows))) = self.expanded.get(&id) else {
            return false;
        };
        rows.iter()
            .any(|tool| tool.name == "read" && tool.state == ToolState::Completed)
    }
}
