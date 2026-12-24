//! The other computers this one syncs with, kept in `computers.json` beside
//! the workspace. The grants themselves stay in owner-only profile files.
use super::{Response, Studio};
use crate::{Action, Event, Panel, settings::replace};
use anyhow::{Result, ensure};
use omarchycode::Store;
use omarchycode_remote::{Conflict, Report, Resolve, SyncProfile};
use rune::{TextEdit, Tx};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    io::Read,
    path::{Path, PathBuf},
    sync::Arc,
    time::{Duration, Instant},
};

const FILE: &str = "computers.json";
const LIMIT: u64 = 256 * 1024;
const MOST: usize = 32;
/// How an unreachable computer's explanation starts.
pub const OFFLINE: &str = "It could not be reached.";
pub const SYNCING: &str = "Syncing…";
/// How often a computer set to sync by itself is synced.
pub const EVERY: Duration = Duration::from_mins(5);

#[derive(Clone, Debug, Default, Deserialize, PartialEq, Serialize)]
#[serde(default)]
pub struct Computer {
    /// Its workspace, which also names it across addresses.
    pub id: String,
    pub path: PathBuf,
    pub name: String,
    pub local: String,
    pub fallback: Option<String>,
    pub auto: bool,
    /// When it last synced, in Unix seconds.
    pub synced: Option<i64>,
    /// Why the last attempt failed, until one works.
    pub error: Option<String>,
}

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
    path: Option<PathBuf>,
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
    /// Whether the toolbar's list is open.
    pub menu: bool,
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
    Forget(String),
    Sync(String, Resolve),
    SyncAll,
    Check,
    Menu(bool),
    Manage,
}

pub enum Contact {
    Reached(Reach),
    Synced(Result<Report, Failure>),
    Joined(Result<Computer, String>),
    /// Whether the other computer was told, or why not.
    Left(Result<(), String>),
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
        "It could not be reached. Check that it is on, that its gateway is running, and that both are on the same network."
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

/// "desk" for `https://desk.local`, or the address itself.
fn name_of(local: &str) -> String {
    let host = local
        .split_once("://")
        .map_or(local, |(_, rest)| rest)
        .split(['/', ':'])
        .next()
        .unwrap_or(local);
    host.strip_suffix(".local").unwrap_or(host).to_owned()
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

fn read(path: &Path) -> Result<Vec<Computer>> {
    let file = match std::fs::File::open(path) {
        Ok(file) => file,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(e.into()),
    };
    let mut raw = String::new();
    file.take(LIMIT).read_to_string(&mut raw)?;
    let mut list: Vec<Computer> = serde_json::from_str(&raw)?;
    list.truncate(MOST);
    Ok(list)
}

/// The profile this app wrote, and so may delete.
fn owned(store: &Path, profile: &Path) -> bool {
    profile.parent() == Some(store.join("devices").as_path())
}

fn describe(path: PathBuf, profile: &SyncProfile) -> Computer {
    let (local, fallback) = profile.routes();
    Computer {
        id: profile.workspace().to_owned(),
        path,
        name: name_of(local),
        local: local.to_owned(),
        fallback: fallback.map(str::to_owned),
        ..Computer::default()
    }
}

fn join(store: &Store, code: &str) -> Result<Computer> {
    let dir = store.directory().join("devices");
    std::fs::create_dir_all(&dir)?;
    std::fs::set_permissions(&dir, std::os::unix::fs::PermissionsExt::from_mode(0o700))?;
    // Nanoseconds, so a second try right after the first gets its own file.
    let moment = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let path = dir.join(format!("{moment}-{}.json", std::process::id()));
    let profile = omarchycode_remote::join(store, code, &path)?;
    Ok(describe(path, &profile))
}

impl Computers {
    pub fn load(&mut self, folder: &Path) -> Result<()> {
        let path = folder.join(FILE);
        self.path = Some(path.clone());
        self.list = read(&path)?;
        Ok(())
    }

    /// Change the list as it is on disk now, so another window's edit survives.
    fn change(&mut self, edit: impl FnOnce(&mut Vec<Computer>)) -> Result<()> {
        if let Some(path) = self.path.clone() {
            self.list = read(&path)?;
            edit(&mut self.list);
            replace(&path, &serde_json::to_vec_pretty(&self.list)?)?;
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
    fn add(&mut self, mut next: Computer) -> Result<Option<PathBuf>> {
        let mut old = None;
        ensure!(
            self.list.len() < MOST || self.get(&next.id).is_some(),
            "Remove a computer before adding another."
        );
        self.change(|list| {
            if let Some(known) = list.iter_mut().find(|c| c.id == next.id) {
                old = Some(known.path.clone()).filter(|p| *p != next.path);
                next.name.clone_from(&known.name);
                next.auto = known.auto;
                next.synced = known.synced;
                *known = next;
            } else {
                list.push(next);
            }
        })?;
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
            Act::Forget(id) => self.forget_computer(id),
            Act::Sync(id, how) => self.sync_computer(&id, how),
            Act::SyncAll => {
                let ids: Vec<_> = state.list.iter().map(|c| c.id.clone()).collect();
                state.waiting(ids);
                self.sync_waiting();
            }
            Act::Check => self.check_computers(),
            Act::Manage => self.manage_computers(tx),
            Act::Menu(open) => {
                state.menu = open;
                if open {
                    self.check_computers();
                }
            }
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
            Contact::Joined(join(store, &code).map_err(|e| join_error(&e)))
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
                            .map(|profile| describe(path, &profile))
                            .map_err(|_| {
                                "Choose a private sync profile created by boocode remote pair."
                                    .to_owned()
                            });
                        s.contacted(String::new(), Contact::Joined(found));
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

    fn forget_computer(&mut self, id: String) {
        let ours = self
            .store
            .as_ref()
            .zip(self.devices.computers.get(&id))
            .is_some_and(|(store, c)| owned(store.directory(), &c.path));
        if !ours {
            self.contacted(id, Contact::Left(Ok(())));
            return;
        }
        self.profile_task(&id, "Removing…", |_, profile| {
            let told = profile.and_then(|p| p.leave()).map_err(|e| e.to_string());
            // Already revoked there, so there is nothing left to tell it.
            let gone = matches!(&told, Err(e) if e.contains("rejected this key"));
            Contact::Left(if gone { Ok(()) } else { told })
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
            Contact::Joined(result) => self.joined(result),
            Contact::Left(told) => self.left(&id, told.is_ok()),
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

    fn joined(&mut self, result: Result<Computer, String>) {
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
