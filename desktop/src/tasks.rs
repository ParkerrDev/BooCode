//! The task list a thread's agent and the person share: a card over the
//! prompt until all of it is done, and the project's page with its goals and
//! everything it finished.
mod button;
mod page;
#[cfg(test)]
mod tests;
mod view;

use crate::{Action, Event, Panel, Studio, worker::Change};
use omarchycode::tasks::{By, Edit, GO_ON, New, Overview, Place, Rules, State as Stage, Task};
use rune::{TextEdit, Tx};
use std::{collections::BTreeSet, time::Duration};

pub const ADD: &str = "task-add";
pub const ADD_GOAL: &str = "task-goal-add";
const TITLE: &str = "task-title";
/// How tall one task is.
const ROW: f32 = 28.;

#[derive(Clone, Copy, Debug)]
pub enum Input {
    /// Fold or unfold a thread's list.
    Fold(i64),
    /// Open or close the list at a thread's top right.
    Popup(u8),
    /// Show a task's details and open them for writing, or close them.
    Open(i64),
    Set(i64, Stage),
    Remove(i64),
    Add(i64),
    AddGoal(i64),
    Away(i64),
    /// The project's page.
    Page,
    Rules(Rules),
}

/// What a press on the list writes.
#[derive(Clone, Debug)]
pub enum Op {
    Add(Place, String),
    Edit(Edit),
    Away(i64),
    Rules(Rules),
}

impl Op {
    pub fn apply(self, store: &omarchycode::Store) -> omarchycode::Result<()> {
        match self {
            Self::Add(place, title) => {
                let task = New {
                    title,
                    ..New::default()
                };
                store.add_tasks(place, &[task], By::Person).map(drop)
            }
            Self::Edit(edit) => store.edit_tasks(&[edit], By::Person),
            Self::Away(thread) => store.put_tasks_away(thread),
            Self::Rules(rules) => store.set_task_rules(rules),
        }
    }
}

struct Writing {
    id: i64,
    title: TextEdit,
    detail: TextEdit,
}

#[derive(Default)]
pub struct State {
    folded: BTreeSet<i64>,
    /// The pane whose button has its list open.
    popup: Option<u8>,
    writing: Option<Writing>,
    new: TextEdit,
    new_goal: TextEdit,
    find: TextEdit,
    /// The project whose page was read.
    page: Option<(i64, Overview)>,
    /// The project the page shows, when it is not the open thread's.
    shown: Option<i64>,
    asked: Option<i64>,
    wait: Option<std::time::Instant>,
}

impl State {
    /// The workspace changed, so the page is read again.
    pub fn stale(&mut self) {
        self.asked = None;
    }

    pub fn look_at(&mut self, project: i64) {
        self.shown = Some(project);
    }
}

impl Studio {
    /// The project the tasks page is about.
    pub(crate) fn task_project(&self) -> i64 {
        self.tasks.shown.unwrap_or(self.active.target.project)
    }

    pub fn task_input(&mut self, input: Input, tx: &mut Tx) {
        match input {
            Input::Fold(thread) => {
                self.keep_writing();
                if !self.tasks.folded.remove(&thread) {
                    self.tasks.folded.insert(thread);
                }
            }
            Input::Popup(pane) => {
                let open = self.tasks.popup == Some(pane);
                self.close_menus();
                if !open {
                    self.activate(pane);
                    self.keep_writing();
                    self.tasks.popup = Some(pane);
                    tx.focus(ADD, true);
                }
            }
            Input::Open(id) => self.open_task(id, tx),
            Input::Set(id, state) => self.write_task(Op::Edit(Edit {
                id,
                state: Some(state),
                ..Edit::default()
            })),
            Input::Remove(id) => {
                if self.tasks.writing.as_ref().is_some_and(|w| w.id == id) {
                    self.tasks.writing = None;
                }
                self.write_task(Op::Edit(Edit {
                    id,
                    remove: true,
                    ..Edit::default()
                }));
            }
            Input::Add(thread) => {
                let title = self.tasks.new.text.trim().to_owned();
                self.tasks.new.clear();
                if !title.is_empty() {
                    self.write_task(Op::Add(Place::Thread(thread), title));
                }
            }
            Input::AddGoal(project) => {
                let title = self.tasks.new_goal.text.trim().to_owned();
                self.tasks.new_goal.clear();
                if !title.is_empty() {
                    self.write_task(Op::Add(Place::Goals(project), title));
                }
            }
            Input::Away(thread) => self.write_task(Op::Away(thread)),
            Input::Page => {
                self.keep_writing();
                self.tasks.popup = None;
                self.tasks.find.clear();
                self.act(Action::Page(Panel::Tasks), tx);
            }
            Input::Rules(rules) => self.write_task(Op::Rules(rules)),
        }
    }

    fn write_task(&mut self, op: Op) {
        self.write(Change::Task(op));
    }

    fn open_task(&mut self, id: i64, tx: &mut Tx) {
        let open = self.tasks.writing.as_ref().is_some_and(|w| w.id == id);
        self.keep_writing();
        if open {
            return;
        }
        if let Some(task) = self.task(id) {
            self.tasks.writing = Some(Writing {
                id,
                title: TextEdit::new(task.title.clone()),
                detail: TextEdit::new(task.detail.clone()),
            });
            tx.focus(TITLE, true);
        }
    }

    fn task(&self, id: i64) -> Option<&Task> {
        let page = self.tasks.page.iter().map(|(_, all)| all);
        self.data
            .tasks
            .values()
            .flatten()
            .chain(page.flat_map(|p| p.goals.iter().chain(&p.open).chain(&p.done)))
            .find(|t| t.id == id)
    }

    /// Closes the open details and saves what was changed in them.
    pub(crate) fn keep_writing(&mut self) {
        let Some(w) = self.tasks.writing.take() else {
            return;
        };
        let Some(task) = self.task(w.id) else { return };
        let (title, detail) = (w.title.text.trim(), w.detail.text.trim());
        let changed = |new: &str, old: &str| (new != old).then(|| new.to_owned());
        let edit = Edit {
            id: w.id,
            // Without a title it keeps the one it had.
            title: changed(title, &task.title).filter(|t| !t.is_empty()),
            detail: changed(detail, &task.detail),
            ..Edit::default()
        };
        if edit.title.is_some() || edit.detail.is_some() {
            self.write_task(Op::Edit(edit));
        }
    }

    /// Reads the project's page again whenever the workspace was read.
    pub(crate) fn sync_task_page(&mut self) -> bool {
        if self.panel != Some(Panel::Tasks) {
            self.tasks.asked = None;
            self.tasks.shown = None;
            return false;
        }
        let project = self.task_project();
        if self.tasks.asked == Some(project) {
            return false;
        }
        self.tasks.asked = Some(project);
        let Some(worker) = &self.worker else {
            return false;
        };
        let task = worker.task(move |store| match store.project_tasks(project) {
            Ok(all) => Event::Tasks(project, Box::new(all)),
            Err(e) => Event::Failed(e.to_string()),
        });
        if let Err(e) = task {
            self.note = Some(e.to_string());
        }
        false
    }

    pub(crate) fn tasks_read(&mut self, project: i64, all: Overview) {
        self.tasks.page = Some((project, all));
    }

    /// Sends threads on whose list is not done. A queued message goes first.
    pub(crate) fn drive_tasks(&mut self, tx: &mut Tx) -> bool {
        const EVERY: Duration = Duration::from_secs(1);
        if self.worker.is_none() || self.pending.quit || self.jobs.len() >= 16 {
            return false;
        }
        let open = |t: &Task| matches!(t.state, Stage::Todo | Stage::Doing);
        let waiting = self.data.task_rules.go_on
            && self
                .data
                .tasks
                .iter()
                .any(|(id, list)| !self.jobs.contains_key(id) && list.iter().any(open));
        let now = std::time::Instant::now();
        if !waiting || self.tasks.wait.is_some_and(|until| until > now) {
            return false;
        }
        self.tasks.wait = now.checked_add(EVERY);
        let Some(due) = self.store.as_ref().and_then(|s| s.due_tasks().ok()) else {
            return false;
        };
        let mut started = false;
        for id in due {
            if !self.jobs.contains_key(&id) && self.queue_slot(id).is_none() {
                started |= self.next_task_turn(id);
            }
        }
        if !self.data.tasks.is_empty() {
            tx.wake_after(EVERY);
        }
        started
    }

    fn next_task_turn(&mut self, id: i64) -> bool {
        let (Some(store), Some(worker)) = (&self.store, &self.worker) else {
            return false;
        };
        let start = || -> omarchycode::Result<Option<crate::worker::Job>> {
            let provider = store.thread_by_id(id)?.provider;
            let target = store.delivery_target(id, &provider)?;
            if !store.claim_tasks(id)? {
                return Ok(None);
            }
            let prompt = crate::worker::Submission::plain(GO_ON.into(), target);
            let mut job = worker.run(id, prompt)?;
            job.dispatch();
            Ok(Some(job))
        };
        match start() {
            Ok(Some(job)) => {
                self.jobs.insert(id, job);
                self.find.invalidate(id);
                true
            }
            Ok(None) => false,
            Err(error) => {
                // Said once: the list waits for the person after this.
                let _held = store.hold_tasks(id);
                self.note = Some(format!("The task list waits. {error}"));
                false
            }
        }
    }
}
