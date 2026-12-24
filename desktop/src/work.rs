mod rows;
mod view;
mod words;

use crate::{Studio, worker::Event};
use omarchycode::{Output, Tool, ToolState};
use rune::Tx;
use std::{
    collections::{BTreeMap, BTreeSet, VecDeque},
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
            Output::Confirmed(_)
            | Output::Context(_)
            | Output::Usage(_)
            | Output::Plan(_)
            | Output::Meter(_) => {
                return None;
            }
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

    /// Whole seconds since the turn began here.
    pub fn seconds(&self) -> u64 {
        self.started.elapsed().as_secs()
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
    outside: Option<Outside>,
    asked: Option<Instant>,
    /// Opened rows of the work log, by key.
    pub folds: BTreeSet<String>,
}

/// A turn another process runs in the open thread, as far as it has saved.
struct Outside {
    thread: i64,
    total: usize,
    tools: Vec<Tool>,
}

pub type Details = Result<Vec<Tool>, String>;
pub type Running = Result<Option<(usize, Vec<Tool>)>, String>;

const OUTSIDE_POLL: Duration = Duration::from_secs(2);

impl Studio {
    pub fn stream_update(&mut self, id: i64, update: Update) {
        if let Update::Start(turn) = &update {
            self.follow_started(id, turn);
        }
        if let Update::Tool(tool) = &update
            && tool.state != ToolState::Running
            && tool.name.to_lowercase().contains("twofa")
        {
            self.wants_twofa();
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

    /// Follow a turn that another process, such as `boocode send`, runs in the
    /// open thread: read the tool calls it saves every two seconds.
    fn poll_outside(&mut self, tx: &mut Tx) -> bool {
        let running = self.active.target.thread.filter(|id| {
            !self.jobs.contains_key(id) && self.thread(*id).is_some_and(|t| t.status == "running")
        });
        let Some(id) = running else {
            self.work.asked = None;
            return self.work.outside.take().is_some();
        };
        let mut changed = false;
        if self.work.outside.as_ref().is_some_and(|o| o.thread != id) {
            self.work.outside = None;
            changed = true;
        }
        if self
            .work
            .asked
            .is_none_or(|at| at.elapsed() >= OUTSIDE_POLL)
            && let Some(worker) = &self.worker
        {
            self.work.asked = Some(Instant::now());
            let task = worker.task(move |store| {
                Event::Outside(id, store.running_tools(id).map_err(|e| e.to_string()))
            });
            if let Err(e) = task {
                self.note = Some(e.to_string());
            }
        }
        tx.wake_after(OUTSIDE_POLL);
        changed
    }

    pub fn accept_outside(&mut self, id: i64, running: Running) {
        self.work.outside = match running {
            Ok(Some((total, tools))) => Some(Outside {
                thread: id,
                total,
                tools,
            }),
            Ok(None) => None,
            Err(e) => {
                self.note = Some(e);
                None
            }
        };
    }

    pub fn tick_work(&mut self, tx: &mut Tx) -> bool {
        let mut changed = self.poll_outside(tx);
        if self.jobs.is_empty() || self.panel.is_some() {
            return changed;
        }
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
                store.reply_calls(thread, &turn).map_err(|e| e.to_string()),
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
    /// Show these calls below a reply, as if they had been read from the store.
    pub fn show(&mut self, id: i64, items: Vec<Tool>) {
        self.expanded.insert(id, Some(Ok(items)));
    }

    pub fn fold(&mut self, key: String) {
        if self.folds.remove(&key) {
            return;
        }
        if self.folds.len() >= 256 {
            self.folds.pop_first();
        }
        self.folds.insert(key);
    }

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
        self.show(id, items);
    }

    #[cfg(test)]
    pub fn ready(&self, id: i64) -> bool {
        matches!(self.expanded.get(&id), Some(Some(Ok(_))))
    }
}
