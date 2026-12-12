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
    pub completed: std::cell::OnceCell<(String, String, Option<String>)>,
    pub turn: String,
    pub prompt: String,
    pub(crate) db: Connection,
    pub(crate) id: i64,
    pub inbox: Option<crate::alerts::inbox::Inbox>,
}
impl Watch {
    pub fn new(
        store: &Store,
        id: i64,
        turn: &str,
        prompt: &str,
        inbox: Option<crate::alerts::inbox::Inbox>,
    ) -> Result<Self> {
        let db = store.db()?;
        db.busy_timeout(Duration::from_millis(100))?;
        Ok(Self {
            db,
            id,
            turn: turn.to_owned(),
            prompt: inbox
                .as_ref()
                .map_or_else(|| prompt.to_owned(), |v| v.include(prompt)),
            inbox,
            completed: std::cell::OnceCell::new(),
        })
    }
    pub fn stopping(&self) -> bool {
        self.db
            .prepare_cached("SELECT stopping FROM live_turns WHERE thread=?")
            .and_then(|mut q| q.query_row([self.id], |r| r.get::<_, bool>(0)))
            .unwrap_or_default()
    }
}

#[derive(serde::Serialize, Clone, Debug)]
pub struct Permission {
    pub ticket: String,
    pub what: String,
}

impl Store {
    /// Inspect a pending tool request without accepting it.
    /// # Errors
    /// Reports storage failures.
    pub fn permission(&self, thread: i64) -> Result<Option<Permission>> {
        use rusqlite::OptionalExtension;
        Ok(self
            .db()?
            .query_row(
                "SELECT ticket,what FROM bs_permissions JOIN live_turns USING(thread)
             WHERE thread=? AND decision IS NULL AND stopping=0",
                [thread],
                |row| {
                    Ok(Permission {
                        ticket: row.get(0)?,
                        what: row.get(1)?,
                    })
                },
            )
            .optional()?)
    }

    /// Respond to one visible request. A replacement request needs a new ticket.
    /// # Errors
    /// Rejects stale, stopped or already answered requests.
    pub fn decide(&self, thread: i64, ticket: &str, allow: bool) -> Result<()> {
        let n=self.db()?.execute("UPDATE bs_permissions SET decision=?3 WHERE thread=?1 AND ticket=?2
            AND decision IS NULL AND EXISTS(SELECT 1 FROM live_turns WHERE thread=?1 AND stopping=0)",
            params![thread,ticket,allow])?;
        check(n == 1, "Permission request has expired")
    }

    /// Get the token counts from the latest successful structured shell turn.
    /// # Errors
    /// Reports storage errors or malformed saved usage.
    pub fn shell_usage(&self, thread: i64) -> Result<Option<serde_json::Value>> {
        let saved: Option<String> = self.db()?.query_row(
            "SELECT (SELECT usage FROM bs_sessions WHERE thread=?)",
            [thread],
            |r| r.get(0),
        )?;
        Ok(saved.map(|v| serde_json::from_str(&v)).transpose()?)
    }
}

impl Watch {
    pub fn resume(&self, scope: &str) -> Result<Option<String>> {
        use rusqlite::OptionalExtension;
        Ok(self.db.query_row("SELECT session FROM bs_sessions WHERE thread=?1 AND scope=?2
            AND message=(SELECT id FROM messages WHERE thread=?1 ORDER BY id DESC LIMIT 1 OFFSET 1)",
            params![self.id,scope],|r|r.get(0)).optional()?)
    }

    pub fn ask(&self, what: &str) -> Result<String> {
        Ok(self.db.query_row(
            "INSERT INTO bs_permissions(thread,what) VALUES(?,?) RETURNING ticket",
            params![self.id, what],
            |r| r.get(0),
        )?)
    }

    pub async fn wait_for_decision(&self, ticket: &str) -> Result<bool> {
        for _ in 0..1200 {
            let choice: Option<bool> = self.db.query_row(
                "SELECT decision FROM bs_permissions WHERE thread=? AND ticket=?",
                params![self.id, ticket],
                |r| r.get(0),
            )?;
            if let Some(allow) = choice {
                self.db.execute(
                    "DELETE FROM bs_permissions WHERE thread=? AND ticket=?",
                    params![self.id, ticket],
                )?;
                return Ok(allow);
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        self.db.execute(
            "DELETE FROM bs_permissions WHERE thread=? AND ticket=?",
            params![self.id, ticket],
        )?;
        Ok(false)
    }

    pub fn save_session(&self, db: &Connection, message: i64) -> Result<()> {
        if let Some((scope, session, usage)) = self.completed.get() {
            db.execute(
                "INSERT OR REPLACE INTO bs_sessions VALUES(?,?,?,?,?)",
                params![self.id, scope, message, session, usage],
            )?;
        }
        Ok(())
    }
}
