//! T3 Code's composer menu: `@` files, folders, projects and threads, `/`
//! commands and skills, `$` or `:` skills, `#` pull requests.
mod items;
mod pick;
#[cfg(test)]
mod tests;
mod view;
pub use view::origin_badge;

use crate::{Event, Studio, worker};
use omarchycode::{
    abilities::Origin,
    github::forge,
    suggest::{Kind, Trigger, detect},
};
use rune::{Key, KeyEvent, TextEdit, Tx};
use std::time::{Duration, Instant};

/// How long a list from outside the app is used before it is read again.
const FRESH: Duration = Duration::from_secs(60);

/// A file or folder of the working folder.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    path: String,
    folder: bool,
}

/// What picking a row does.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum What {
    Path(String, bool),
    Thread(i64),
    Model,
    Secret,
    /// Go on until something is done.
    Goal,
    Side,
    Fork,
    Clear,
    Command(String),
    Skill(String, Origin),
    /// Ask for conversations to be grouped and renamed.
    Organize,
    Pull(String, forge::Phase),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Item {
    id: String,
    label: String,
    detail: String,
    what: What,
}

#[derive(Clone)]
pub enum Input {
    Pick(String),
    /// Put a skill into the prompt from another page.
    Skill(String),
}

/// The pull requests of a project, as of when they were read.
struct Pulls {
    project: i64,
    rows: Vec<forge::Item>,
    error: Option<String>,
    at: Instant,
}

/// Everything the rows depend on. They are made again only when it changes.
#[derive(Clone, PartialEq)]
struct Basis {
    trigger: Trigger,
    provider: String,
    thread: Option<i64>,
    revision: u64,
    abilities: u64,
}

#[derive(Default)]
pub struct State {
    root: Option<String>,
    entries: Vec<Entry>,
    reading: bool,
    pulls: Option<Pulls>,
    asking: bool,
    basis: Option<Basis>,
    items: Vec<Item>,
    /// The row under the keyboard, by id, so a list that grows keeps it.
    at: Option<String>,
    /// Where the mark whose menu was closed sits, so typing on keeps it closed.
    closed: Option<usize>,
    /// Counts what arrived from outside.
    revision: u64,
    /// The width of the composer the menu lies over.
    pub width: f32,
}

fn trigger(draft: &TextEdit) -> Option<Trigger> {
    if !draft.focused || draft.anchor != draft.focus {
        return None;
    }
    detect(&draft.text, draft.focus)
}

/// The files of a folder and the folders they stand in.
fn entries(files: Vec<String>) -> Vec<Entry> {
    let mut folders = std::collections::BTreeSet::new();
    for path in &files {
        let mut rest = path.as_str();
        for _ in 0..32 {
            let Some((folder, _)) = rest.rsplit_once('/') else {
                break;
            };
            if !folders.insert(folder.to_owned()) {
                break;
            }
            rest = folder;
        }
    }
    folders
        .into_iter()
        .map(|path| Entry { path, folder: true })
        .chain(files.into_iter().map(|path| Entry {
            path,
            folder: false,
        }))
        .collect()
}

impl Studio {
    /// The word being completed, when its menu shows.
    fn suggesting(&self) -> Option<&Trigger> {
        let basis = self.suggest.basis.as_ref()?;
        (self.panel.is_none() && self.suggest.closed != Some(basis.trigger.start))
            .then_some(&basis.trigger)
    }

    /// Follows the word at the caret, and reads what it needs from outside.
    pub fn sync_suggest(&mut self) {
        let Some(trigger) = trigger(&self.active.draft) else {
            self.suggest.closed = None;
            self.suggest.basis = None;
            self.suggest.items.clear();
            self.suggest.at = None;
            return;
        };
        if self.suggest.closed.is_some_and(|at| at != trigger.start) {
            self.suggest.closed = None;
        }
        match trigger.kind {
            Kind::Path => self.read_entries(),
            Kind::Pull => self.read_pulls(),
            Kind::Slash | Kind::Skill => self.ask_abilities(&self.active.provider.clone()),
        }
        let basis = Basis {
            provider: self.active.provider.clone(),
            thread: self.active.target.thread,
            revision: self.suggest.revision,
            abilities: self.abilities.revision,
            trigger,
        };
        if self.suggest.basis.as_ref() == Some(&basis) {
            return;
        }
        let moved = self
            .suggest
            .basis
            .as_ref()
            .is_none_or(|b| b.trigger != basis.trigger);
        self.suggest.items = self.suggestions(&basis.trigger);
        self.suggest.basis = Some(basis);
        let kept = self.suggest.at.as_ref();
        if moved || !self.suggest.items.iter().any(|i| Some(&i.id) == kept) {
            self.suggest.at = self.suggest.items.first().map(|i| i.id.clone());
        }
    }

    fn read_entries(&mut self) {
        let Some(root) = self.working_folder().map(str::to_owned) else {
            return;
        };
        if self.suggest.reading || self.suggest.root.as_ref() == Some(&root) {
            return;
        }
        let Some(worker) = &self.worker else { return };
        let folder = root.clone();
        let asked = worker.task(move |_| {
            let files = omarchycode::folder_files(std::path::Path::new(&folder));
            Event::Suggest(worker::Found::Files(
                folder,
                files.map(entries).map_err(|e| e.to_string()),
            ))
        });
        self.suggest.reading = asked.is_ok();
    }

    fn read_pulls(&mut self) {
        let project = self.active.target.project;
        let fresh = self
            .suggest
            .pulls
            .as_ref()
            .is_some_and(|p| p.project == project && p.at.elapsed() < FRESH);
        if fresh || self.suggest.asking || !self.library_ui.interactive {
            return;
        }
        let Some(worker) = &self.worker else { return };
        let scope = forge::Scope {
            standing: forge::Standing::All,
            order: forge::Order::Updated,
            project: Some(project),
            ..forge::Scope::new(forge::Kind::Pull)
        };
        let asked = worker.task(move |store| {
            let rows = store
                .forge_board(&scope, None)
                .map(|board| board.rows)
                .map_err(|e| e.to_string());
            Event::Suggest(worker::Found::Pulls(project, rows))
        });
        self.suggest.asking = asked.is_ok();
    }

    pub fn accept_suggest(&mut self, found: worker::Found) {
        match found {
            worker::Found::Files(root, files) => {
                self.suggest.reading = false;
                self.suggest.root = Some(root);
                self.suggest.entries = files.unwrap_or_else(|error| {
                    self.note = Some(format!("Could not list this folder's files. {error}"));
                    Vec::new()
                });
            }
            worker::Found::Pulls(project, rows) => {
                self.suggest.asking = false;
                let (rows, error) = match rows {
                    Ok(rows) => (rows, None),
                    Err(error) => (Vec::new(), Some(error)),
                };
                self.suggest.pulls = Some(Pulls {
                    project,
                    rows,
                    error,
                    at: Instant::now(),
                });
            }
        }
        self.suggest.revision = self.suggest.revision.saturating_add(1);
        self.sync_suggest();
    }

    /// Up, Down, Enter, Tab and Escape while the menu is open.
    pub fn suggest_key(&mut self, event: &KeyEvent, tx: &mut Tx) -> bool {
        self.sync_suggest();
        let Some(start) = self.suggesting().map(|t| t.start) else {
            return false;
        };
        let count = self.suggest.items.len();
        let now = self
            .suggest
            .items
            .iter()
            .position(|i| Some(&i.id) == self.suggest.at.as_ref());
        let next = match event.key {
            Key::Escape => {
                self.suggest.closed = Some(start);
                return true;
            }
            _ if count == 0 => return false,
            Key::Down => now.map_or(0, |i| i.saturating_add(1)),
            Key::Up => now
                .and_then(|i| i.checked_sub(1))
                .unwrap_or(count.saturating_sub(1)),
            Key::Enter | Key::Tab if !event.mods.shift && !event.mods.cmd => {
                let Some(id) = self.suggest.at.clone() else {
                    return false;
                };
                self.suggest_input(Input::Pick(id), tx);
                return true;
            }
            _ => return false,
        };
        let next = next.checked_rem(count).unwrap_or_default();
        self.suggest.at = self.suggest.items.get(next).map(|i| i.id.clone());
        if let Some(id) = &self.suggest.at {
            tx.scroll_into_view(view::row_key(id));
        }
        true
    }
}
