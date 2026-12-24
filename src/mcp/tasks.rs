//! The task list an agent keeps while the person watches. Every answer is the
//! list as it is now, which is how the agent hears of the person's changes.
use super::Server;
use crate::{
    Result, check,
    rpc::invalid,
    tasks::{By, Edit, New, Place},
};
use serde::Deserialize;
use serde_json::{Value, json};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct List {
    thread: Option<i64>,
    /// The whole project instead: its goals, what is open and what is done.
    project: Option<i64>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Add {
    thread: Option<i64>,
    #[serde(default)]
    tasks: Vec<New>,
    #[serde(default)]
    goals: Vec<New>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Change {
    thread: Option<i64>,
    changes: Vec<Edit>,
}

impl Server<'_> {
    pub(super) fn list_tasks(&self, ask: &List) -> Result<Value> {
        let Some(project) = ask.project else {
            return self
                .store
                .read_tasks(self.thread(ask.thread)?)
                .map(Value::from);
        };
        let all = self.store.project_tasks(project)?;
        let short = |tasks: &[crate::tasks::Task]| -> Vec<Value> {
            tasks
                .iter()
                .take(200)
                .map(|t| json!({"id": t.id, "title": t.title, "state": t.state, "goal": t.goal}))
                .collect()
        };
        Ok(json!({
            "goals": short(&all.goals), "open": short(&all.open), "done": short(&all.done)
        }))
    }

    pub(super) fn add_tasks(&self, ask: &Add) -> Result<Value> {
        let thread = self.thread(ask.thread)?;
        check(
            !ask.tasks.is_empty() || !ask.goals.is_empty(),
            "Give at least one task",
        )?;
        if !ask.goals.is_empty() {
            let project = self.store.thread_by_id(thread)?.project;
            self.store
                .add_tasks(Place::Goals(project), &ask.goals, By::Agent)?;
        }
        if !ask.tasks.is_empty() {
            self.store
                .add_tasks(Place::Thread(thread), &ask.tasks, By::Agent)?;
        }
        self.store.read_tasks(thread).map(Value::from)
    }

    pub(super) fn update_tasks(&self, ask: &Change) -> Result<Value> {
        let thread = self.thread(ask.thread)?;
        if ask.changes.is_empty() {
            return Err(invalid("Say what to change"));
        }
        self.store.edit_tasks(&ask.changes, By::Agent)?;
        self.store.read_tasks(thread).map(Value::from)
    }
}
