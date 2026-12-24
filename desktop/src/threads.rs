//! What can be done with a thread or project from the sidebar, as in T3 Code:
//! snooze, settle, rename, group, move, archive and delete.
mod away;
mod cards;
pub mod clock;
mod dialog;
mod menu;
pub mod projects;
mod rows;

pub use cards::GAP;
pub use rows::Tone;

use crate::{Action, Change, Event, Panel, Studio, Target, worker::App};
use dialog::Asked;
use omarchycode::{
    Store,
    threads::{Before, Facts, Mark, Moved},
};
use rune::{Key, KeyEvent, TextEdit, Tx};
use std::{
    collections::BTreeSet,
    time::{Duration, Instant},
};

/// How long the sidebar offers to undo a change.
const UNDO: Duration = Duration::from_secs(8);
/// How long a delete waits for a running agent to stop.
const STOPPING: Duration = Duration::from_secs(20);

/// A part of the thread menu that opens beside it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sub {
    Snooze,
    Organize,
    Move,
    Copy,
    Open,
}

/// Threads kept out of the main list, each behind its own heading.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Shelf {
    Snoozed,
    Settled,
    Archived,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Text {
    Id,
    Branch,
    Path,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Field {
    Title,
    Group,
}

#[derive(Clone, Copy, Debug)]
pub enum Input {
    Sub(Option<Sub>),
    Mark(i64, Mark),
    Edit(i64, Field),
    /// Renames the open thread where the toolbar shows its title.
    EditHere(i64),
    Commit,
    Cancel,
    Ungroup(i64),
    Move(i64, i64),
    Beside(i64),
    Fork(i64),
    HandOff(i64),
    Stop(i64),
    Copy(i64, Text),
    OpenIn(i64, bool),
    Ask(i64),
    Delete(i64),
    Shelf(Shelf),
    Undo,
    Project(Option<i64>),
    ProjectPath(i64),
    /// The project's tasks, on their page.
    ProjectTasks(i64),
    /// Opens a project's folder in the terminal, or else in T3 Code.
    ProjectIn(i64, bool),
    ProjectSettings(i64),
    AskProject(i64),
    AskEmpty,
    RemoveProject(i64),
    RemoveEmpty,
    /// Shows or folds the projects without a thread in the list.
    Others,
    NewIn(i64),
    RenameProject(i64),
    CommitProject,
    /// A thread outside every project.
    Scratch,
    /// Opens a draft without a thread, by its place among those left behind.
    Draft(usize),
    DropDraft(usize),
    /// Puts the cursor in the sidebar's search box.
    Search,
    SearchClear,
    /// Shows or folds another computer's threads.
    Device(usize),
    /// A thread on another computer: which computer, and which of its threads.
    Away(usize, usize),
}

struct Undo {
    thread: i64,
    title: String,
    label: &'static str,
    before: Before,
    until: Instant,
}

pub struct Editing {
    pub thread: i64,
    pub field: Field,
    pub text: TextEdit,
    /// In the toolbar, not in the list.
    pub header: bool,
}

/// A name opened for writing, selected whole so typing replaces it.
fn chosen(name: String) -> TextEdit {
    let mut text = TextEdit::new(name);
    text.anchor = 0;
    text.focus = text.text.len();
    text.focused = true;
    text
}

#[derive(Default)]
pub struct State {
    sub: Option<Sub>,
    project: Option<i64>,
    pub editing: Option<Editing>,
    pub renaming: Option<projects::Renaming>,
    /// Computers whose threads are folded away.
    pub folded: BTreeSet<String>,
    pub marks: projects::Marks,
    asked: Option<Asked>,
    undo: Option<Undo>,
    shelves: BTreeSet<Shelf>,
    /// The projects without a thread are listed too.
    pub others: bool,
    /// Deleted once its agent stops.
    stopping: Option<(i64, Instant)>,
    /// Marked unread by hand while open, so it stays unread until the next visit.
    kept: BTreeSet<i64>,
    /// The time the rows were last drawn for.
    pub now: i64,
}

#[derive(Debug)]
pub enum Reply {
    Marked(i64, Mark, Before),
    Deleted(i64),
    Removed(String),
    Done,
    /// The move waits for the agent that is working in the thread.
    Later,
    /// Icons found in project folders.
    Marks(projects::Found),
    /// A blank thread went, or turned out not to be blank.
    Discarded(i64, bool),
    Failed(String),
}

fn label(mark: Mark) -> Option<&'static str> {
    match mark {
        Mark::Settle(true) => Some("Settled"),
        Mark::Snooze(_) => Some("Snoozed"),
        Mark::Archive(true) => Some("Archived"),
        _ => None,
    }
}

impl Studio {
    pub fn facts(&self, thread: i64) -> Option<&Facts> {
        self.data.sidebar.threads.get(&thread)
    }

    /// The moment the sidebar shows, which its clock moves forward.
    pub fn now(&self) -> i64 {
        if self.threads.now == 0 {
            clock::unix()
        } else {
            self.threads.now
        }
    }

    pub fn thread_running(&self, id: i64) -> bool {
        self.jobs.contains_key(&id) || self.thread(id).is_some_and(|t| t.status == "running")
    }

    fn thread_task(
        &mut self,
        op: impl FnOnce(&Store) -> omarchycode::Result<Reply> + Send + 'static,
    ) {
        let Some(worker) = &self.worker else { return };
        let sent = worker.task(move |store| {
            Event::Thread(op(store).unwrap_or_else(|e| Reply::Failed(e.to_string())))
        });
        if let Err(e) = sent {
            self.note = Some(e.to_string());
        }
    }

    pub fn thread_input(&mut self, input: Input, tx: &mut Tx) {
        if let Input::Sub(sub) = input {
            self.threads.sub = sub;
            return;
        }
        // A field also saves as it loses focus to a menu, which then stays open.
        if !matches!(input, Input::Commit | Input::CommitProject) {
            self.close_thread_menus();
        }
        match input {
            Input::Search => self.open_thread_search(tx),
            Input::SearchClear => self.clear_thread_search(tx),
            Input::Project(open) => self.threads.project = open,
            Input::ProjectPath(_)
            | Input::ProjectTasks(_)
            | Input::ProjectIn(..)
            | Input::ProjectSettings(_)
            | Input::AskProject(_)
            | Input::AskEmpty
            | Input::RemoveProject(_)
            | Input::RemoveEmpty
            | Input::Others
            | Input::RenameProject(_)
            | Input::CommitProject
            | Input::Scratch
            | Input::Device(_)
            | Input::Away(..)
            | Input::NewIn(_) => self.project_input(input, tx),
            Input::Draft(at) => self.open_draft(at, tx),
            Input::DropDraft(at) => self.drop_draft(at),
            Input::Sub(_) | Input::Cancel => {
                self.threads.editing = None;
                self.threads.asked = None;
            }
            Input::Mark(id, mark) => self.mark(id, mark),
            Input::Edit(id, field) => self.edit_thread(id, field, false, tx),
            Input::EditHere(id) => self.edit_thread(id, Field::Title, true, tx),
            Input::Commit => self.commit_edit(),
            Input::Ungroup(id) => self.thread_task(move |s| {
                s.group_thread(id, None)?;
                Ok(Reply::Done)
            }),
            Input::Move(id, project) => self.move_to(id, project),
            Input::Beside(id) => self.open_beside(id, tx),
            Input::Fork(id) => self.write(Change::Snapshot(id, None)),
            Input::HandOff(id) => {
                self.open_thread(id, tx);
                self.show(Panel::Picker, tx);
            }
            Input::Stop(id) => self.stop_thread(id),
            Input::Copy(id, what) => self.copy_fact(id, what, tx),
            Input::OpenIn(id, terminal) => self.open_folder(id, terminal),
            Input::Ask(id) => self.ask_delete(id, tx),
            Input::Delete(id) => self.delete_asked(id),
            Input::Shelf(fold) => {
                if !self.threads.shelves.remove(&fold) {
                    self.threads.shelves.insert(fold);
                }
            }
            Input::Undo => self.undo_mark(),
        }
    }

    fn project_input(&mut self, input: Input, tx: &mut Tx) {
        match input {
            Input::ProjectTasks(id) => {
                self.close_thread_menus();
                self.act(Action::Page(crate::Panel::Tasks), tx);
                self.tasks.look_at(id);
            }
            Input::ProjectPath(id) => {
                let path = self.project_root(id);
                self.copy_text(path, "Path copied", tx);
            }
            Input::ProjectIn(id, terminal) => {
                if let Some(root) = self.project_root(id) {
                    self.launch_in(id, root, terminal);
                }
            }
            Input::ProjectSettings(id) => {
                self.act(Action::Library(crate::library::Input::Project(id)), tx);
            }
            Input::NewIn(id) => self.select(Target::blank(id), tx),
            Input::RenameProject(id) => self.rename_project(id, tx),
            Input::CommitProject => self.commit_project(),
            Input::Scratch => self.new_scratch(tx),
            Input::Device(at) => self.fold_device(at),
            Input::Away(at, thread) => self.away_pressed(at, thread, tx),
            Input::Others => self.threads.others = !self.threads.others,
            Input::AskProject(id) => self.ask_project(id, tx),
            Input::AskEmpty => {
                self.threads.asked = Some(Asked::empty(self.empty_projects()));
                tx.focus("thread-delete-confirm", false);
            }
            Input::RemoveProject(_) | Input::RemoveEmpty => self.remove_projects(input),
            _ => (),
        }
    }

    pub fn toggle_thread_menu(&mut self, open: Option<i64>) {
        let next = open.filter(|id| self.references.menu != Some(*id));
        self.close_thread_menus();
        self.references.menu = next;
    }

    pub fn close_thread_menus(&mut self) {
        self.references.menu = None;
        self.threads.sub = None;
        self.threads.project = None;
        self.top.menu = None;
    }

    fn mark(&mut self, id: i64, mark: Mark) {
        match mark {
            Mark::Unread(true) => {
                self.threads.kept.insert(id);
            }
            Mark::Unread(false) => {
                self.threads.kept.remove(&id);
            }
            _ => (),
        }
        self.thread_task(move |s| Ok(Reply::Marked(id, mark, s.mark_thread(id, mark)?)));
    }

    fn undo_mark(&mut self) {
        let Some(undo) = self.threads.undo.take() else {
            return;
        };
        self.thread_task(move |s| {
            s.restore_thread(undo.thread, &undo.before)?;
            Ok(Reply::Done)
        });
    }

    fn edit_thread(&mut self, id: i64, field: Field, header: bool, tx: &mut Tx) {
        let text = match field {
            Field::Title => self.thread(id).map(|t| t.title.clone()),
            Field::Group => self.data.groups.get(&id).cloned(),
        };
        if !header {
            self.reveal(id);
        }
        self.threads.editing = Some(Editing {
            thread: id,
            field,
            text: chosen(text.unwrap_or_default()),
            header,
        });
        tx.focus("thread-edit", false);
    }

    /// Unfolds whatever hides a thread's row.
    fn reveal(&mut self, id: i64) {
        let Some(t) = self.thread(id) else { return };
        let (project, hidden) = (t.project, self.shelf_of(t));
        self.collapsed.remove(&project);
        self.threads.shelves.extend(hidden);
    }

    fn commit_edit(&mut self) {
        let Some(edit) = self.threads.editing.take() else {
            return;
        };
        let (id, value) = (edit.thread, edit.text.text.trim().to_owned());
        match edit.field {
            Field::Title => {
                // As in T3 Code, an empty or unchanged title is no change.
                if value.is_empty() || self.thread(id).is_some_and(|t| t.title == value) {
                    return;
                }
                self.thread_task(move |s| {
                    s.rename_thread(id, &value)?;
                    Ok(Reply::Done)
                });
            }
            Field::Group => self.thread_task(move |s| {
                s.group_thread(id, (!value.is_empty()).then_some(value.as_str()))?;
                Ok(Reply::Done)
            }),
        }
    }

    fn move_to(&mut self, id: i64, project: i64) {
        self.thread_task(move |s| {
            Ok(match s.move_thread(id, project)? {
                Moved::Now => Reply::Done,
                Moved::WhenDone => Reply::Later,
            })
        });
    }

    fn open_thread(&mut self, id: i64, tx: &mut Tx) {
        if let Some(project) = self.thread(id).map(|t| t.project) {
            let target = Target {
                project,
                thread: Some(id),
                parent: None,
            };
            self.select(target, tx);
        }
    }

    /// Opens the thread in a free pane, next to what is on screen.
    fn open_beside(&mut self, id: i64, tx: &mut Tx) {
        let shown = self.panes().any(|p| p.target.thread == Some(id));
        match self.thread(id).cloned() {
            Some(t) if !shown && self.panel.is_none() => {
                self.open_child(t, tx);
                self.refresh();
            }
            _ => self.open_thread(id, tx),
        }
    }

    fn stop_thread(&mut self, id: i64) {
        if let Some(job) = self.jobs.get(&id) {
            job.stop();
            return;
        }
        self.thread_task(move |s| {
            s.stop_thread(id)?;
            Ok(Reply::Done)
        });
    }

    pub fn project_root(&self, id: i64) -> Option<String> {
        let project = self.data.overview.projects.iter().find(|p| p.id == id)?;
        project.roots.first().cloned()
    }

    /// The folder a thread works in: its own, or its project's first.
    pub fn thread_root(&self, id: i64) -> Option<String> {
        let thread = self.thread(id)?;
        thread
            .folder
            .clone()
            .or_else(|| self.project_root(thread.project))
    }

    pub fn thread_place(&self, id: i64) -> Option<&omarchycode::threads::Place> {
        self.data.sidebar.places.get(&self.thread_root(id)?)
    }

    fn copy_text(&mut self, value: Option<String>, done: &'static str, tx: &mut Tx) {
        let Some(value) = value else { return };
        tx.copy(value);
        self.note = Some(done.into());
        tx.announce(done, rune::LiveRegion::Polite);
    }

    fn copy_fact(&mut self, id: i64, what: Text, tx: &mut Tx) {
        let (value, done) = match what {
            Text::Id => (Some(id.to_string()), "Thread ID copied"),
            Text::Branch => (
                self.thread_place(id).map(|p| p.branch.clone()),
                "Branch copied",
            ),
            Text::Path => (self.thread_root(id), "Path copied"),
        };
        self.copy_text(value, done, tx);
    }

    fn open_folder(&mut self, id: i64, terminal: bool) {
        let Some((project, root)) = self.thread(id).map(|t| t.project).zip(self.thread_root(id))
        else {
            return;
        };
        self.launch_in(project, root, terminal);
    }

    fn launch_in(&mut self, project: i64, root: String, terminal: bool) {
        let app = if terminal { App::Terminal } else { App::T3 };
        self.write(Change::Launch(app, project, root));
    }

    fn ask_delete(&mut self, id: i64, tx: &mut Tx) {
        let Some(store) = &self.store else { return };
        match store.removal(id) {
            Ok(removal) => {
                let title = self
                    .thread(id)
                    .map_or_default(|t| self.display_title(t).to_owned());
                let queued = self
                    .panes()
                    .chain(&self.drafts)
                    .filter(|p| p.target.thread == Some(id))
                    .map(|p| u32::try_from(p.queue.len()).unwrap_or(u32::MAX))
                    .fold(0, u32::saturating_add);
                self.threads.asked = Some(Asked::thread(id, &title, &removal, queued));
                tx.focus("thread-delete-confirm", false);
            }
            Err(e) => self.note = Some(e.to_string()),
        }
    }

    /// How many projects have never held a thread that is still here.
    pub fn empty_projects(&self) -> usize {
        let all = &self.data.overview;
        let open = self.active.target.project;
        all.projects
            .iter()
            .filter(|p| p.id != open)
            .filter(|p| !all.threads.iter().any(|t| t.project == p.id))
            .count()
    }

    fn ask_project(&mut self, id: i64, tx: &mut Tx) {
        let Some(store) = &self.store else { return };
        match store.project_removal(id) {
            Ok(removal) => {
                let projects = &self.data.overview.projects;
                let name = projects
                    .iter()
                    .find(|p| p.id == id)
                    .map_or_default(|p| p.name.clone());
                self.threads.asked = Some(Asked::project(id, &name, removal));
                tx.focus("thread-delete-confirm", false);
            }
            Err(e) => self.note = Some(e.to_string()),
        }
    }

    /// Removes what the open question named, and nothing without one.
    fn remove_projects(&mut self, input: Input) {
        let asked = self.threads.asked.take().map(|a| a.confirm);
        match (asked, input) {
            (Some(Input::RemoveProject(asked)), Input::RemoveProject(id)) if asked == id => {
                self.thread_task(move |s| {
                    s.remove_project(id)?;
                    Ok(Reply::Removed("Project removed".into()))
                });
            }
            (Some(Input::RemoveEmpty), Input::RemoveEmpty) => {
                let open = self.active.target.project;
                self.thread_task(move |s| {
                    let count = s.remove_empty_projects(open)?;
                    Ok(Reply::Removed(format!("{count} projects removed")))
                });
            }
            _ => (),
        }
    }

    /// Lets go of everything shown from a project that was just removed.
    fn close_removed(&mut self) {
        let Some(overview) = self.store.as_ref().and_then(|s| s.snapshot().ok()) else {
            return;
        };
        let away = self.data.copies.projects.clone();
        let known = |id: i64| overview.projects.iter().chain(&away).any(|p| p.id == id);
        let gone: Vec<i64> = self
            .data
            .overview
            .threads
            .iter()
            .filter(|t| !known(t.project))
            .map(|t| t.id)
            .collect();
        for id in gone {
            self.leave_deleted(id);
        }
        if self.panel == Some(Panel::Manage) {
            self.panel = None;
        }
        self.data.overview.threads.retain(|t| known(t.project));
        self.data.overview.projects = overview.projects;
        self.rehome();
    }

    /// Panes and drafts of a project that is gone go to the first one left.
    fn rehome(&mut self) {
        let own = self.data.overview.projects.iter();
        let away = self.data.copies.projects.iter();
        let known: BTreeSet<i64> = own.chain(away).map(|p| p.id).collect();
        let Some(first) = self.data.overview.projects.first().map(|p| p.id) else {
            return;
        };
        self.drafts.retain(|p| known.contains(&p.target.project));
        for number in crate::layout::SLOTS {
            if let Some(pane) = self.pane_mut(number)
                && !known.contains(&pane.target.project)
            {
                pane.target = Target::blank(first);
            }
        }
    }

    /// Stops the agent first when one is running, then deletes.
    fn delete_asked(&mut self, id: i64) {
        let asked = self.threads.asked.take().map(|a| a.confirm);
        if !matches!(asked, Some(Input::Delete(thread)) if thread == id) {
            return;
        }
        if self.thread_running(id) {
            self.stop_thread(id);
            self.threads.stopping = Instant::now().checked_add(STOPPING).map(|end| (id, end));
        } else {
            self.delete_now(id);
        }
    }

    fn delete_now(&mut self, id: i64) {
        self.thread_task(move |s| {
            s.delete_thread(id)?;
            Ok(Reply::Deleted(id))
        });
    }

    pub fn thread_reply(&mut self, reply: Reply, tx: &mut Tx) {
        match reply {
            Reply::Marked(id, mark, before) => self.offer_undo(id, mark, before, tx),
            Reply::Deleted(id) => {
                self.data.overview.threads.retain(|t| t.id != id);
                self.leave_deleted(id);
                self.persist();
                tx.announce("Thread deleted", rune::LiveRegion::Polite);
                if let Err(e) = self.save_workspace() {
                    self.note = Some(e.to_string());
                }
            }
            Reply::Removed(said) => {
                self.close_removed();
                self.persist();
                tx.announce(said, rune::LiveRegion::Polite);
                if let Err(e) = self.save_workspace() {
                    self.note = Some(e.to_string());
                }
            }
            Reply::Marks(found) => {
                self.threads.marks.keep(found);
                return;
            }
            Reply::Discarded(id, gone) => {
                if !gone {
                    return;
                }
                // A list read before it went may still arrive, so read again.
                self.data.overview.threads.retain(|t| t.id != id);
            }
            Reply::Done => (),
            Reply::Later => {
                self.note = Some("The thread moves once its agent finishes.".into());
            }
            Reply::Failed(error) => self.note = Some(error),
        }
        self.refresh();
    }

    fn offer_undo(&mut self, id: i64, mark: Mark, before: Before, tx: &mut Tx) {
        let Some(label) = label(mark) else { return };
        let title = self
            .thread(id)
            .map_or_default(|t| self.display_title(t).to_owned());
        self.threads.undo = Instant::now().checked_add(UNDO).map(|until| Undo {
            thread: id,
            title,
            label,
            before,
            until,
        });
        tx.wake_after(UNDO);
        tx.announce(label, rune::LiveRegion::Polite);
    }

    /// Panes and saved drafts let go of a deleted thread. A pane keeps the
    /// text being written, which then starts a new thread.
    pub fn leave_deleted(&mut self, id: i64) {
        self.drafts.retain(|p| p.target.thread != Some(id));
        let shown = self.panes().find(|p| p.target.thread == Some(id));
        let blank = shown.map(|p| self.blank_here(p.target.project));
        for number in crate::layout::SLOTS {
            let Some(pane) = self.pane_mut(number) else {
                continue;
            };
            if pane.target.parent == Some(id) {
                pane.target.parent = None;
            }
            if pane.target.thread == Some(id)
                && let Some(blank) = blank
            {
                pane.target = blank;
                pane.queue = crate::outbox::Queue::default();
                pane.quotes.clear();
            }
        }
        self.reports.remove(&id);
        self.reading.remove(&id);
        self.data.histories.remove(&id);
        if self.find.open_in(Some(id)) {
            self.find.cancel();
        }
    }

    /// A thread left without a word in it goes with the pane that showed it.
    pub fn discard_left(&mut self, pane: &crate::Pane) {
        let blank = pane
            .target
            .thread
            .and_then(|id| self.thread(id))
            .filter(|t| t.status == "idle" && t.title == "New thread")
            .map(|t| t.id)
            .filter(|id| !self.jobs.contains_key(id));
        if let Some(id) = blank {
            // The store looks again, and keeps a thread that holds anything.
            self.thread_task(move |s| Ok(Reply::Discarded(id, s.discard_blank(id)?)));
        }
    }

    /// Clears out blank threads earlier windows left behind.
    pub fn sweep_blanks(&mut self) {
        if self.session.as_ref().is_some_and(|s| s.primary) {
            self.thread_task(|s| {
                s.discard_blanks()?;
                Ok(Reply::Done)
            });
        }
    }

    /// Another window or the terminal may have deleted a thread shown here.
    pub fn leave_missing(&mut self) {
        let Some(store) = &self.store else { return };
        let gone: Vec<i64> = self
            .ids()
            .into_iter()
            .filter(|id| !self.data.overview.threads.iter().any(|t| t.id == *id))
            .filter(|id| store.thread_deleted(*id).unwrap_or(false))
            .collect();
        for id in gone.into_iter().take(crate::layout::SLOTS.len()) {
            self.leave_deleted(id);
            self.note = Some("That thread was deleted.".into());
        }
        self.rehome();
    }

    /// Reads threads as they come on screen, ends the undo offer, deletes a
    /// thread whose agent stopped and moves the sidebar's clock.
    pub fn poll_threads(&mut self, tx: &mut Tx) -> bool {
        let mut changed = self.read_visible();
        if let Some(undo) = &self.threads.undo
            && undo.until <= Instant::now()
        {
            self.threads.undo = None;
            changed = true;
        }
        if let Some((id, until)) = self.threads.stopping {
            if !self.thread_running(id) {
                self.threads.stopping = None;
                self.delete_now(id);
            } else if until <= Instant::now() {
                self.threads.stopping = None;
                self.note = Some("The agent did not stop, so the thread was not deleted.".into());
            } else {
                tx.wake_after(Duration::from_millis(200));
            }
            changed = true;
        }
        self.tick_rows(tx) | changed
    }

    fn read_visible(&mut self) -> bool {
        let shown: BTreeSet<i64> = if self.expanded {
            self.active.target.thread.into_iter().collect()
        } else {
            self.ids().into_iter().collect()
        };
        self.threads.kept.retain(|id| shown.contains(id));
        let now = clock::unix();
        let mut changed = false;
        for id in shown {
            let Some(facts) = self.data.sidebar.threads.get_mut(&id) else {
                continue;
            };
            if !(facts.unread || facts.woke(now)) || self.threads.kept.contains(&id) {
                continue;
            }
            facts.unread = false;
            if facts.woke(now) {
                facts.snoozed = None;
            }
            changed = true;
            self.thread_task(move |s| {
                s.mark_thread(id, Mark::Unread(false))?;
                Ok(Reply::Done)
            });
        }
        changed
    }

    /// Every second while a turn is in its first minute, otherwise twice a minute.
    fn tick_rows(&mut self, tx: &mut Tx) -> bool {
        if !self.sidebar && self.panel.is_none() {
            return false;
        }
        let now = clock::unix();
        let fresh = |id: i64| {
            self.working_since(id)
                .is_none_or(|at| now.saturating_sub(at) < 60)
        };
        let live = self
            .data
            .overview
            .threads
            .iter()
            .take(256)
            .any(|t| self.thread_running(t.id) && fresh(t.id));
        let period: i64 = if live { 1 } else { 30 };
        tx.wake_after(Duration::from_secs(period.unsigned_abs()));
        let before = self.threads.now;
        if now.div_euclid(period) == before.div_euclid(period) {
            return false;
        }
        self.threads.now = now;
        true
    }

    /// Unix seconds when the thread's turn began.
    pub fn working_since(&self, id: i64) -> Option<i64> {
        if let Some(job) = self.jobs.get(&id) {
            let seconds = i64::try_from(job.live.seconds()).unwrap_or_default();
            return Some(clock::unix().saturating_sub(seconds));
        }
        self.facts(id)?.started.map(|ms| ms.div_euclid(1_000))
    }

    /// F2 and Delete on a focused row. T3 Code has only the first; Delete asks first.
    pub fn row_key(&mut self, id: i64, event: &KeyEvent, tx: &mut Tx) -> bool {
        // A thread on another computer is named and deleted there.
        if self.origin(id).is_some() {
            return false;
        }
        let input = match event.key {
            Key::Function(2) => Input::Edit(id, Field::Title),
            Key::Delete => Input::Ask(id),
            _ => return false,
        };
        self.act(Action::Thread(input), tx);
        true
    }

    /// The thread after or before the open one, newest first, around the end.
    pub fn neighbour(&self, next: bool) -> Option<Action> {
        let mut rows = self.recent_threads();
        if !next {
            rows.reverse();
        }
        let at = rows
            .iter()
            .position(|t| Some(t.id) == self.active.target.thread)
            .map_or(0, |at| at.saturating_add(1));
        let to = rows.get(at).or_else(|| rows.first())?;
        Some(Action::Select(omarchycode::Target {
            project: to.project,
            thread: Some(to.id),
            parent: None,
        }))
    }

    /// The open thread's own shortcuts: rename and settle.
    pub fn thread_shortcut(&self, command: &str) -> Option<Action> {
        let id = self.active.target.thread.filter(|_| self.panel.is_none())?;
        let input = match command {
            "rename" if self.origin(id).is_none() => Input::Edit(id, Field::Title),
            "settle" => Input::Mark(id, Mark::Settle(self.facts(id)?.settled.is_none())),
            _ => return None,
        };
        Some(Action::Thread(input))
    }
}

#[cfg(test)]
mod tests;
