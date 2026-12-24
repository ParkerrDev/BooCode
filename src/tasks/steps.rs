//! The list an agent keeps with its own tool, on the person's screen.
//!
//! Claude Code, Codex, `OpenCode` and Grok each have a tool for their steps.
//! What they write there becomes the thread's tasks as they write it. The
//! person can change those like any other: a step only moves a task when the
//! agent moved the step.
use super::{By, MOST, New, Place, State, Task, add, listed, titled};
use crate::Result;
use rusqlite::{Connection, params};

/// One step of an agent's own list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Step {
    pub title: String,
    pub state: State,
}

struct Known {
    title: String,
    state: State,
    task: i64,
}

/// What this turn's agent has on its list, and the task of each step.
#[derive(Default)]
pub(crate) struct Mirror(Vec<Known>);

/// Something of the person's is in it.
fn touched(task: &Task) -> bool {
    task.fresh || !task.detail.is_empty()
}

fn set(db: &Connection, task: i64, state: State) -> Result<()> {
    db.execute(
        "UPDATE tasks SET state=?2,finished=CASE WHEN ?2='done' THEN unixepoch() END
         WHERE id=?1 AND state!=?2",
        params![task, state.word()],
    )?;
    Ok(())
}

/// The steps stand in the agent's order, between them what the person added.
fn arrange(db: &Connection, tasks: &[Task], order: &[i64]) -> Result<()> {
    let mut places = Vec::new();
    for task in tasks.iter().filter(|t| order.contains(&t.id)) {
        places.push(
            db.query_row("SELECT place FROM tasks WHERE id=?", [task.id], |r| {
                r.get::<_, i64>(0)
            })?,
        );
    }
    let alive = order.iter().filter(|id| tasks.iter().any(|t| t.id == **id));
    for (id, place) in alive.zip(places) {
        db.execute(
            "UPDATE tasks SET place=?2 WHERE id=?1 AND place!=?2",
            [*id, place],
        )?;
    }
    Ok(())
}

impl Mirror {
    /// Bring the thread's tasks in line with what the agent wrote.
    pub(crate) fn follow(&mut self, db: &Connection, thread: i64, steps: &[Step]) -> Result<()> {
        // Agents clear their list when they are through. The person keeps theirs.
        if steps.is_empty() {
            return Ok(());
        }
        let before = listed(db, thread)?;
        let mut now: Vec<Known> = Vec::new();
        for step in steps.iter().take(MOST) {
            let Ok(title) = titled(&step.title) else {
                continue;
            };
            if now.iter().any(|k| k.title == title) {
                continue;
            }
            let state = step.state;
            let task = if let Some(known) = self.0.iter().find(|k| k.title == title) {
                if known.state != state {
                    set(db, known.task, state)?;
                }
                known.task
            } else {
                Self::meet(db, thread, &before, (&title, state))?
            };
            now.push(Known { title, state, task });
        }
        for gone in self
            .0
            .iter()
            .filter(|k| now.iter().all(|n| n.task != k.task))
        {
            let task = before.iter().find(|t| t.id == gone.task);
            if task.is_some_and(|t| t.state != State::Done && !touched(t)) {
                db.execute("DELETE FROM tasks WHERE id=?", [gone.task])?;
            }
        }
        let order: Vec<i64> = now.iter().map(|k| k.task).collect();
        self.0 = now;
        arrange(db, &listed(db, thread)?, &order)
    }

    /// A step that is new this turn: the task of that name, or another one.
    fn meet(
        db: &Connection,
        thread: i64,
        tasks: &[Task],
        (title, state): (&str, State),
    ) -> Result<i64> {
        let known = tasks.iter().find(|t| t.title == title).map(|t| t.id);
        let id = if let Some(id) = known {
            id
        } else {
            let new = New {
                title: title.to_owned(),
                ..New::default()
            };
            let made = add(db, Place::Thread(thread), &[new], By::Agent)?;
            made.first().copied().unwrap_or_default()
        };
        set(db, id, state)?;
        Ok(id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Store, tasks::Edit};
    use State::{Doing, Done, Todo};

    fn steps(all: &[(&str, State)]) -> Vec<Step> {
        all.iter()
            .map(|(title, state)| Step {
                title: (*title).into(),
                state: *state,
            })
            .collect()
    }

    fn shown(store: &Store, id: i64) -> Result<Vec<(String, State)>> {
        let list = store.task_lists()?.remove(&id).unwrap_or_default();
        Ok(list.into_iter().map(|t| (t.title, t.state)).collect())
    }

    fn pairs(all: &[(&str, State)]) -> Vec<(String, State)> {
        all.iter().map(|(t, s)| ((*t).into(), *s)).collect()
    }

    #[test]
    fn the_agents_own_list_shows_as_it_changes() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let store = Store::at(dir.path())?;
        let id = store.thread(1, "Codex", None)?;
        let mut mirror = Mirror::default();
        let mut follow = |all: &[(&str, State)]| {
            let all = steps(all);
            store.write(|db| mirror.follow(db, id, &all))
        };
        follow(&[("Read", Doing), ("Fix", Todo), ("Guess", Todo)])?;
        assert_eq!(
            shown(&store, id)?,
            pairs(&[("Read", Doing), ("Fix", Todo), ("Guess", Todo)])
        );
        follow(&[
            ("Read", Done),
            ("Plan", Doing),
            ("Fix", Todo),
            ("Fix", Todo),
        ])?;
        let list = pairs(&[("Read", Done), ("Plan", Doing), ("Fix", Todo)]);
        assert_eq!(shown(&store, id)?, list);
        follow(&[])?;
        assert_eq!(shown(&store, id)?, list, "an emptied list stays");
        Ok(())
    }

    #[test]
    fn what_the_person_changed_stays() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let store = Store::at(dir.path())?;
        let id = store.thread(1, "Codex", None)?;
        let mut mirror = Mirror::default();
        let first = steps(&[("Read", Todo), ("Fix", Todo), ("Ship", Todo)]);
        store.write(|db| mirror.follow(db, id, &first))?;
        let list = store.task_lists()?.remove(&id).unwrap_or_default();
        let [read, fix, ship] = list.as_slice() else {
            return Err(crate::Error::Invalid("three".into()));
        };
        let edits = [
            Edit {
                id: read.id,
                state: Some(Done),
                ..Edit::default()
            },
            Edit {
                id: fix.id,
                title: Some("Fix the parser".into()),
                ..Edit::default()
            },
            Edit {
                id: ship.id,
                remove: true,
                ..Edit::default()
            },
        ];
        store.edit_tasks(&edits, By::Person)?;
        let next = steps(&[("Read", Todo), ("Fix", Doing), ("Ship", Doing)]);
        store.write(|db| mirror.follow(db, id, &next))?;
        assert_eq!(
            shown(&store, id)?,
            pairs(&[("Read", Done), ("Fix the parser", Doing)])
        );
        // Another turn that names a task by its title goes on with that task.
        let again = steps(&[("Fix the parser", Done)]);
        store.write(|db| Mirror::default().follow(db, id, &again))?;
        assert_eq!(
            shown(&store, id)?,
            pairs(&[("Read", Done), ("Fix the parser", Done)])
        );
        Ok(())
    }
}
