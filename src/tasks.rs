//! Tasks: the list an agent and the person share while a thread works, and
//! what a project has done and still wants.
//!
//! The agent writes its plan down with its own tools and marks each step. The
//! person can change the list at any time. Every answer of the tools is the
//! list as it is now, so the agent sees such a change with its next step,
//! without another prompt. When a turn ends before the list does, the app
//! that runs the thread sends it on.
mod run;
mod steps;
#[cfg(test)]
mod tests;

pub use run::{GO_ON, Rules};
pub(crate) use run::{begin, brief, changed, news, planned, settle};
pub(crate) use steps::Mirror;
pub use steps::Step;

use crate::{Error, Result, Store, check};
use rusqlite::{Connection, OptionalExtension, Row, params};
use serde::{Deserialize, Serialize};
use std::fmt::Write as _;

/// The longest title. More belongs in the details.
const TITLE: usize = 120;
const DETAIL: usize = 4_000;
/// Open tasks of one thread, and open goals of one project.
const MOST: usize = 100;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum State {
    Todo,
    Doing,
    /// Cannot go on without the person.
    Waiting,
    Done,
}

impl State {
    #[must_use]
    pub fn word(self) -> &'static str {
        match self {
            Self::Todo => "todo",
            Self::Doing => "doing",
            Self::Waiting => "waiting",
            Self::Done => "done",
        }
    }

    fn of(word: &str) -> Self {
        match word {
            "doing" => Self::Doing,
            "waiting" => Self::Waiting,
            "done" => Self::Done,
            _ => Self::Todo,
        }
    }
}

/// Who changes the list. The agent is told what the person changed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum By {
    Agent,
    Person,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Task {
    pub id: i64,
    pub project: i64,
    pub thread: Option<i64>,
    /// The goal it brings closer.
    pub goal: Option<i64>,
    /// Broad, and not one thread's.
    pub broad: bool,
    pub title: String,
    pub detail: String,
    pub state: State,
    pub finished: Option<i64>,
    /// Changed by the person since the agent last looked.
    pub fresh: bool,
}

/// A task to add.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct New {
    pub title: String,
    #[serde(default)]
    pub detail: String,
    #[serde(default)]
    pub goal: Option<i64>,
}

/// What to change about a task. What is left out stays.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Edit {
    pub id: i64,
    pub title: Option<String>,
    pub detail: Option<String>,
    pub state: Option<State>,
    pub goal: Option<i64>,
    #[serde(default)]
    pub remove: bool,
}

/// Everything a project wants and has done.
#[derive(Clone, Debug, Default)]
pub struct Overview {
    pub goals: Vec<Task>,
    pub open: Vec<Task>,
    /// Newest first.
    pub done: Vec<Task>,
}

const COLUMNS: &str = "id,project,thread,parent,kind='goal',title,detail,state,finished,fresh";

fn read(r: &Row<'_>) -> rusqlite::Result<Task> {
    Ok(Task {
        id: r.get(0)?,
        project: r.get(1)?,
        thread: r.get(2)?,
        goal: r.get(3)?,
        broad: r.get(4)?,
        title: r.get(5)?,
        detail: r.get(6)?,
        state: State::of(&r.get::<_, String>(7)?),
        finished: r.get(8)?,
        fresh: r.get(9)?,
    })
}

fn select(db: &Connection, rest: &str, id: i64) -> Result<Vec<Task>> {
    Ok(db
        .prepare(&format!("SELECT {COLUMNS} FROM tasks WHERE {rest}"))?
        .query_map([id], read)?
        .collect::<rusqlite::Result<_>>()?)
}

/// The list over the prompt of a thread, in order.
fn listed(db: &Connection, thread: i64) -> Result<Vec<Task>> {
    select(
        db,
        "thread=? AND kind='task' AND away=0 ORDER BY place,id LIMIT 400",
        thread,
    )
}

fn goals(db: &Connection, project: i64) -> Result<Vec<Task>> {
    select(
        db,
        "project=? AND kind='goal' ORDER BY state='done',place,id LIMIT 200",
        project,
    )
}

fn home(db: &Connection, thread: i64) -> Result<i64> {
    db.query_row("SELECT project FROM threads WHERE id=?", [thread], |r| {
        r.get(0)
    })
    .optional()?
    .ok_or_else(|| Error::Invalid("There is no such thread".into()))
}

/// One line, without control characters, and short.
fn titled(raw: &str) -> Result<String> {
    let title = raw.split_whitespace().collect::<Vec<_>>().join(" ");
    check(!title.is_empty(), "Give the task a title")?;
    Ok(title.chars().take(TITLE).collect())
}

fn detailed(raw: &str) -> Result<&str> {
    let detail = raw.trim();
    check(
        detail.len() <= DETAIL,
        "Keep a task's details within 4,000 characters",
    )?;
    Ok(detail)
}

/// Where new tasks go: into a thread's list, or among a project's goals.
#[derive(Clone, Copy, Debug)]
pub enum Place {
    Thread(i64),
    Goals(i64),
}

fn add(db: &Connection, place: Place, new: &[New], by: By) -> Result<Vec<i64>> {
    let (project, thread, kind) = match place {
        Place::Thread(id) => (home(db, id)?, Some(id), "task"),
        Place::Goals(id) => (id, None, "goal"),
    };
    let open: u32 = db.query_row(
        "SELECT count(*) FROM tasks WHERE project=?1 AND thread IS ?2 AND kind=?3
         AND state!='done' AND away=0",
        params![project, thread, kind],
        |r| r.get(0),
    )?;
    check(
        usize::try_from(open).is_ok_and(|n| n.saturating_add(new.len()) <= MOST),
        "That is more than 100 open tasks. Finish or remove some first.",
    )?;
    let mut made = Vec::new();
    for task in new.iter().take(MOST) {
        if let Some(goal) = task.goal {
            is_goal(db, project, goal)?;
        }
        db.execute(
            "INSERT INTO tasks(project,thread,parent,kind,title,detail,place,fresh)
             VALUES(?1,?2,?3,?4,?5,?6,
              (SELECT coalesce(max(place),0)+1 FROM tasks WHERE project=?1),?7)",
            params![
                project,
                thread,
                task.goal,
                kind,
                titled(&task.title)?,
                detailed(&task.detail)?,
                by == By::Person,
            ],
        )?;
        made.push(db.last_insert_rowid());
    }
    Ok(made)
}

fn is_goal(db: &Connection, project: i64, goal: i64) -> Result<()> {
    let found: bool = db.query_row(
        "SELECT EXISTS(SELECT 1 FROM tasks WHERE id=? AND project=? AND kind='goal')",
        [goal, project],
        |r| r.get(0),
    )?;
    check(found, "This project has no such goal")
}

fn edit(db: &Connection, edit: &Edit, by: By) -> Result<()> {
    let person = by == By::Person;
    let project: i64 = db
        .query_row("SELECT project FROM tasks WHERE id=?", [edit.id], |r| {
            r.get(0)
        })
        .optional()?
        .ok_or_else(|| Error::Invalid(format!("There is no task {}", edit.id)))?;
    if edit.remove {
        if person {
            // The agent is told, or it would put the step back.
            db.execute(
                "INSERT OR IGNORE INTO task_removed(thread,title) SELECT thread,title FROM tasks
                 WHERE id=? AND thread IS NOT NULL AND state!='done' AND away=0",
                [edit.id],
            )?;
        }
        db.execute("DELETE FROM tasks WHERE id=?", [edit.id])?;
        return Ok(());
    }
    if let Some(goal) = edit.goal {
        is_goal(db, project, goal)?;
    }
    let title = edit.title.as_deref().map(titled).transpose()?;
    let detail = edit.detail.as_deref().map(detailed).transpose()?;
    db.execute(
        "UPDATE tasks SET title=coalesce(?2,title),detail=coalesce(?3,detail),
          state=coalesce(?4,state),parent=coalesce(?5,parent),fresh=max(fresh,?6),
          finished=CASE WHEN ?4 IS NULL OR ?4=state THEN finished
                        WHEN ?4='done' THEN unixepoch() END
         WHERE id=?1",
        params![
            edit.id,
            title,
            detail,
            edit.state.map(State::word),
            edit.goal,
            person,
        ],
    )?;
    Ok(())
}

/// The list as an agent reads it, and marks it as read.
fn written(db: &Connection, thread: i64) -> Result<String> {
    let tasks = listed(db, thread)?;
    let project = home(db, thread)?;
    let done = tasks.iter().filter(|t| t.state == State::Done).count();
    let mut out = if tasks.is_empty() {
        "No tasks yet.".to_owned()
    } else {
        format!("Tasks, {done} of {} done:", tasks.len())
    };
    for task in &tasks {
        line(&mut out, task);
    }
    let open: Vec<Task> = goals(db, project)?
        .into_iter()
        .filter(|g| g.state != State::Done)
        .collect();
    if !open.is_empty() {
        out.push_str("\nGoals of the project:");
        for goal in &open {
            line(&mut out, goal);
        }
    }
    let removed: Vec<String> = db
        .prepare("SELECT title FROM task_removed WHERE thread=? ORDER BY rowid LIMIT 100")?
        .query_map([thread], |r| r.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    if !removed.is_empty() {
        let _ = write!(out, "\nRemoved by the person: {}", removed.join("; "));
        db.execute("DELETE FROM task_removed WHERE thread=?", [thread])?;
    }
    db.execute(
        "UPDATE tasks SET fresh=0 WHERE fresh AND (thread=?1 OR (project=?2 AND kind='goal'))",
        [thread, project],
    )?;
    Ok(out)
}

fn line(out: &mut String, task: &Task) {
    let state = task.state.word();
    let changed = if task.fresh {
        " (changed by the person)"
    } else {
        ""
    };
    // Writing to a string cannot fail.
    let _ = write!(out, "\n{} [{state}] {}{changed}", task.id, task.title);
    if !task.detail.is_empty() && task.state != State::Done {
        let detail = task.detail.replace('\n', "\n   ");
        let _ = write!(out, "\n   {detail}");
    }
}

impl Store {
    /// The lists over the prompts, by thread.
    /// # Errors
    /// Returns storage errors.
    pub fn task_lists(&self) -> Result<std::collections::BTreeMap<i64, Vec<Task>>> {
        let mut lists = std::collections::BTreeMap::<i64, Vec<Task>>::new();
        let db = self.db()?;
        let mut all = db.prepare(&format!(
            "SELECT {COLUMNS} FROM tasks WHERE thread IS NOT NULL AND kind='task' AND away=0
             ORDER BY thread,place,id LIMIT 4096"
        ))?;
        for task in all.query_map([], read)? {
            let task = task?;
            if let Some(thread) = task.thread {
                lists.entry(thread).or_default().push(task);
            }
        }
        Ok(lists)
    }

    /// Everything a project wants and has done.
    /// # Errors
    /// Returns storage errors.
    pub fn project_tasks(&self, project: i64) -> Result<Overview> {
        let db = self.db()?;
        Ok(Overview {
            goals: goals(&db, project)?,
            open: select(
                &db,
                "project=? AND kind='task' AND state!='done' ORDER BY thread DESC,place,id LIMIT 400",
                project,
            )?,
            done: select(
                &db,
                "project=? AND kind='task' AND state='done'
                 ORDER BY finished DESC,id DESC LIMIT 2000",
                project,
            )?,
        })
    }

    /// # Errors
    /// Rejects an empty title, a missing thread and too many tasks.
    pub fn add_tasks(&self, place: Place, new: &[New], by: By) -> Result<Vec<i64>> {
        self.write(|db| add(db, place, new, by))
    }

    /// Changes all of them, or none when one is wrong.
    /// # Errors
    /// Rejects unknown tasks and empty titles.
    pub fn edit_tasks(&self, edits: &[Edit], by: By) -> Result<()> {
        self.write(|db| edits.iter().take(MOST).try_for_each(|e| edit(db, e, by)))
    }

    /// Takes a thread's list off the screen. What is not done stays open in
    /// the project.
    /// # Errors
    /// Returns storage errors.
    pub fn put_tasks_away(&self, thread: i64) -> Result<()> {
        self.change("UPDATE tasks SET away=1 WHERE thread=?", [thread])
            .map(drop)
    }

    /// The list as the agent of a thread reads it.
    /// # Errors
    /// Rejects a missing thread.
    pub fn read_tasks(&self, thread: i64) -> Result<String> {
        self.write(|db| written(db, thread))
    }
}
