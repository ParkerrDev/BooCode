use crate::{Output, Result, Store, check, turn::Watch};
use rusqlite::{OptionalExtension, params};
use serde::Serialize;
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Default)]
pub struct Delegation {
    pub task_only: bool,
    pub worktree: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct Child {
    pub thread: i64,
    pub project: i64,
    pub provider: String,
    pub status: String,
    pub turn: Option<String>,
    pub approval_pending: bool,
    pub isolated: bool,
    pub has_history: bool,
    pub output_bytes: i64,
    pub tools: i64,
    pub reply: Option<i64>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ChildReply {
    pub parent: i64,
    pub child: i64,
    pub provider: String,
    pub message: i64,
    pub version: i64,
    pub text: String,
}

impl Store {
    /// Create a linked child, optionally in a separate checkout of the selected root.
    /// # Errors
    /// Fails before launching the provider if the project or account is unavailable.
    pub fn delegate(&self, parent: i64, provider: &str, options: &Delegation) -> Result<i64> {
        self.profile(provider)?;
        let source = self.thread_by_id(parent)?;
        let project = options
            .worktree
            .as_deref()
            .map(|branch| self.worktree_in(source.project, branch, source.folder.as_deref()))
            .transpose()?;
        self.write(|db| {
            let child = Self::create_thread(db, source.project, provider, Some(parent))?;
            if let Some(id) = project {
                // Only the checkout created for this delegation may cross the project boundary.
                db.execute("DELETE FROM thread_folders WHERE thread=?", [child])?;
                db.execute(
                    "UPDATE threads SET project=? WHERE id=?",
                    params![id, child],
                )?;
            }
            if options.task_only {
                db.execute("UPDATE handoffs SET last_message=0 WHERE child=?", [child])?;
                db.execute("DELETE FROM handoff_revisions WHERE child=?", [child])?;
            }
            Ok(child)
        })
    }

    /// Return recent direct children without exposing their inputs or account configuration.
    /// # Errors
    /// Fails on an unknown parent or inaccessible workspace.
    pub fn children(&self, parent: i64, before: Option<i64>) -> Result<Vec<Child>> {
        let db = self.db()?;
        Self::inspect_in(&db, parent)?;
        let mut stmt = db.prepare(
            "SELECT c.id,c.project,c.provider,c.status,l.turn,
             EXISTS(SELECT 1 FROM bs_permissions WHERE thread=c.id AND decision IS NULL),
             c.project!=p.project,h.last_message>0,coalesce(g.output_bytes,0),coalesce(g.tools,0),
             (SELECT CASE WHEN m.role='assistant' AND c.status='idle' THEN m.id END
              FROM messages m WHERE m.thread=c.id ORDER BY m.id DESC LIMIT 1)
             FROM threads c JOIN threads p ON p.id=c.parent JOIN handoffs h ON h.child=c.id
             LEFT JOIN live_turns l ON l.thread=c.id LEFT JOIN child_progress g ON g.turn=l.turn
             WHERE c.parent=? AND c.id<? ORDER BY c.id DESC LIMIT 100",
        )?;
        let rows = stmt.query_map(params![parent, before.unwrap_or(i64::MAX)], |row| {
            Ok(Child {
                thread: row.get(0)?,
                project: row.get(1)?,
                provider: row.get(2)?,
                status: row.get(3)?,
                turn: row.get(4)?,
                approval_pending: row.get(5)?,
                isolated: row.get(6)?,
                has_history: row.get(7)?,
                output_bytes: row.get(8)?,
                tools: row.get(9)?,
                reply: row.get(10)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Read the current successful reply for a direct child. Never dispatch another task.
    /// # Errors
    /// Rejects unrelated, unfinished, failed or stopped children and stale UI selections.
    pub fn collect_child(
        &self,
        parent: i64,
        child: i64,
        expected: Option<(i64, i64)>,
    ) -> Result<ChildReply> {
        let reply = self
            .db()?
            .query_row(
                "SELECT t.provider,m.id,coalesce(v.version,0),m.body FROM threads t
             JOIN messages m ON m.id=(SELECT max(id) FROM messages WHERE thread=t.id)
             LEFT JOIN message_versions v ON v.message=m.id
             WHERE t.parent=? AND t.id=? AND t.status='idle' AND m.role='assistant'",
                params![parent, child],
                |r| {
                    Ok(ChildReply {
                        parent,
                        child,
                        provider: r.get(0)?,
                        message: r.get(1)?,
                        version: r.get(2)?,
                        text: r.get(3)?,
                    })
                },
            )
            .optional()?
            .ok_or_else(|| crate::Error::Invalid("No completed reply from this child".into()))?;
        check(
            expected.is_none_or(|v| v == (reply.message, reply.version)),
            "The reply changed. Review it again.",
        )?;
        Ok(reply)
    }
}

#[derive(Default)]
pub(crate) struct Progress {
    bytes: i64,
    tools: i64,
    last: Option<Instant>,
}

impl Progress {
    pub fn observe(&mut self, watch: &Watch, event: Output<'_>) {
        match event {
            Output::Preview(s) | Output::Text(s) => {
                self.bytes = self
                    .bytes
                    .saturating_add(i64::try_from(s.len()).unwrap_or(i64::MAX));
            }
            Output::Tool(tool) if tool.state != crate::ToolState::Running => {
                self.tools = self.tools.saturating_add(1);
            }
            _ => return,
        }
        if !matches!(event, Output::Tool(_))
            && self
                .last
                .is_some_and(|t| t.elapsed() < Duration::from_millis(250))
        {
            return;
        }
        self.last = Some(Instant::now());
        // Losing a progress sample to a busy writer must never repeat provider work.
        let _saved=watch.db.execute(
            "INSERT INTO child_progress(turn,output_bytes,tools) VALUES(?,?,?)
             ON CONFLICT(turn) DO UPDATE SET output_bytes=excluded.output_bytes,tools=excluded.tools",
            params![watch.turn,self.bytes,self.tools]);
    }
}
