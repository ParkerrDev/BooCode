//! Tasks and turns: what an agent is told about its list, and when a thread is
//! sent on because the list is not done.
use super::{State, Task, listed, written};
use crate::{Result, Store};
use rusqlite::{Connection, OptionalExtension, params};
use serde::Serialize;

/// What the app sends to go on. The thread shows it as a mark, not a message.
pub const GO_ON: &str = "Go on with the tasks.";
/// Turns in a row that the list may start by itself.
const TURNS: u32 = 40;
/// How long another window has to start the turn it claimed.
const CLAIMED: i64 = 60;

/// For an agent whose harness has no list of its own.
const PLAN: &str = "<task-list>\nThe person watches this thread's task list in BooCode. When this \
request takes more than one step, first write the steps down with the BooCode tool `add_tasks`, \
in a few words each. Set a task to doing when you start it and to done when it is checked, with \
`update_tasks`. Its answer is the list as it is now: the person may have changed it, and then \
the list counts, not your plan. Skip the list for a question or a single step.\n</task-list>";

const OWN: &str = "<task-list>\nThe person watches your to-do list in BooCode while you work. When \
this request takes more than one step, first write the steps down with your own to-do tool, in a \
few words each. Mark a step when you start it and when it is checked. The person may change the \
list: you are told, and then the list counts, not your plan. Skip the list for a question or a \
single step.\n</task-list>";

/// Harnesses that have a tool for the agent's own steps. We show what it holds.
fn own(command: &str) -> bool {
    matches!(command, "claude" | "codex" | "opencode" | "grok")
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct Rules {
    /// Agents write their steps down.
    pub plan: bool,
    /// A thread is sent on until its list is done.
    pub go_on: bool,
}

impl Default for Rules {
    fn default() -> Self {
        Self {
            plan: true,
            go_on: true,
        }
    }
}

fn rules(db: &Connection) -> Result<Rules> {
    Ok(db
        .query_row("SELECT plan,go_on FROM task_rules", [], |r| {
            Ok(Rules {
                plan: r.get(0)?,
                go_on: r.get(1)?,
            })
        })
        .optional()?
        .unwrap_or_default())
}

/// Whether an agent's own list is asked for and shown.
pub(crate) fn planned(db: &Connection) -> Result<bool> {
    Ok(rules(db)?.plan)
}

/// The reply ends with a question, which only the person can answer.
fn asks(reply: &str) -> bool {
    reply
        .trim_end_matches(|c: char| c.is_whitespace() || "*_`)\"'”’".contains(c))
        .ends_with('?')
}

/// Something here can be done without the person.
fn left(tasks: &[Task]) -> bool {
    tasks
        .iter()
        .any(|t| matches!(t.state, State::Todo | State::Doing))
}

/// A turn starts. The person's own message clears a list that is done and
/// counts the turns from the start.
pub(crate) fn begin(db: &Connection, thread: i64, prompt: &str) -> Result<()> {
    // This turn starts from the list as it is.
    db.execute("DELETE FROM task_removed WHERE thread=?", [thread])?;
    if prompt == GO_ON {
        // A crash in this turn does not start it again.
        db.execute("UPDATE task_runs SET due=NULL WHERE thread=?", [thread])?;
        return Ok(());
    }
    let tasks = listed(db, thread)?;
    if !tasks.is_empty() && tasks.iter().all(|t| t.state == State::Done) {
        db.execute("UPDATE tasks SET away=1 WHERE thread=?", [thread])?;
    }
    db.execute(
        "INSERT INTO task_runs(thread) VALUES(?) ON CONFLICT(thread) DO UPDATE SET
         due=NULL,turns=0,finished=0",
        [thread],
    )?;
    Ok(())
}

/// What a turn says about the list, or how to make one. Only an agent with
/// our tools can keep a list.
pub(crate) fn brief(db: &Connection, thread: i64, command: &str) -> Result<Option<String>> {
    if !Store::agent_control_in(db)? || !rules(db)?.plan {
        return Ok(None);
    }
    if listed(db, thread)?.is_empty() {
        return Ok(Some(if own(command) { OWN } else { PLAN }.into()));
    }
    let list = written(db, thread)?;
    if own(command) {
        return Ok(Some(format!(
            "<task-list>\n{list}\n\nThe person can change this list at any time. Work through it \
             in order. Put what is open on your own to-do list, with the same titles, and mark each \
             step there when you start it and when it is checked. When only the person can move a \
             step, set it to waiting with the BooCode tool `update_tasks` and say in one line what \
             you need.\n</task-list>"
        )));
    }
    Ok(Some(format!(
        "<task-list>\n{list}\n\nThe person can change this list at any time. Work through it \
         in order. Mark each task with the BooCode tool `update_tasks` when you start it and \
         when it is checked and done, and go by the list it answers with. Set a task to waiting \
         when only the person can move it, and say in one line what you need.\n</task-list>"
    )))
}

/// What the person changed while the agent works, once.
pub(crate) fn news(db: &Connection, thread: i64) -> Result<Option<String>> {
    if !changed(db, thread)? {
        return Ok(None);
    }
    let list = written(db, thread)?;
    Ok(Some(format!(
        "The person changed the task list. This is it now, and it counts, not your plan. Bring \
         your own to-do list in line with it, with the same titles.\n{list}"
    )))
}

/// The person changed the list since the agent last read it.
pub(crate) fn changed(db: &Connection, thread: i64) -> Result<bool> {
    Ok(rules(db)?.plan
        && db.query_row(
            "SELECT EXISTS(SELECT 1 FROM tasks WHERE thread=?1 AND fresh AND away=0)
              OR EXISTS(SELECT 1 FROM task_removed WHERE thread=?1)",
            [thread],
            |r| r.get(0),
        )?)
}

/// Decide after a turn whether the list starts the next one.
pub(crate) fn settle(db: &Connection, thread: i64, status: &str, reply: &str) -> Result<()> {
    let tasks = listed(db, thread)?;
    let done = tasks.iter().filter(|t| t.state == State::Done).count();
    let done = u32::try_from(done).unwrap_or(u32::MAX);
    // A goal sends its thread on by itself.
    let go = status == "idle"
        && left(&tasks)
        && !asks(reply)
        && rules(db)?.go_on
        && Store::agent_control_in(db)?
        && !crate::goal::active(db, thread)?;
    let run: Option<(u32, u32)> = db
        .query_row(
            "SELECT turns,finished FROM task_runs WHERE thread=?",
            [thread],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?;
    let (turns, before) = run.unwrap_or_default();
    // Two turns that finish nothing are a sign that it needs the person.
    let moved = turns == 0 || done > before;
    let due = go && moved && turns < TURNS;
    db.execute(
        "INSERT INTO task_runs(thread,due,turns,finished)
         VALUES(?1,CASE WHEN ?2 THEN unixepoch() END,?3,?4)
         ON CONFLICT(thread) DO UPDATE SET due=excluded.due,turns=excluded.turns,
         finished=excluded.finished",
        params![thread, due, turns.saturating_add(1), done],
    )?;
    Ok(())
}

impl Store {
    /// # Errors
    /// Returns storage errors.
    pub fn task_rules(&self) -> Result<Rules> {
        rules(&self.db()?)
    }

    /// # Errors
    /// Returns storage errors.
    pub fn set_task_rules(&self, rules: Rules) -> Result<()> {
        self.change(
            "INSERT INTO task_rules(id,plan,go_on) VALUES(1,?,?) ON CONFLICT(id)
             DO UPDATE SET plan=excluded.plan,go_on=excluded.go_on",
            [rules.plan, rules.go_on],
        )
        .map(drop)
    }

    /// Threads whose list starts a turn now.
    /// # Errors
    /// Returns storage errors.
    pub fn due_tasks(&self) -> Result<Vec<i64>> {
        Ok(self
            .db()?
            .prepare("SELECT thread FROM task_runs WHERE due<=unixepoch() ORDER BY due LIMIT 16")?
            .query_map([], |r| r.get(0))?
            .collect::<rusqlite::Result<_>>()?)
    }

    /// Take the next turn of a list, when nobody else has it.
    /// # Errors
    /// Returns storage errors.
    pub fn claim_tasks(&self, thread: i64) -> Result<bool> {
        let taken = self.change(
            &format!(
                "UPDATE task_runs SET due=CASE WHEN turns<{TURNS} THEN unixepoch()+{CLAIMED} END
                 WHERE thread=? AND due<=unixepoch() AND NOT EXISTS(SELECT 1 FROM live_turns
                  WHERE live_turns.thread=task_runs.thread)"
            ),
            [thread],
        )?;
        Ok(taken == 1)
    }

    /// Do not send a thread on by itself this time.
    /// # Errors
    /// Returns storage errors.
    pub fn hold_tasks(&self, thread: i64) -> Result<()> {
        self.change("UPDATE task_runs SET due=NULL WHERE thread=?", [thread])
            .map(drop)
    }
}
