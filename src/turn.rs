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
    decisions: std::sync::Arc<tokio::sync::Notify>,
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
            decisions: store.decisions.clone(),
            db,
            id,
            turn: turn.to_owned(),
            prompt: prompt.to_owned(),
            inbox,
            completed: std::cell::OnceCell::new(),
        })
    }
    pub fn provider_prompt(&self) -> std::borrow::Cow<'_, str> {
        match self.inbox.as_ref().filter(|v| !v.initial.is_empty()) {
            Some(v) => v.include(&self.prompt).into(),
            None => self.prompt.as_str().into(),
        }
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
        self.answer(thread, None, ticket, allow)
    }

    /// Apply a remote answer only to the exact running turn the device reviewed.
    /// # Errors
    /// Rejects a changed turn, stopped job or previously answered request.
    pub fn decide_on_turn(&self, thread: i64, turn: &str, ticket: &str, allow: bool) -> Result<()> {
        self.answer(thread, Some(turn), ticket, allow)
    }

    fn answer(&self, thread: i64, turn: Option<&str>, ticket: &str, allow: bool) -> Result<()> {
        let n = self.db()?.execute(
            "UPDATE bs_permissions SET decision=?3 WHERE thread=?1 AND ticket=?2
             AND decision IS NULL AND EXISTS(
                 SELECT 1 FROM live_turns WHERE thread=?1 AND stopping=0
                 AND (?4 IS NULL OR turn=?4))",
            params![thread, ticket, allow, turn],
        )?;
        check(n == 1, "Permission request has expired")?;
        self.decisions.notify_waiters();
        Ok(())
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

    fn decision_ready(&self, ticket: &str) -> Result<bool> {
        Ok(self.db.query_row(
            "SELECT decision IS NOT NULL FROM bs_permissions WHERE thread=? AND ticket=?",
            params![self.id, ticket],
            |r| r.get(0),
        )?)
    }

    fn take_decision(&self, ticket: &str) -> Result<bool> {
        // At expiration an answer may have committed after our last read.
        // Atomically take that answer or expire the still-unanswered ticket.
        Ok(self.db.query_row(
            "DELETE FROM bs_permissions WHERE thread=? AND ticket=? RETURNING coalesce(decision,0)",
            params![self.id, ticket],
            |r| r.get(0),
        )?)
    }

    pub async fn wait_for_decision(&self, ticket: &str) -> Result<bool> {
        let interval = Duration::from_millis(100);
        for _ in 0..1200 {
            // Subscribe before reading. Other processes still use the database.
            let tick = std::time::Instant::now();
            let wake = self.decisions.notified();
            if self.decision_ready(ticket)? {
                break;
            }
            if tokio::time::timeout(interval, wake).await.is_ok() {
                if self.decision_ready(ticket)? {
                    break;
                }
                // Another thread was answered. Keep the original expiry window.
                tokio::time::sleep(interval.saturating_sub(tick.elapsed())).await;
            }
        }
        self.take_decision(ticket)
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

#[cfg(test)]
mod tests {
    use super::{Store, Watch};
    use std::{
        future::Future,
        task::{Context, Poll, Waker},
    };

    #[tokio::test]
    async fn cloned_store_wakes_waiter_and_expiry_cannot_discard_a_saved_answer()
    -> anyhow::Result<()> {
        let dir = tempfile::tempdir()?;
        std::fs::write(
            dir.path().join("providers.json"),
            r#"[{"name":"Echo","command":"cat","args":[]}]"#,
        )?;
        let store = Store::at(dir.path())?;
        let id = store.thread(1, "Echo", None)?;
        let turn: String = store.db()?.query_row(
            "INSERT INTO live_turns(thread) VALUES(?) RETURNING turn",
            [id],
            |r| r.get(0),
        )?;
        let watch = Watch::new(&store, id, &turn, "review", None)?;
        let ticket = watch.ask("edit")?;
        let mut waiting = std::pin::pin!(watch.wait_for_decision(&ticket));
        let mut cx = Context::from_waker(Waker::noop());
        assert!(waiting.as_mut().poll(&mut cx).is_pending());
        store.clone().decide_on_turn(id, &turn, &ticket, true)?;
        assert!(matches!(
            waiting.as_mut().poll(&mut cx),
            Poll::Ready(Ok(true))
        ));
        assert!(store.permission(id)?.is_none());

        let late = watch.ask("edit")?;
        assert!(!watch.decision_ready(&late)?);
        store.decide(id, &late, true)?;
        assert!(watch.take_decision(&late)?);
        let expired = watch.ask("read")?;
        assert!(!watch.take_decision(&expired)?);
        assert!(store.decide(id, &expired, true).is_err());
        Ok(())
    }
}
