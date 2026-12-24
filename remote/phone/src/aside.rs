//! What the phone shows besides a conversation: the tabs, sheets, usage, pull
//! requests, tasks and models. It is read beside the conversation, one request
//! at a time and in order, so neither waits for the other.
use crate::{
    Page, State,
    fleet::ids,
    net::{Gateway, Query, Reply, Thread},
    pocket::{Act, Choose, Fact, Flag, Model, Organize, Pulls, Task, TaskChange, TaskEdit, Usage},
};
use rune::{Haptic, HapticOutcome, Latest, TextEdit, Tx};
use std::{
    collections::{BTreeSet, VecDeque},
    time::{Duration, Instant},
};

pub const RANGES: [(&str, &str); 4] = [
    ("day", "24h"),
    ("week", "7d"),
    ("month", "30d"),
    ("quarter", "90d"),
];
const WAITING: usize = 32;

#[derive(Default, Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tab {
    #[default]
    Threads,
    Pulls,
    Usage,
    Settings,
}

#[derive(Default, Clone, Copy, PartialEq, Eq)]
pub enum Section {
    Cost,
    Tokens,
    #[default]
    Limits,
}

/// Which threads the list shows.
#[derive(Default, Clone, Copy, PartialEq, Eq)]
pub enum Shown {
    #[default]
    Active,
    Snoozed,
    Settled,
    Archived,
}

impl Shown {
    pub const ALL: [Self; 4] = [Self::Active, Self::Snoozed, Self::Settled, Self::Archived];

    pub const fn name(self) -> &'static str {
        match self {
            Self::Active => "Active",
            Self::Snoozed => "Snoozed",
            Self::Settled => "Settled",
            Self::Archived => "Archived",
        }
    }

    pub fn takes(self, fact: Option<&Fact>) -> bool {
        let has = |flag| fact.is_some_and(|f| f.has(flag));
        let now = if has(Flag::Archived) {
            Self::Archived
        } else if has(Flag::Settled) {
            Self::Settled
        } else if has(Flag::Asleep) {
            Self::Snoozed
        } else {
            Self::Active
        };
        now == self
    }
}

#[derive(Default, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Look {
    #[default]
    System,
    Light,
    Dark,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Sheet {
    /// Choose the project to list, or the one a new thread goes to.
    Projects,
    Shown,
    Thread(i64),
    Rename(i64),
    Delete(i64),
    Tasks,
    Models,
    /// Whose threads are listed, and the way to add a computer.
    Computers,
    Computer(u16),
    /// A code from outside the app waits for a tap.
    Invite,
    /// A computer is being added, or was.
    Joined,
}

/// What a new thread runs on.
#[derive(Default, Clone, PartialEq)]
pub struct Pick {
    pub provider: String,
    pub model: Option<Model>,
    pub level: Option<String>,
}

/// What follows once a new thread is open.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Next {
    Send,
    Files,
}

type Answer = (bool, anyhow::Result<Reply>);

#[expect(clippy::struct_excessive_bools, reason = "each is its own switch")]
#[derive(Default)]
pub struct Aside {
    pub tab: Tab,
    pub section: Section,
    pub range: usize,
    pub shown: Shown,
    pub look: Look,
    pub sheet: Option<Sheet>,
    pub project: Option<i64>,
    /// List only this computer's threads.
    pub computer: Option<u16>,
    /// The camera was opened for a code.
    pub scanning: bool,
    /// The computer that is being added.
    pub joining: Option<String>,
    /// Pairs that were introduced since the app started.
    pub introduced: BTreeSet<(u16, u16)>,
    pub finding: bool,
    pub find: TextEdit,
    pub name: TextEdit,
    pub task: TextEdit,
    pub models_find: TextEdit,
    pub rows: usize,
    pub usage: Option<Usage>,
    pub pulls: Option<Pulls>,
    pub open_pulls: bool,
    pub tasks: Vec<Task>,
    pub models: Vec<Model>,
    /// Whose models those are.
    models_of: u16,
    /// The new thread's first message.
    pub first: TextEdit,
    pub pick: Pick,
    pub starting: Option<Next>,
    /// The message being written has the whole screen.
    large: bool,
    launch: Option<(i64, Next)>,
    /// The last list did not arrive.
    pub offline: bool,
    /// Movement is on: off in tests, where a page must be there at once.
    pub lively: bool,
    pub seen: Option<Instant>,
    waiting: VecDeque<(bool, Query)>,
    asking: bool,
    pub worker: Latest<Answer>,
}

impl State {
    /// A message is written on the whole screen.
    pub fn writing(&self) -> bool {
        self.aside.large && self.held.is_none()
    }

    pub fn write_large(&mut self, tx: &mut Tx) {
        self.aside.large = true;
        let first = self.page == Page::Start;
        tx.focus(if first { "first" } else { "draft" }, false);
    }

    /// Back to the small field. Says whether it was large.
    pub fn write_small(&mut self) -> bool {
        std::mem::take(&mut self.aside.large)
    }

    pub fn fact(&self, id: i64) -> Option<&Fact> {
        self.ws.desk.threads.get(&id)
    }

    /// The command behind a provider's name, for its logo.
    pub fn command<'a>(&'a self, provider: &'a str) -> &'a str {
        self.ws
            .desk
            .commands
            .get(provider)
            .map_or(provider, String::as_str)
    }

    /// Providers that list no models. Each runs on its own default.
    pub fn plain_providers(&self) -> Vec<Model> {
        if self.aside.models.is_empty() {
            return Vec::new();
        }
        let mine = self.ws.machine(self.aside.models_of);
        mine.map_or(&self.ws.desk.commands, |m| &m.commands)
            .keys()
            .filter(|name| !self.aside.models.iter().any(|m| m.provider == **name))
            .map(|name| Model {
                provider: name.clone(),
                name: name.clone(),
                ..Model::default()
            })
            .collect()
    }

    /// Read something the page can show without.
    pub fn ask(&mut self, query: Query) {
        self.line_up(false, query);
    }

    /// The open thread's newest message is on the screen. Its title may have
    /// changed with it, so the list is read again.
    pub fn was_read(&mut self) {
        if self.page != Page::Chat || self.transcript.running || !self.ws.control {
            self.ask(Query::Projects);
            return;
        }
        if let Some(fact) = self.ws.desk.threads.get_mut(&self.thread) {
            fact.flags.remove(&Flag::Unread);
        }
        self.tell(Query::Organize(Organize {
            id: self.thread,
            act: Act::Unread(false),
        }));
    }

    /// Change something. A failure is said.
    fn tell(&mut self, query: Query) {
        self.line_up(true, query);
    }

    fn line_up(&mut self, change: bool, query: Query) {
        if self.gateway.is_some() && self.aside.waiting.len() < WAITING {
            self.aside.waiting.push_back((change, query));
            self.next_aside();
        }
    }

    fn next_aside(&mut self) {
        if self.aside.asking {
            return;
        }
        let Some(connection) = self.gateway.clone() else {
            self.aside.waiting.clear();
            return;
        };
        if let Some((change, query)) = self.aside.waiting.pop_front() {
            self.aside.asking = true;
            self.aside
                .worker
                .request(query, move |q| (change, connection.execute(q)));
        }
    }

    pub fn poll_aside(&mut self, tx: &mut Tx) -> bool {
        let idle = !self.aside.worker.is_busy();
        let answer = self.aside.worker.take();
        let changed = answer.is_some();
        if let Some((change, reply)) = answer {
            self.aside.asking = false;
            match reply {
                Ok(reply) => self.accept_aside(reply, tx),
                Err(error) => self.aside_failed(change, &error, tx),
            }
        } else if idle {
            self.aside.asking = false;
        }
        self.next_aside();
        self.keep_list_fresh(tx);
        changed
    }

    /// The thread list is read again while it is on the screen.
    fn keep_list_fresh(&mut self, tx: &mut Tx) {
        let here = self.page == Page::Projects && tx.window_visible();
        if !here || self.gateway.is_none() || self.aside.asking {
            return;
        }
        let running = self.ws.threads.iter().any(|t| t.status == "running");
        let pace = Duration::from_secs(if running || self.aside.offline { 3 } else { 10 });
        let wait = self
            .aside
            .seen
            .map_or(Duration::ZERO, |at| pace.saturating_sub(at.elapsed()));
        if wait.is_zero() {
            self.aside.seen = Some(Instant::now());
            self.ask(Query::Projects);
        } else {
            tx.wake_after(wait);
        }
    }

    fn accept_aside(&mut self, reply: Reply, tx: &mut Tx) {
        self.aside.offline = false;
        match reply {
            Reply::Projects(ws) if self.page != Page::Connect => {
                self.aside.seen = Some(Instant::now());
                self.install_workspace(ws);
            }
            Reply::Usage(usage) => self.aside.usage = Some(*usage),
            Reply::Pulls(pulls) => self.aside.pulls = Some(pulls),
            Reply::Tasks(id, tasks) if id == self.thread => self.aside.tasks = tasks,
            Reply::Models(models) => self.aside.models = models,
            Reply::Organized => self.ask(Query::Projects),
            Reply::Introduced(pair, true) => self.introduced(pair),
            Reply::Chosen(id, choice) => self.chosen(id, &choice, tx),
            _ => (),
        }
    }

    fn aside_failed(&mut self, change: bool, error: &anyhow::Error, tx: &mut Tx) {
        let last = self.fleet().is_none_or(|f| f.members.len() < 2);
        if last && crate::net::removed(error) {
            self.removed();
            return;
        }
        self.aside.starting = None;
        if change {
            tx.haptic(Haptic::Notify(HapticOutcome::Error));
            self.error = error.to_string();
            self.ask(Query::Projects);
        } else {
            self.aside.offline = true;
            self.aside.seen = Some(Instant::now());
        }
    }

    pub fn open_tab(&mut self, tab: Tab, tx: &mut Tx) {
        if self.aside.tab == tab {
            if tab == Tab::Threads {
                tx.scroll_to("projects", 0., 0.);
            }
            return;
        }
        tx.haptic(Haptic::Selection);
        tx.blur();
        self.aside.tab = tab;
        self.aside.finding = false;
        self.error.clear();
        self.load_tab();
    }

    pub fn load_tab(&mut self) {
        match self.aside.tab {
            Tab::Threads => self.aside.seen = None,
            Tab::Usage => self.load_usage(),
            Tab::Pulls => self.ask(Query::Pulls),
            Tab::Settings => (),
        }
    }

    pub fn load_usage(&mut self) {
        let (range, _) = RANGES.get(self.aside.range).unwrap_or(&("week", "7d"));
        self.ask(Query::Usage(range));
    }

    pub fn show_sheet(&mut self, sheet: Sheet, tx: &mut Tx) {
        tx.blur();
        match sheet {
            Sheet::Tasks => self.ask(Query::Tasks(self.thread)),
            Sheet::Models => {
                self.aside.models_find.clear();
                self.ask_models();
            }
            Sheet::Rename(id) => {
                let title = self.ws.threads.iter().find(|t| t.id == id);
                self.aside.name = TextEdit::new(title.map_or("", |t| &t.title));
                tx.focus("rename", false);
            }
            _ => (),
        }
        self.aside.sheet = Some(sheet);
    }

    /// Put a thread in its place here at once, then on the computer.
    pub fn organize(&mut self, id: i64, act: Act, tx: &mut Tx) {
        self.aside.sheet = None;
        self.error.clear();
        tx.haptic(Haptic::Selection);
        let fact = self.ws.desk.threads.entry(id).or_default();
        let mut set = |flag, on| {
            if on {
                fact.flags.insert(flag);
            } else {
                fact.flags.remove(&flag);
            }
        };
        match &act {
            Act::Pin(on) => set(Flag::Pinned, *on),
            Act::Settle(on) => set(Flag::Settled, *on),
            Act::Archive(on) => set(Flag::Archived, *on),
            Act::Unread(on) => set(Flag::Unread, *on),
            Act::Snooze(_) => set(Flag::Asleep, true),
            Act::Wake => set(Flag::Asleep, false),
            Act::Rename(title) => {
                if let Some(thread) = self.ws.threads.iter_mut().find(|t| t.id == id) {
                    thread.title.clone_from(title);
                }
            }
            Act::Delete => {
                self.ws.threads.retain(|t| t.id != id);
                if self.page == Page::Chat && self.thread == id {
                    self.draft.clear();
                    self.back();
                }
            }
            Act::Stop => (),
        }
        self.tell(Query::Organize(Organize { id, act }));
    }

    pub fn change_task(&mut self, change: TaskChange) {
        match &change {
            TaskChange::Done(id, done) => {
                if let Some(task) = self.aside.tasks.iter_mut().find(|t| t.id == *id) {
                    task.state = if *done { "done" } else { "todo" }.into();
                }
            }
            TaskChange::Remove(id) => self.aside.tasks.retain(|t| t.id != *id),
            TaskChange::Add(_) => (),
        }
        let thread = self.thread;
        self.tell(Query::ChangeTask(TaskEdit { thread, change }));
    }

    pub fn add_task(&mut self) {
        let title = self.aside.task.text.trim().to_owned();
        if !title.is_empty() {
            self.aside.task.clear();
            self.change_task(TaskChange::Add(title));
        }
    }

    /// The models of the computer this page is about.
    fn ask_models(&mut self) {
        let about = if self.page == Page::Start {
            let empty = ids::joined(self.aside.computer.unwrap_or_default(), 0);
            self.aside.project.unwrap_or(empty)
        } else {
            self.thread
        };
        let slot = ids::slot(about);
        if self.aside.models_of != slot {
            self.aside.models.clear();
            self.aside.models_of = slot;
        }
        self.ask(Query::Models(about));
    }

    /// The page for a new thread, on what the last one here ran on.
    pub fn start_page(&mut self, tx: &mut Tx) {
        self.error.clear();
        let project = self.aside.project.filter(|id| self.known_project(*id));
        let of = self.aside.computer;
        let mine = |id: i64| of.is_none_or(|slot| ids::slot(id) == slot);
        let threads = self.ws.threads.iter().filter(|t| mine(t.id));
        let latest = threads.max_by_key(|t| self.fact(t.id).and_then(|f| f.active).unwrap_or(t.id));
        let project = project
            .or_else(|| latest.map(|t| t.project))
            .or_else(|| self.ws.projects.iter().map(|p| p.id).find(|id| mine(*id)));
        self.page = Page::Start;
        if let Some(project) = project {
            self.start_in(project);
        }
        let asked = |q: &(bool, Query)| matches!(q.1, Query::Models(_));
        if self.aside.models.is_empty() && !self.aside.waiting.iter().any(asked) {
            self.ask_models();
        }
        tx.focus("first", false);
    }

    /// Start the new thread in this project, on what its computer offers.
    pub fn start_in(&mut self, project: i64) {
        self.aside.project = Some(project);
        self.face();
        let pick = &self.aside.pick.provider;
        let offered = self.ws.providers.iter().any(|p| p.name == *pick);
        if !pick.is_empty() && (offered || self.ws.machines.is_empty()) {
            return;
        }
        let near = |t: &&Thread| t.project == project;
        let same = |t: &&Thread| ids::slot(t.id) == ids::slot(project);
        let threads = &self.ws.threads;
        let used = threads
            .iter()
            .find(near)
            .or_else(|| threads.iter().find(same));
        let provider = used
            .map(|t| t.provider.clone())
            .or_else(|| self.ws.providers.first().map(|p| p.name.clone()));
        self.aside.pick = Pick {
            provider: provider.unwrap_or_default(),
            ..Pick::default()
        };
        self.ask_models();
    }

    fn known_project(&self, id: i64) -> bool {
        self.ws.projects.iter().any(|p| p.id == id)
    }

    /// Make the new thread. Its message is sent once the thread is open.
    pub fn begin(&mut self, next: Next) {
        let Some(project) = self.aside.project.filter(|_| self.aside.starting.is_none()) else {
            return;
        };
        self.error.clear();
        if next == Next::Send
            && let Some(error) = Self::text_error(&self.aside.first.text)
        {
            self.error = error.into();
            return;
        }
        self.aside.starting = Some(next);
        self.aside.large = false;
        let pick = self.aside.pick.clone();
        self.tell(Query::Choose(Choose {
            thread: None,
            project,
            provider: pick.provider,
            model: pick.model.map(|m| m.id).filter(|id| !id.is_empty()),
            level: pick.level,
        }));
    }

    fn chosen(&mut self, id: i64, choice: &Choose, tx: &mut Tx) {
        self.ask(Query::Projects);
        if choice.thread.is_some() {
            if self.page == Page::Chat && self.thread == id {
                self.reload();
            }
            return;
        }
        let Some(next) = self.aside.starting.take() else {
            return;
        };
        self.ws.threads.insert(
            0,
            Thread {
                id,
                project: choice.project,
                parent: None,
                provider: choice.provider.clone(),
                title: String::new(),
                status: "idle".into(),
            },
        );
        if self.page == Page::Start {
            let text = self.aside.first.text.clone();
            self.aside.first.clear();
            self.saved.insert(id, text);
            self.aside.launch = Some((id, next));
            tx.blur();
            self.chat(id);
        }
    }

    /// The new thread is open: send its message, or add files first.
    pub fn launch(&mut self, tx: &mut Tx) {
        let Some((id, next)) = self.aside.launch.take() else {
            return;
        };
        if id != self.thread || self.page != Page::Chat || self.before != 0 {
            return;
        }
        match next {
            Next::Send => {
                self.hold_send();
                if let Some(held) = &self.held {
                    self.send_now(held.started);
                }
                tx.scroll_to_bottom("messages");
            }
            Next::Files => self.page = Page::Files,
        }
    }

    /// Run an open thread on another model.
    pub fn choose_model(&mut self, model: &Model, level: Option<String>, tx: &mut Tx) {
        tx.haptic(Haptic::Selection);
        let pick = Pick {
            provider: model.provider.clone(),
            model: Some(model.clone()),
            level,
        };
        if self.page == Page::Start {
            self.aside.pick = pick;
            return;
        }
        let Some(project) = self.project() else {
            return;
        };
        if let Some(thread) = self.ws.threads.iter_mut().find(|t| t.id == self.thread) {
            thread.provider.clone_from(&model.provider);
        }
        if let Some(fact) = self.ws.desk.threads.get_mut(&self.thread) {
            fact.model = Some(model.name.clone());
        }
        self.tell(Query::Choose(Choose {
            thread: Some(self.thread),
            project,
            provider: pick.provider,
            model: Some(model.id.clone()).filter(|id| !id.is_empty()),
            level: pick.level,
        }));
    }

    /// The computer no longer knows this phone.
    pub fn removed(&mut self) {
        self.busy = false;
        let kept = std::mem::take(&mut self.saved);
        self.leave(Gateway::forget);
        self.saved = kept;
        self.error = "Your computer removed this phone. Scan its code again.".into();
    }

    /// Back to the welcome page with nothing open.
    pub fn leave(&mut self, last: fn(&Gateway)) {
        if let Some(gateway) = self.gateway.take() {
            std::thread::spawn(move || last(&gateway));
        }
        let old = std::mem::take(&mut self.aside);
        self.aside.look = old.look;
        self.aside.lively = old.lively;
        self.aside.range = old.range;
        old.worker.cancel();
        self.aside.worker = old.worker;
        self.page = Page::Connect;
    }
}
