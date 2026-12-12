use crate::{Result, Store, check};
use rusqlite::{Connection, params};
use serde::Serialize;
use std::time::Duration;

#[derive(Serialize)]
pub struct Turn {
    pub thread: i64,
    pub status: String,
    pub turn: Option<String>,
    pub openair_stop: bool,
    pub stopping: bool,
}

#[derive(Clone, Copy)]
pub enum Origin {
    Local,
    OpenAir,
}

impl Store {
    /// Inspect a task without exposing its messages, project or account.
    /// # Errors
    /// Returns an error for an unknown thread or inaccessible workspace.
    pub fn inspect(&self, thread: i64) -> Result<Turn> {
        Self::inspect_in(&self.db()?, thread)
    }
    pub(crate) fn inspect_in(db: &Connection, thread: i64) -> Result<Turn> {
        Ok(db.query_row(
            "SELECT status,turn,coalesce(openair_stop,0),coalesce(stopping,0)
             FROM threads LEFT JOIN live_turns ON thread=id WHERE id=?",
            [thread],
            |r| {
                Ok(Turn {
                    thread,
                    status: r.get(0)?,
                    turn: r.get(1)?,
                    openair_stop: r.get(2)?,
                    stopping: r.get(3)?,
                })
            },
        )?)
    }
    /// Count all known conversations without loading a sidebar or provider data.
    /// # Errors
    /// Returns storage errors.
    pub fn counts(&self) -> Result<(i64, i64)> {
        Ok(self.db()?.query_row(
            "SELECT count(*),count(*) FILTER (WHERE status='running') FROM threads",
            [],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )?)
    }
    /// Give or revoke permission to stop this exact turn through `OpenAir`.
    /// # Errors
    /// No permission is saved for an idle, stopped or replacement task.
    pub fn allow_openair_stop(&self, thread: i64, turn: &str, grant: bool) -> Result<()> {
        let changed = self.db()?.execute(
            "UPDATE live_turns SET openair_stop=? WHERE thread=? AND turn=? AND stopping=0",
            params![grant, thread, turn],
        )?;
        check(changed == 1, "Turn is no longer active")
    }
    /// Ask the process holding a turn to cancel only that turn.
    /// # Errors
    /// Rejects a stale turn, a duplicate stop or a missing `OpenAir` grant.
    pub fn stop_turn(&self, thread: i64, turn: &str, origin: Origin) -> Result<()> {
        let changed = self.db()?.execute(
            "UPDATE live_turns SET stopping=1,openair_stop=0 WHERE thread=? AND turn=?
             AND stopping=0 AND (openair_stop=1 OR ?)",
            params![thread, turn, matches!(origin, Origin::Local)],
        )?;
        check(
            changed == 1,
            "Turn unavailable or cancellation not permitted",
        )
    }
}

pub(crate) struct Watch {
    db: Connection,
    id: i64,
}
impl Watch {
    pub fn new(store: &Store, id: i64) -> Result<Self> {
        let db = store.db()?;
        db.busy_timeout(Duration::ZERO)?;
        Ok(Self { db, id })
    }
    pub fn stopping(&self) -> bool {
        self.db
            .prepare_cached("SELECT stopping FROM live_turns WHERE thread=?")
            .and_then(|mut q| q.query_row([self.id], |r| r.get::<_, bool>(0)))
            .unwrap_or_default()
    }
}
