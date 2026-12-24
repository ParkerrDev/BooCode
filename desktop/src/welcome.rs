//! The first page: what is on this computer already, and exactly which of it
//! comes over. Everything is chosen to begin with, so one press is enough.
//! Then a code for the phone.
mod page;
mod pick;
mod rows;
#[cfg(test)]
mod tests;

use crate::{Action, Event, Panel, Studio};
use omarchycode::{
    Follow,
    setup::{After, Done, Found, Step, Toolbox},
    tools::Tool,
};
pub use pick::Item;
use rune::Tx;
use std::{collections::BTreeSet, path::PathBuf};

/// The rows of the page, each a kind of thing to bring.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    Threads,
    Accounts,
    Servers,
    Skills,
}

#[derive(Default)]
pub struct State {
    found: Option<Found>,
    /// None until every agent has answered.
    tools: Option<Vec<Toolbox>>,
    /// What the person left out.
    off: BTreeSet<Item>,
    /// Tools that were off before this page opened.
    was_off: BTreeSet<Tool>,
    after: After,
    /// The row that is open, and the group inside of it.
    part: Option<Part>,
    group: Option<String>,
    /// What is under way now. The steps before it are done.
    step: Option<Step>,
    /// Threads that are here so far.
    seen: usize,
    done: Option<Done>,
    error: Option<String>,
    /// Another home folder to look in, for a test.
    pub place: Option<PathBuf>,
}

#[derive(Clone)]
pub enum Input {
    Part(Part),
    Group(String),
    /// Everything of a row, or of one group in it.
    All(Part, Option<String>),
    One(Item),
    After(After),
    /// Show new threads of T3 Code here, or stop.
    Follow(bool),
    Start,
    Finish,
    Open,
}

fn act(input: Input) -> Action {
    Action::Welcome(input)
}

impl State {
    pub fn home(&self) -> PathBuf {
        let own = || std::env::var_os("HOME").map(PathBuf::from);
        self.place.clone().or_else(own).unwrap_or_default()
    }

    /// There is something to bring over, so the page is about that.
    fn moving(&self) -> bool {
        let found = self.found.as_ref();
        found.is_some_and(|f| f.t3.is_some() || !f.chats.is_empty())
    }

    pub fn busy(&self) -> bool {
        self.step.is_some()
    }

    pub fn shows_code(&self) -> bool {
        self.done.is_some()
    }

    pub fn sample(&mut self, found: Found, tools: Vec<Toolbox>, done: Option<Done>) {
        *self = Self {
            found: Some(found),
            tools: Some(tools),
            done,
            ..Self::default()
        };
    }

    /// Half way through a move.
    pub fn sample_step(&mut self) {
        self.step = Some(Step::Threads);
        self.seen = 31;
        self.part = None;
    }

    /// What was left out the last time is still left out.
    fn remember(&mut self, follow: &Follow, tools: BTreeSet<Tool>) {
        let t3 = self.found.as_ref().and_then(|f| f.t3.as_ref());
        for agent in t3.iter().flat_map(|t3| &t3.agents) {
            if follow.active && agent.providers.iter().all(|p| follow.without.contains(p)) {
                self.off.insert(Item::Agent(agent.name.clone()));
            }
        }
        self.off.extend(tools.iter().cloned().map(Item::Tool));
        self.was_off = tools;
    }
}

impl Studio {
    /// Read what is here each time the page opens, unless it is at work.
    pub fn open_welcome(&mut self) {
        if self.welcome.step.is_some() {
            return;
        }
        self.welcome = State {
            place: self.welcome.place.take(),
            ..State::default()
        };
        let Some(worker) = &self.worker else {
            self.welcome.found = Some(Found::default());
            return;
        };
        let home = self.welcome.home();
        let place = home.clone();
        let look = worker.task(move |store| {
            let found = store.setup_look(&home).unwrap_or_default();
            let follow = store.following().unwrap_or_default();
            let off = store.tools_off().unwrap_or_default();
            Event::Then(
                true,
                Box::new(move |s: &mut Studio, _| {
                    s.welcome.found = Some(found);
                    s.welcome.remember(&follow, off);
                }),
            )
        });
        // Some agents have to be asked, so this comes in later.
        let tools = worker.task(move |store| {
            let tools = store.setup_tools(&place);
            Event::Then(
                true,
                Box::new(move |s: &mut Studio, tx| {
                    s.welcome.tools = Some(tools);
                    tx.animated();
                }),
            )
        });
        self.welcome.error = look.and(tools).err().map(|e| e.to_string());
    }

    pub fn welcome_input(&mut self, input: Input, tx: &mut Tx) {
        if self.welcome.step.is_some() {
            return;
        }
        let ui = &mut self.welcome;
        match input {
            Input::Part(part) => {
                ui.part = (ui.part != Some(part)).then_some(part);
                ui.group = None;
                tx.animated();
            }
            Input::Group(group) => {
                ui.group = (ui.group.as_ref() != Some(&group)).then_some(group);
                tx.animated();
            }
            Input::All(part, group) => ui.turn_all(part, group.as_deref()),
            Input::One(item) => ui.turn(&item),
            Input::After(after) => ui.choose_after(after),
            Input::Follow(on) => self.keep_in_step(on),
            Input::Start => self.start_setup(),
            Input::Finish => {
                ui.choose_after(After::Move);
                self.start_setup();
            }
            Input::Open => self.leave_welcome(tx),
        }
    }

    fn start_setup(&mut self) {
        let (Some(worker), Some(store)) = (&self.worker, self.store.clone()) else {
            return;
        };
        let ui = &mut self.welcome;
        let choice = ui.choice();
        let home = ui.home();
        ui.error = None;
        ui.part = None;
        ui.seen = 0;
        ui.step = Some(Step::Accounts);
        let started = worker.talk(move |say| {
            let result = store.set_up(&home, &choice, &|step, seen| {
                say(Event::Then(
                    seen == 0,
                    Box::new(move |s: &mut Studio, _| {
                        s.welcome.step = Some(step);
                        s.welcome.seen = seen;
                    }),
                ));
            });
            Event::Then(
                true,
                Box::new(move |s: &mut Studio, _| {
                    s.setup_ended(result.map_err(|e| e.to_string()));
                }),
            )
        });
        if let Err(error) = started {
            self.welcome.step = None;
            self.welcome.error = Some(error.to_string());
        }
    }

    fn setup_ended(&mut self, result: Result<Done, String>) {
        self.welcome.step = None;
        match result {
            Ok(done) => {
                self.welcome.done = Some(done);
                self.sources_changed();
                self.refresh();
                self.open_access();
            }
            Err(error) => self.welcome.error = Some(error),
        }
    }

    fn leave_welcome(&mut self, tx: &mut Tx) {
        // A first start comes up on the thread used last, as any other does.
        if self.active.target.thread.is_none()
            && !self.active.has_draft()
            && let Some(thread) = self.data.overview.threads.first()
        {
            self.active.target.project = thread.project;
        }
        self.dismiss(tx);
    }

    /// Keeps the mark of the step under way turning.
    pub fn poll_welcome(&self, tx: &mut Tx) -> bool {
        let ui = &self.welcome;
        let waits = ui.step.is_some() || (ui.tools.is_none() && ui.moving());
        let busy = self.panel == Some(Panel::Welcome) && waits;
        if busy {
            tx.wake_after(crate::controls::SPIN);
        }
        busy
    }
}
