//! Threads that live on a paired computer, used from here like any other. The
//! agent runs there, beside its files. Here is a copy that follows it.
mod gone;
mod menu;
mod post;
mod sample;

pub use gone::removed;
pub use post::Doubt;

use crate::{
    Panel, Studio, Target,
    layout::Pane,
    work::Update,
    worker::{Event, Submission},
};
use anyhow::{Context, Result};
use omarchycode::{
    Permission, Store, Tool, ToolState,
    access::Wants,
    away::{Copies, Guest, Origin},
};
use omarchycode_remote::{
    Choose, Errand, Far, Heard, Model, Offer, Said, SyncProfile, Unsure, Wish,
};
use rune::Tx;
use std::{
    cell::Cell,
    collections::{BTreeMap, BTreeSet},
    time::{Duration, Instant},
};

/// How often an open thread is compared with the one it copies.
const PULSE: Duration = Duration::from_secs(4);
/// The same while the window is behind others, or nobody answered.
const SLOW: Duration = Duration::from_secs(20);
/// How often computers tell each other what they work on.
const LISTS: Duration = Duration::from_secs(30);

#[derive(Default)]
pub struct State {
    /// When a copy is looked at next.
    due: BTreeMap<i64, Instant>,
    asking: BTreeSet<i64>,
    /// Copies whose computer does not answer, and why.
    silent: BTreeMap<i64, String>,
    lists: Option<Instant>,
    trading: bool,
    /// The computer a new thread may start on, and what it has once known.
    offer: Option<(String, Option<Result<Offer, String>>)>,
    /// The thread whose models are listed, and the models once known.
    models: Option<(i64, Option<Models>)>,
    starting: bool,
    /// The thread that was pressed last and is not open yet.
    wanted: Option<Origin>,
    /// The window was behind others when copies were last looked at.
    behind: bool,
}

type Models = Result<Vec<Model>, String>;

/// A copy as it was just made, with the list it is now on.
type Made = Result<(omarchycode::Thread, Copies), String>;

#[derive(Clone)]
pub enum Input {
    /// Look at what a computer has to start a thread with.
    Look(String),
    /// Start the thread of a blank pane there, in this project.
    Begin(u8, i64),
    /// Start it on this computer after all.
    Here(u8),
    Models(i64),
    Choose(i64, Box<Choose>),
    /// Take the copy off this computer.
    Remove(i64),
}

/// The paired computer with this name, if it answers.
fn visit(store: &Store, device: &str) -> Result<Far> {
    let known = omarchycode_remote::computers(store.directory())?;
    let known = known.into_iter().find(|c| c.id == device);
    let known = known.context("This computer is not paired with it. Pair them again.")?;
    let far = SyncProfile::inspect(&known.path).and_then(|p| p.visit());
    far.map_err(|e| anyhow::anyhow!(crate::devices::computers::explain(&e.to_string())))
}

fn reach(store: &Store, copy: i64) -> Result<(Far, Origin)> {
    let at = store.origin(copy)?.context("This thread is not a copy")?;
    Ok((visit(store, &at.device)?, at))
}

fn make(store: &Store, at: &Origin, guest: &Guest) -> Made {
    let made = || {
        let id = store.open_copy(at, guest)?;
        Ok::<_, omarchycode::Error>((store.thread_by_id(id)?, store.copies()?))
    };
    made().map_err(|e| e.to_string())
}

fn told(id: i64, heard: &Heard<'_>) -> Event {
    let update = match heard {
        Heard::Began(turn) => Update::Start((*turn).into()),
        Heard::Text(words) => Update::Text((*words).into()),
        Heard::Note(words) => Update::Progress((*words).into()),
        Heard::Tool(number, name, done) => {
            let state = if *done {
                ToolState::Completed
            } else {
                ToolState::Running
            };
            let mut tool = Tool::new(name, state);
            tool.number = *number;
            Update::Tool(tool)
        }
        Heard::Ask(ask) => {
            let ask = ask.map(|r| Permission {
                ticket: r.ticket.clone(),
                what: r.what.clone(),
                wants: Wants::Tool,
            });
            return Event::Permission(id, ask);
        }
        Heard::Copied => return Event::Refresh,
    };
    Event::Stream(id, update)
}

impl Submission {
    /// Listens to an agent that was started elsewhere. Nothing is sent.
    fn listening() -> Self {
        let mut listening = Self::plain(String::new(), nowhere());
        listening.listens = true;
        listening
    }

    /// Runs on the computer the thread is on. `tell` is false once the window
    /// is gone, which leaves the agent there at work.
    pub(crate) fn execute_there(
        &self,
        store: &Store,
        id: i64,
        wish: impl Fn() -> Wish,
        tell: impl Fn(Event) -> bool,
    ) {
        let gone = Cell::new(false);
        let wish = || if gone.get() { Wish::Leave } else { wish() };
        let run = || -> Result<Said> {
            let errand = (!self.listens).then(|| {
                let files = self.files.iter();
                let files = files.map(|f| Ok((f.name.clone(), f.content(store)?)));
                Ok::<_, omarchycode::Error>(Errand {
                    prompt: self.prompt.clone(),
                    files: files.collect::<omarchycode::Result<_>>()?,
                    way: self.way.clone(),
                })
            });
            let errand = errand.transpose()?;
            let (far, _) = reach(store, id)?;
            far.converse((store, id), errand.as_ref(), wish, |heard| {
                gone.set(gone.get() || !tell(told(id, &heard)));
            })
        };
        let error = match run() {
            Ok(said) if said.failed && !self.listens => {
                Some("The agent there ended with an error.".into())
            }
            Ok(_) => None,
            Err(error) => {
                if let Some(Unsure { after, why }) = error.downcast_ref().cloned() {
                    let doubt = Doubt { after, why };
                    let keep = move |s: &mut Studio, _: &mut Tx| s.may_have_arrived(id, doubt);
                    tell(Event::Then(true, Box::new(keep)));
                    return;
                }
                Some(format!("{error:#}"))
            }
        };
        tell(Event::Finished(id, error));
    }
}

/// A copy's messages are checked against the thread there when they are sent.
pub fn nowhere() -> omarchycode::DeliveryTarget {
    omarchycode::DeliveryTarget::Legacy([0; 32])
}

impl Studio {
    /// Where a thread really is, when it is on another computer.
    pub fn origin(&self, thread: i64) -> Option<&Origin> {
        self.data.copies.threads.get(&thread)
    }

    pub fn is_away(&self, pane: &Pane) -> bool {
        pane.target
            .thread
            .is_some_and(|id| self.origin(id).is_some())
    }

    /// A project of this computer or one that a copy belongs to.
    pub fn any_project(&self, id: i64) -> Option<&omarchycode::Project> {
        let own = self.data.overview.projects.iter();
        own.chain(&self.data.copies.projects).find(|p| p.id == id)
    }

    /// A new thread on this computer. A copy's project is on the other one, so
    /// from there it goes to the project the window starts with.
    pub fn blank_here(&self, project: i64) -> Target {
        let copied = self.data.copies.projects.iter().any(|p| p.id == project);
        if copied && !self.data.overview.projects.iter().any(|p| p.id == project) {
            self.data.blank_target()
        } else {
            Target::blank(project)
        }
    }

    /// The name a computer has here.
    pub fn computer_name(&self, device: &str) -> &str {
        let listed = || {
            let mut all = self.data.elsewhere.iter();
            all.find(|e| e.device == device && !e.name.is_empty())
        };
        match self.devices.computers.get(device) {
            Some(known) => &known.name,
            None => listed().map_or("Another computer", |e| &e.name),
        }
    }

    /// The computer a pane's agents run on, and why it does not answer.
    pub fn runs_on(&self, pane: &Pane) -> (&str, Option<&str>) {
        let id = pane.target.thread;
        match id.and_then(|id| Some((id, self.origin(id)?))) {
            Some((id, at)) => (
                self.computer_name(&at.device),
                self.guests.silent.get(&id).map(String::as_str),
            ),
            None => (crate::devices::here(), None),
        }
    }

    /// The copy of a thread of another computer, once there is one.
    pub fn copy_of(&self, device: &str, thread: i64) -> Option<i64> {
        let all = &self.data.copies.threads;
        let mut all = all.iter();
        all.find(|(_, at)| at.thread == thread && at.device == device)
            .map(|(id, _)| *id)
    }

    /// Opens a thread of another computer in the pane in use.
    pub fn open_guest(&mut self, at: &Origin, guest: &Guest, tx: &mut Tx) {
        if self.devices.computers.get(&at.device).is_none() {
            let name = self.computer_name(&at.device);
            self.note = Some(format!(
                "This computer cannot reach {name} yet. Pair them again in Settings, Environments."
            ));
            return;
        }
        let (at, guest) = (at.clone(), guest.clone());
        let from = (self.active.number, self.active.target);
        self.guests.wanted = Some(at.clone());
        self.errand(true, move |store| {
            let made = make(store, &at, &guest);
            Box::new(move |s, tx| {
                // Only the last one pressed opens, unless the person went on.
                let wanted = s.guests.wanted.take_if(|wanted| *wanted == at).is_some();
                match made {
                    Ok(made) => {
                        let target = s.show_copy(made);
                        if wanted && from == (s.active.number, s.active.target) {
                            s.select(target, tx);
                            s.look_again(target.thread);
                        }
                    }
                    Err(error) => s.note = Some(error),
                }
            })
        });
        tx.animated();
    }

    /// Lists a new copy before the workspace is read again.
    fn show_copy(&mut self, (thread, copies): (omarchycode::Thread, Copies)) -> Target {
        self.data.copies = copies;
        self.data.loose.extend(&self.data.copies.loose);
        let target = Target {
            project: thread.project,
            thread: Some(thread.id),
            parent: None,
        };
        self.data.overview.threads.retain(|t| t.id != thread.id);
        self.data.overview.threads.push(thread);
        target
    }

    fn look_again(&mut self, thread: Option<i64>) {
        if let Some(id) = thread {
            self.guests.due.remove(&id);
        }
    }

    pub fn guest_input(&mut self, input: Input, tx: &mut Tx) {
        match input {
            Input::Look(device) => self.look_for_offer(device),
            Input::Begin(pane, project) => self.begin_there(pane, project),
            Input::Here(pane) => {
                self.close_menus();
                let blank = self.data.blank_target();
                let away = self.pane(pane).is_some_and(|p| self.is_away(p));
                let provider = self.data.default_provider();
                if away && let Some(pane) = self.pane_mut(pane) {
                    pane.target = blank;
                    pane.provider = provider;
                    self.settled_there(tx);
                }
            }
            Input::Models(thread) => self.list_models(thread),
            Input::Choose(thread, choice) => self.choose_there(thread, *choice),
            Input::Remove(thread) => self.remove_guest(thread),
        }
        tx.animated();
    }

    /// A blank pane went to another computer or came back, with its draft.
    fn settled_there(&mut self, tx: &mut Tx) {
        self.track_threads();
        self.persist();
        self.refresh();
        self.draft_changed(tx);
        self.focus_editor(tx);
    }

    /// Runs away from the window. What it returns is done to the window then.
    fn errand(
        &mut self,
        glides: bool,
        work: impl FnOnce(&Store) -> Box<dyn FnOnce(&mut Self, &mut Tx) + Send> + Send + 'static,
    ) -> bool {
        let Some(worker) = &self.worker else {
            return false;
        };
        match worker.task(move |store| Event::Then(glides, work(store))) {
            Ok(()) => true,
            Err(error) => {
                self.note = Some(error.to_string());
                false
            }
        }
    }

    fn look_for_offer(&mut self, device: String) {
        // Pressed again, it folds.
        if self.guests.offer.take_if(|(id, _)| *id == device).is_some() {
            return;
        }
        self.guests.offer = Some((device.clone(), None));
        self.errand(true, move |store| {
            let offer = visit(store, &device).and_then(|far| far.offer());
            let offer = offer.map_err(|e| e.to_string());
            Box::new(move |s, _| {
                if let Some((shown, found)) = &mut s.guests.offer
                    && *shown == device
                {
                    *found = Some(offer);
                }
            })
        });
    }

    fn begin_there(&mut self, number: u8, project: i64) {
        let Some((device, Some(Ok(offer)))) = self.guests.offer.clone() else {
            return;
        };
        let place = offer.places.into_iter().find(|p| p.id == project);
        let wanted = self.pane(number).map(|p| p.provider.clone());
        let provider = offer.providers.iter().find(|p| Some(*p) == wanted.as_ref());
        let provider = provider.or(offer.providers.first()).cloned();
        let (Some(place), Some(provider)) = (place, provider) else {
            self.note = Some("It has no agent to start with. Add one in BooCode there.".into());
            return;
        };
        if std::mem::replace(&mut self.guests.starting, true) {
            return;
        }
        let started = self.errand(true, move |store| {
            let begun = visit(store, &device).and_then(|far| far.begin(project, &provider));
            let guest = Guest {
                title: "New thread".into(),
                project: place.name,
                provider,
                loose: place.loose,
            };
            let made = begun
                .map_err(|e| e.to_string())
                .and_then(|thread| make(store, &Origin { device, thread }, &guest));
            Box::new(move |s, tx| {
                s.guests.starting = false;
                match made {
                    Ok(made) => s.show_begun(number, made, tx),
                    Err(error) => s.note = Some(error),
                }
            })
        });
        self.guests.starting = started;
    }

    /// Puts the new thread in its pane, with the draft that was there.
    fn show_begun(&mut self, number: u8, made: (omarchycode::Thread, Copies), tx: &mut Tx) {
        let provider = made.0.provider.clone();
        let target = self.show_copy(made);
        let blank = self.pane(number).is_some_and(|p| self.blank_draft(p));
        if !blank {
            return;
        }
        if let Some(pane) = self.pane_mut(number) {
            pane.target = target;
            pane.provider = provider;
        }
        self.devices.computers.menu = false;
        self.guests.offer = None;
        self.look_again(target.thread);
        self.settled_there(tx);
    }

    pub fn close_models(&mut self) -> bool {
        self.guests.models.take().is_some()
    }

    fn list_models(&mut self, thread: i64) {
        if self
            .guests
            .models
            .take()
            .is_some_and(|(id, _)| id == thread)
        {
            return;
        }
        self.close_menus();
        self.guests.models = Some((thread, None));
        self.errand(true, move |store| {
            let found = reach(store, thread).and_then(|(far, _)| far.models());
            let found = found.map_err(|e| e.to_string());
            Box::new(move |s, _| {
                if let Some((shown, models)) = &mut s.guests.models
                    && *shown == thread
                {
                    *models = Some(found);
                }
            })
        });
    }

    fn choose_there(&mut self, thread: i64, mut choice: Choose) {
        self.errand(true, move |store| {
            let chosen = reach(store, thread).and_then(|(far, at)| {
                choice.thread = Some(at.thread);
                far.choose(&choice)?;
                far.dress(store, thread, at.thread)
            });
            Box::new(move |s, _| {
                match chosen {
                    Ok(_) => {
                        let provider = s.store.as_ref().and_then(|store| {
                            let thread = store.thread_by_id(thread).ok()?;
                            Some(thread.provider)
                        });
                        if let Some((pane, provider)) = s.home_mut(thread).zip(provider) {
                            pane.provider = provider;
                        }
                    }
                    Err(error) => s.note = Some(error.to_string()),
                }
                s.refresh();
            })
        });
    }

    /// Answers a request for permission where the agent waits.
    pub fn decide(&mut self, id: i64, ticket: String, allow: bool) {
        if self.origin(id).is_none() {
            self.write(crate::Change::Decide(id, ticket, allow));
            return;
        }
        let turn = self.jobs.get(&id).and_then(|job| job.live.turn.clone());
        let Some(turn) = turn else { return };
        self.errand(true, move |store| {
            let done = reach(store, id)
                .and_then(|(far, at)| far.decide(at.thread, &turn, &ticket, allow))
                .map_err(|e| e.to_string());
            Box::new(move |s, _| match done {
                Ok(()) => s.permission_changed(id, None),
                Err(error) => s.note = Some(error),
            })
        });
    }

    /// Keeps open copies and the lists of threads in step.
    pub fn poll_guests(&mut self, tx: &mut Tx) -> bool {
        self.leave_unpaired();
        if self.worker.is_none() || self.devices.computers.list.is_empty() {
            return false;
        }
        let now = Instant::now();
        let open: Vec<i64> = self
            .ids()
            .into_iter()
            .filter(|id| self.origin(*id).is_some())
            .collect();
        self.guests.due.retain(|id, _| open.contains(id));
        // Back in front, it shows at once what happened meanwhile.
        if std::mem::replace(&mut self.guests.behind, self.effects.away) && !self.effects.away {
            self.guests.due.clear();
        }
        self.guests.silent.retain(|id, _| open.contains(id));
        for id in open {
            if self.jobs.contains_key(&id) || self.guests.asking.contains(&id) {
                continue;
            }
            let due = self.guests.due.get(&id).copied();
            match due.map(|at| at.saturating_duration_since(now)) {
                Some(wait) if !wait.is_zero() => tx.wake_after(wait),
                _ => self.look_at(id, due.is_none()),
            }
        }
        self.trade_lists(tx);
        false
    }

    /// Compares one copy with its thread. The first look also asks what it
    /// runs on there.
    fn look_at(&mut self, id: i64, first: bool) {
        let doubtful = self.home(id).map_or_default(|p| p.queue.doubtful());
        let asked = self.errand(false, move |store| {
            let said = reach(store, id).and_then(|(far, at)| {
                let said = far.follow(store, id)?;
                if first || said.changed > 0 {
                    far.dress(store, id, at.thread)?;
                }
                Ok(said)
            });
            let said = said.map_err(|e| e.to_string());
            let there = |(_, after, prompt): &(_, i64, String)| {
                said.is_ok() && store.arrived(id, *after, prompt).unwrap_or(false)
            };
            let found: Vec<_> = doubtful.into_iter().filter(there).map(|d| d.0).collect();
            Box::new(move |s, _| {
                s.found_there(id, &found);
                s.guest_heard(id, said);
            })
        });
        if asked {
            self.guests.asking.insert(id);
        }
    }

    fn guest_heard(&mut self, id: i64, said: Result<Said, String>) {
        self.guests.asking.remove(&id);
        let slow = self.effects.away || said.is_err();
        let next = Instant::now().checked_add(if slow { SLOW } else { PULSE });
        self.guests.due.extend(next.map(|at| (id, at)));
        match said {
            Ok(said) => {
                self.guests.silent.remove(&id);
                if said.running && !self.jobs.contains_key(&id) && self.jobs.len() < 16 {
                    self.listen_to(id);
                }
            }
            Err(why) => {
                self.guests.silent.insert(id, why);
            }
        }
    }

    /// Shows a turn that was started there as if it had been started here.
    fn listen_to(&mut self, id: i64) {
        let Some(worker) = &self.worker else { return };
        match worker.run(id, Submission::listening()) {
            Ok(job) => {
                self.jobs.insert(id, job);
            }
            Err(error) => self.note = Some(error.to_string()),
        }
    }

    /// A turn that was started elsewhere is over.
    pub fn listened(&mut self, id: i64, job: &crate::Job, heard: bool) {
        self.turn_ended(id, heard && !job.stopping());
        if heard && !job.stopping() && !job.left() {
            self.post_turn(id, None);
        }
        self.look_again(Some(id));
        self.refresh();
    }

    /// Panels about files, accounts and rules of this computer say nothing
    /// about a thread on another one.
    pub fn belongs_there(&mut self, panel: Panel, tx: &mut Tx) -> bool {
        let Some(id) = self
            .active
            .target
            .thread
            .filter(|id| self.origin(*id).is_some())
        else {
            return false;
        };
        match panel {
            Panel::Presets | Panel::Picker => self.guest_input(Input::Models(id), tx),
            Panel::Access
            | Panel::Actions
            | Panel::Changes
            | Panel::Combine
            | Panel::Folder
            | Panel::Github
            | Panel::Recovery
            | Panel::Tree => {
                let name = self.runs_on(&self.active).0;
                self.note = Some(format!("This is on {name}. Open BooCode there for it."));
            }
            _ => return false,
        }
        true
    }

    /// Every computer tells the others what it works on, more often than a
    /// whole sync would.
    fn trade_lists(&mut self, tx: &mut Tx) {
        if self.guests.trading || self.effects.away {
            return;
        }
        if let Some(wait) = self
            .guests
            .lists
            .map(|at| LISTS.saturating_sub(at.elapsed()))
            .filter(|wait| !wait.is_zero())
        {
            tx.wake_after(wait);
            return;
        }
        self.guests.lists = Some(Instant::now());
        self.guests.trading = self.errand(false, move |store| {
            let all = omarchycode_remote::computers(store.directory()).unwrap_or_default();
            for known in all.iter().take(32) {
                // One that is off is tried again next time and by the sync,
                // which reports it.
                let _told = SyncProfile::inspect(&known.path).and_then(|p| p.trade_lists(store));
            }
            Box::new(|s, _| s.guests.trading = false)
        });
    }
}

#[cfg(test)]
mod tests;
