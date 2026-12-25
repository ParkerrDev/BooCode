//! The other computers this one syncs with, kept in `computers.json` beside
//! the workspace. The grants themselves stay in owner-only profile files.
use super::{Response, Studio};
use crate::{Action, Event, Panel};
use anyhow::Result;
use omarchycode::{Store, away::Copies};
pub use omarchycode_remote::Computer;
use omarchycode_remote::{Conflict, Report, Resolve, SyncProfile};
use rune::{TextEdit, Tx};
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    sync::Arc,
    time::{Duration, Instant, SystemTime},
};

const FILE: &str = "computers.json";
const MOST: usize = 32;
/// How an unreachable computer's explanation starts.
pub const OFFLINE: &str = "It could not be reached.";
pub const SYNCING: &str = "Syncing…";
/// How often a computer set to sync by itself is synced.
pub const EVERY: Duration = Duration::from_mins(5);

/// What the last contact with a computer found.
#[derive(Clone, Debug, PartialEq)]
pub enum Reach {
    /// It answered, at its local address or at the fallback.
    Here(bool),
    Away(String),
}

#[derive(Default)]
pub struct Computers {
    pub list: Vec<Computer>,
    folder: Option<PathBuf>,
    /// When the list on disk was last written, as this window knows it.
    written: Option<SystemTime>,
    pub reach: BTreeMap<String, Reach>,
    pub busy: BTreeMap<String, &'static str>,
    pub conflict: Option<(String, Box<Conflict>)>,
    pub summary: Option<(String, String)>,
    tried: BTreeMap<String, Instant>,
    queue: std::collections::VecDeque<String>,
    /// The computer whose settings are unfolded.
    pub open: Option<String>,
    pub removing: Option<String>,
    pub adding: bool,
    pub joining: bool,
    pub problem: Option<String>,
    pub code: TextEdit,
    pub name: TextEdit,
    /// Whether the list is open, and the pane whose button it opened from.
    pub menu: bool,
    pub over: Option<u8>,
}

#[derive(Clone)]
pub enum Act {
    Add(bool),
    Join,
    Choose,
    Open(Option<String>),
    Rename(String),
    Auto(String, bool),
    Remove(Option<String>),
    /// Also takes the copies of its threads away when true.
    Forget(String, bool),
    Sync(String, Resolve),
    SyncAll,
    Check,
    Menu(bool),
    /// The list, over a pane's own button.
    Over(u8),
    Manage,
}

pub enum Contact {
    Reached(Reach),
    Synced(Result<Report, Failure>),
    /// The computer, and why it cannot use the threads here if it cannot.
    Joined(Result<Computer, String>, Result<(), String>),
    /// Whether the other computer was told, or why not, and the copies that
    /// are left if its own were removed.
    Left(Result<(), String>, Option<Result<Copies, String>>),
}

pub enum Failure {
    Conflict(Box<Conflict>),
    Error(String),
}

/// An error in plain words with what to do about it.
pub fn explain(error: &str) -> String {
    let fix = if error.contains("rejected this key") {
        "It no longer accepts this computer. Remove it here, then add it again with a new pairing code."
    } else if error.contains("--sync") {
        "Its gateway does not allow sync. Start it there with --sync."
    } else if error.contains("Different paired workspace") || error.contains("Different workspace")
    {
        "Its address now belongs to another workspace. Remove it here and pair again."
    } else if error.contains("error sending request") || error.contains("did not answer") {
        "It could not be reached. Check that it is on and on the same network."
    } else if error.contains("The profile changed")
        || error.contains("Expected a private profile")
        || error.contains("Invalid sync profile")
        || error.contains("No such file")
    {
        "Its pairing file is missing or changed. Remove it here and pair again."
    } else {
        return error.to_owned();
    };
    fix.to_owned()
}

pub fn now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .ok()
        .and_then(|t| i64::try_from(t.as_secs()).ok())
        .unwrap_or_default()
}

/// How long ago, as T3 Code writes it.
pub fn ago(then: i64, now: i64) -> String {
    let unit = |n: i64, name: &str| format!("{n} {name}{} ago", if n == 1 { "" } else { "s" });
    match now.saturating_sub(then) {
        ..60 => "just now".into(),
        s @ 60..3600 => unit(s / 60, "minute"),
        s @ 3600..86_400 => unit(s / 3600, "hour"),
        s => unit(s / 86_400, "day"),
    }
}

/// The profile this app wrote, and so may delete.
fn owned(store: &Path, profile: &Path) -> bool {
    profile.parent() == Some(store.join("devices").as_path())
}

impl Computers {
    pub fn load(&mut self, folder: &Path) -> Result<()> {
        self.folder = Some(folder.to_owned());
        self.written = self.stamp();
        self.list = omarchycode_remote::computers(folder)?;
        Ok(())
    }

    fn stamp(&self) -> Option<SystemTime> {
        let path = self.folder.as_ref()?.join(FILE);
        path.metadata().ok()?.modified().ok()
    }

    /// A phone may add a computer while the window is open.
    fn outdated(&self) -> bool {
        self.stamp() != self.written
    }

    /// Change the list as it is on disk now, so another window's edit survives.
    fn change(&mut self, edit: impl FnOnce(&mut Vec<Computer>)) -> Result<()> {
        if let Some(folder) = &self.folder {
            self.list = omarchycode_remote::change_computers(folder, edit)?;
            self.written = self.stamp();
        } else {
            edit(&mut self.list);
        }
        Ok(())
    }

    fn update(&mut self, id: &str, edit: impl FnOnce(&mut Computer)) -> Result<()> {
        self.change(|list| {
            if let Some(item) = list.iter_mut().find(|c| c.id == id) {
                edit(item);
            }
        })
    }

    pub fn get(&self, id: &str) -> Option<&Computer> {
        self.list.iter().find(|c| c.id == id)
    }

    /// The pairing whose link lists are shown: the unfolded one, or the first.
    pub fn profile(&self) -> Option<Arc<SyncProfile>> {
        let chosen = self.open.as_deref().and_then(|id| self.get(id));
        let item = chosen.or_else(|| self.list.first())?;
        SyncProfile::inspect(&item.path).ok().map(Arc::new)
    }

    /// Pairing again with a known computer keeps its name and settings.
    fn add(&mut self, next: Computer) -> Result<Option<PathBuf>> {
        let Some(folder) = self.folder.clone() else {
            self.list.push(next);
            return Ok(None);
        };
        let old = omarchycode_remote::add_computer(&folder, next)?;
        self.load(&folder)?;
        Ok(old)
    }

    /// The next computer due to sync by itself, or how long until one is.
    fn due(&self, now: i64) -> Result<String, Option<Duration>> {
        let mut soonest = None;
        for item in self.list.iter().filter(|c| c.auto) {
            let since = item.synced.map_or(EVERY, |at| {
                Duration::from_secs(u64::try_from(now.saturating_sub(at)).unwrap_or(0))
            });
            let tried = self.tried.get(&item.id).map_or(EVERY, Instant::elapsed);
            let wait = EVERY.saturating_sub(since.min(tried));
            if wait.is_zero() {
                return Ok(item.id.clone());
            }
            soonest = Some(soonest.map_or(wait, |w: Duration| w.min(wait)));
        }
        Err(soonest)
    }
}

pub fn act(act: Act) -> Action {
    Action::Computers(act)
}

impl Studio {
    pub fn load_computers(&mut self) {
        let Some(folder) = self.store.as_ref().map(|s| s.directory().to_owned()) else {
            return;
        };
        if let Err(error) = self.devices.computers.load(&folder) {
            self.note = Some(format!("Could not read computers.json. {error}"));
        }
    }

    fn reread_computers(&mut self) -> bool {
        let old = self.devices.computers.outdated();
        if old {
            self.load_computers();
        }
        old
    }

    pub fn computer_act(&mut self, act: Act, tx: &mut Tx) {
        let state = &mut self.devices.computers;
        match act {
            Act::Add(open) => {
                state.adding = open;
                state.problem = None;
                state.code.clear();
                if open {
                    tx.focus("computer-code", false);
                }
            }
            Act::Join => self.join_computer(),
            Act::Choose => Self::choose_profile(tx),
            Act::Open(id) => {
                let name = id
                    .as_deref()
                    .and_then(|id| state.get(id))
                    .map(|c| c.name.clone());
                state.name = TextEdit::new(name.unwrap_or_default());
                state.removing = None;
                state.open = id;
            }
            Act::Rename(id) => {
                let name: String = state.name.text.trim().chars().take(64).collect();
                if !name.is_empty() {
                    self.change_computer(&id, |c| c.name = name);
                }
            }
            Act::Auto(id, on) => {
                state.tried.remove(&id);
                self.change_computer(&id, |c| c.auto = on);
            }
            Act::Remove(id) => state.removing = id,
            Act::Forget(id, copies) => self.forget_computer(id, copies),
            Act::Sync(id, how) => self.sync_computer(&id, how),
            Act::SyncAll => {
                let ids: Vec<_> = state.list.iter().map(|c| c.id.clone()).collect();
                state.waiting(ids);
                self.sync_waiting();
            }
            Act::Check => self.check_computers(),
            Act::Manage => self.manage_computers(tx),
            Act::Menu(open) => self.show_computers(open, None),
            Act::Over(pane) => {
                let open = !(state.menu && state.over == Some(pane));
                self.show_computers(open, Some(pane));
            }
        }
    }

    fn show_computers(&mut self, open: bool, over: Option<u8>) {
        self.close_menus();
        let state = &mut self.devices.computers;
        (state.menu, state.over) = (open, over);
        if open {
            self.reread_computers();
            self.fresh_code();
            self.check_computers();
        }
    }

    fn change_computer(&mut self, id: &str, edit: impl FnOnce(&mut Computer)) {
        if let Err(error) = self.devices.computers.update(id, edit) {
            self.note = Some(format!("Could not save computers.json. {error}"));
        }
    }

    /// Run `work` for one computer away from the window.
    fn contact(
        &mut self,
        id: &str,
        label: &'static str,
        work: impl FnOnce(&Store) -> Contact + Send + 'static,
    ) {
        let Some(worker) = &self.worker else { return };
        let reply = id.to_owned();
        let started = worker.task(move |store| {
            let contact = work(store);
            Event::Devices(Box::new(Response::Computer(reply, contact)))
        });
        match started {
            Ok(()) => {
                self.devices.computers.busy.insert(id.to_owned(), label);
            }
            Err(error) => self.note = Some(error.to_string()),
        }
    }

    fn join_computer(&mut self) {
        let state = &mut self.devices.computers;
        let code = state.code.text.trim().to_owned();
        if state.joining {
            return;
        }
        if code.is_empty() {
            state.problem = Some("Paste the pairing code shown on the other computer.".into());
            return;
        }
        state.problem = None;
        state.joining = true;
        self.contact("", "Pairing…", move |store| {
            let joined =
                omarchycode_remote::join_computer(store, &code).map_err(|e| join_error(&e));
            // Both can use each other's threads once the other one can reach
            // this one too.
            let back = joined.as_ref().map_or(Ok(()), |computer| {
                SyncProfile::inspect(&computer.path).and_then(|p| p.invite_back(store))
            });
            Contact::Joined(joined, back.map_err(|e| explain(&e.to_string())))
        });
    }

    /// Add a profile made on the command line. It stays where it is.
    fn choose_profile(tx: &mut Tx) {
        tx.open_file(
            rune::FileDialogOptions::default(),
            |s: &mut Self, result, _| {
                if s.panel != Some(Panel::Settings) {
                    return;
                }
                match result {
                    Ok(Some(path)) => {
                        let found = SyncProfile::inspect(&path)
                            .map(|profile| Computer::of(path, &profile))
                            .map_err(|_| {
                                "Choose a private sync profile created by boocode remote pair."
                                    .to_owned()
                            });
                        s.contacted(String::new(), Contact::Joined(found, Ok(())));
                    }
                    Ok(None) => (),
                    Err(e) => s.devices.computers.problem = Some(e.to_string()),
                }
            },
        );
    }

    fn profile_task(
        &mut self,
        id: &str,
        label: &'static str,
        work: impl FnOnce(&Store, Result<SyncProfile>) -> Contact + Send + 'static,
    ) {
        if self.devices.computers.busy.contains_key(id) {
            return;
        }
        let Some(path) = self.devices.computers.get(id).map(|c| c.path.clone()) else {
            return;
        };
        self.contact(id, label, move |store| {
            work(store, SyncProfile::inspect(&path))
        });
    }

    pub fn check_computers(&mut self) {
        let ids: Vec<_> = self
            .devices
            .computers
            .list
            .iter()
            .map(|c| c.id.clone())
            .collect();
        for id in ids {
            self.profile_task(&id, "Checking…", |_, profile| {
                Contact::Reached(match profile.and_then(|p| p.reach()) {
                    Ok(local) => Reach::Here(local),
                    Err(e) => Reach::Away(explain(&e.to_string())),
                })
            });
        }
    }

    fn sync_computer(&mut self, id: &str, how: Resolve) {
        let state = &mut self.devices.computers;
        // Two syncs at once would race for the same local settings.
        if state.busy.values().any(|label| *label == SYNCING) {
            state.waiting(vec![id.to_owned()]);
            return;
        }
        state.tried.insert(id.to_owned(), Instant::now());
        if state
            .conflict
            .as_ref()
            .is_some_and(|(other, _)| other == id)
        {
            state.conflict = None;
        }
        self.profile_task(id, SYNCING, move |store, profile| {
            Contact::Synced(profile.and_then(|p| p.exchange(store, how)).map_err(|e| {
                match e.downcast_ref::<Conflict>() {
                    Some(conflict) => Failure::Conflict(Box::new(conflict.clone())),
                    None => Failure::Error(explain(&e.to_string())),
                }
            }))
        });
    }

    fn sync_waiting(&mut self) {
        if let Some(id) = self.devices.computers.next_waiting() {
            self.sync_computer(&id, Resolve::Stop);
        }
    }

    fn forget_computer(&mut self, id: String, copies: bool) {
        let theirs = if copies {
            self.copies_from(&id)
        } else {
            Vec::new()
        };
        if let Some(why) = self.copies_in_use(&theirs) {
            self.note = Some(why.into());
            return;
        }
        let ours = self
            .store
            .as_ref()
            .zip(self.devices.computers.get(&id))
            .is_some_and(|(store, c)| owned(store.directory(), &c.path));
        if !ours && !copies {
            self.contacted(id, Contact::Left(Ok(()), None));
            return;
        }
        let device = id.clone();
        self.profile_task(&id, "Removing…", move |store, profile| {
            let leave = || profile.and_then(|p| p.leave()).map_err(|e| e.to_string());
            let told = if ours { leave() } else { Ok(()) };
            // Already revoked there, so there is nothing left to tell it.
            let gone = matches!(&told, Err(e) if e.contains("rejected this key"));
            let left = copies.then(|| crate::guests::removed(store, |s| s.remove_copies(&device)));
            Contact::Left(if gone { Ok(()) } else { told }, left)
        });
    }

    pub fn contacted(&mut self, id: String, contact: Contact) {
        let state = &mut self.devices.computers;
        state.busy.remove(&id);
        match contact {
            Contact::Reached(reach) => {
                state.reach.insert(id, reach);
            }
            Contact::Synced(result) => {
                self.synced(&id, result);
                self.sync_waiting();
            }
            Contact::Joined(result, back) => self.joined(result, back),
            Contact::Left(told, copies) => {
                self.left(&id, told.is_ok());
                match copies {
                    Some(Ok(copies)) => self.copies_gone(&self.copies_from(&id), copies),
                    Some(Err(error)) => self.note = Some(error),
                    None => (),
                }
            }
        }
    }

    fn synced(&mut self, id: &str, result: Result<Report, Failure>) {
        let state = &mut self.devices.computers;
        match result {
            Ok(report) => {
                // The last check may have found it at its fallback address.
                if !matches!(state.reach.get(id), Some(Reach::Here(_))) {
                    state.reach.insert(id.to_owned(), Reach::Here(true));
                }
                state.summary = Some((id.to_owned(), super::summary(&report)));
                self.change_computer(id, |c| {
                    c.synced = Some(now());
                    c.error = None;
                });
                self.refresh();
            }
            Err(Failure::Conflict(conflict)) => {
                let what = conflict.0;
                state.reach.insert(id.to_owned(), Reach::Here(true));
                state.conflict = Some((id.to_owned(), conflict));
                state.open = Some(id.to_owned());
                self.change_computer(id, |c| {
                    c.error = Some(format!(
                        "Both computers changed the {what}. Choose one to finish syncing."
                    ));
                });
            }
            Err(Failure::Error(error)) => {
                if error.starts_with(OFFLINE) {
                    state
                        .reach
                        .insert(id.to_owned(), Reach::Away(error.clone()));
                }
                self.change_computer(id, |c| c.error = Some(error));
            }
        }
    }

    fn joined(&mut self, result: Result<Computer, String>, back: Result<(), String>) {
        let state = &mut self.devices.computers;
        state.joining = false;
        let added = result.and_then(|computer| {
            let id = computer.id.clone();
            let old = state.add(computer).map_err(|e| e.to_string())?;
            Ok((id, old))
        });
        match added {
            Ok((id, old)) => {
                state.adding = false;
                state.code.clear();
                state.problem = None;
                state.reach.insert(id.clone(), Reach::Here(true));
                self.discard_profile(old);
                self.sync_computer(&id, Resolve::Stop);
                if let Some(store) = &self.store {
                    // The way back comes in where phones do.
                    self.devices.door = omarchycode_remote::door(store).unwrap_or_default();
                }
                if let Err(why) = back {
                    let name = self.computer_name(&id);
                    self.note = Some(format!("You can use {name} from here. {why}"));
                }
            }
            Err(error) => state.problem = Some(error),
        }
    }

    /// Delete a grant this app wrote. A file the person made stays.
    fn discard_profile(&mut self, path: Option<PathBuf>) {
        let Some((path, store)) = path.zip(self.store.as_ref()) else {
            return;
        };
        if owned(store.directory(), &path)
            && let Err(error) = std::fs::remove_file(&path)
            && error.kind() != std::io::ErrorKind::NotFound
        {
            self.note = Some(format!("Could not delete an old pairing file. {error}"));
        }
    }

    fn left(&mut self, id: &str, told: bool) {
        let state = &mut self.devices.computers;
        let Some(computer) = state.get(id).cloned() else {
            return;
        };
        state.reach.remove(id);
        state.open = None;
        state.removing = None;
        state.conflict = state.conflict.take().filter(|(other, _)| other != id);
        if let Err(error) = state.change(|list| list.retain(|c| c.id != id)) {
            self.note = Some(format!("Could not save computers.json. {error}"));
            return;
        }
        self.discard_profile(Some(computer.path));
        let paired = format!("You can use {} from here.", computer.name);
        self.note.take_if(|note| note.starts_with(&paired));
        if let Some(store) = &self.store
            && let Err(error) = omarchycode_remote::forget_elsewhere(store, id)
        {
            self.note = Some(error.to_string());
        }
        self.data.elsewhere.retain(|e| e.device != id);
        if !told {
            self.note = Some(format!(
                "{} was removed here but could not be told. Revoke this computer there too.",
                computer.name
            ));
        }
    }

    /// Sync the computers set to sync by themselves.
    pub fn poll_computers(&mut self, tx: &mut Tx) -> bool {
        if self.reread_computers() {
            return true;
        }
        if !self.library_ui.interactive || !self.devices.computers.busy.is_empty() {
            return false;
        }
        match self.devices.computers.due(now()) {
            Err(None) => false,
            Err(Some(wait)) => {
                tx.wake_after(wait);
                false
            }
            Ok(id) => {
                // Another window may have synced it since this one last looked.
                self.load_computers();
                if self
                    .devices
                    .computers
                    .due(now())
                    .is_ok_and(|next| next == id)
                {
                    self.sync_computer(&id, Resolve::Stop);
                }
                true
            }
        }
    }
}

fn join_error(error: &anyhow::Error) -> String {
    let text = error.to_string();
    if text.contains("rejected this key") {
        "This code was already used or has expired. Make a new one on the other computer.".into()
    } else if text.contains("Expected a BooCode invitation") || text.contains("Invalid") {
        "That is not a pairing code. Copy it again from Settings, Sharing & access on the other computer.".into()
    } else if text.contains("Scan another") {
        "Use a code for adding a computer, made on another computer than this one.".into()
    } else {
        explain(&text)
    }
}

impl Computers {
    fn waiting(&mut self, ids: Vec<String>) {
        for id in ids.into_iter().take(MOST) {
            if !self.queue.contains(&id) {
                self.queue.push_back(id);
            }
        }
    }

    fn next_waiting(&mut self) -> Option<String> {
        self.queue.pop_front()
    }

    /// Two made-up computers for the render check.
    pub fn sample(&mut self) {
        let computer = |id: &str, name: &str, minutes: i64| Computer {
            id: id.into(),
            name: name.into(),
            local: format!("https://{id}.local"),
            synced: Some(now().saturating_sub(minutes.saturating_mul(60))),
            ..Computer::default()
        };
        let mut desk = computer("desk", "Desk", 4);
        desk.auto = true;
        desk.fallback = Some("https://desk.example.com".into());
        let mut laptop = computer("laptop", "Laptop", 60 * 26);
        let error = explain("error sending request");
        laptop.error = Some(error.clone());
        self.list = vec![desk, laptop];
        self.busy.clear();
        self.reach = [
            ("desk".into(), Reach::Here(true)),
            ("laptop".into(), Reach::Away(error)),
        ]
        .into();
    }

    /// Whether every paired computer that was asked answered. `None` before that.
    pub fn healthy(&self) -> Option<bool> {
        if self.list.iter().any(|c| c.error.is_some()) {
            return Some(false);
        }
        let known: Vec<_> = self
            .list
            .iter()
            .filter_map(|c| self.reach.get(&c.id))
            .collect();
        (!known.is_empty()).then(|| known.iter().all(|r| matches!(r, Reach::Here(_))))
    }

    #[cfg(test)]
    pub fn idle(&self) -> bool {
        self.busy.is_empty() && self.queue.is_empty()
    }
}

#[cfg(test)]
mod tests;
