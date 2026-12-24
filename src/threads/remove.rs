//! Deleting a thread and everything stored about it, in one transaction.
//! Project folders, worktrees and Git are never touched.
use crate::{Result, Store, check};
use rusqlite::Connection;

/// Rows that name a thread without following it when it goes. Each statement
/// takes the thread's number, and the order respects every reference.
pub(super) const STEPS: [&str; 25] = [
    "INSERT OR IGNORE INTO t3_gone SELECT source FROM threads WHERE id=?1 AND source NOT GLOB 'away:*'",
    // Threads that continue elsewhere lose the reference, not their messages.
    "DELETE FROM handoffs WHERE child IN (SELECT id FROM threads WHERE parent=?1) OR child=?1",
    "UPDATE threads SET parent=NULL WHERE parent=?1",
    "DELETE FROM conversation_branches WHERE thread=?1 OR root=?1 OR origin=?1
     OR message IN (SELECT id FROM messages WHERE thread=?1)",
    "UPDATE thread_merges SET source=NULL,through=NULL
     WHERE source=?1 OR through IN (SELECT id FROM messages WHERE thread=?1)",
    "UPDATE t3_work SET child=NULL WHERE child=?1",
    "UPDATE t3_schedules SET thread=NULL WHERE thread=?1",
    "UPDATE ci_events SET thread=NULL WHERE thread=?1",
    // The rest belongs to this thread alone.
    "DELETE FROM panes WHERE thread=?1",
    "DELETE FROM t3_work WHERE thread=?1",
    "DELETE FROM t3_selections WHERE thread=?1",
    "DELETE FROM ci_owners WHERE thread=?1",
    "DELETE FROM ci_turns WHERE thread=?1",
    "DELETE FROM count_evidence WHERE message IN (SELECT id FROM messages WHERE thread=?1)
     OR prompt IN (SELECT id FROM messages WHERE thread=?1)",
    "DELETE FROM recovery_turns WHERE prompt IN (SELECT id FROM messages WHERE thread=?1)",
    "DELETE FROM revisions WHERE message IN (SELECT id FROM messages WHERE thread=?1)",
    "DELETE FROM redo_edits WHERE message IN (SELECT id FROM messages WHERE thread=?1)",
    "DELETE FROM attachments WHERE message IN (SELECT id FROM messages WHERE thread=?1)",
    "DELETE FROM activity WHERE thread=?1",
    "DELETE FROM reply_turns WHERE thread=?1",
    "DELETE FROM github_links WHERE thread=?1",
    "DELETE FROM live_turns WHERE thread=?1",
    "DELETE FROM messages WHERE thread=?1",
    "DELETE FROM threads WHERE id=?1",
    "INSERT OR IGNORE INTO deleted_threads VALUES(?1)",
];

/// What a delete would also affect, for the question asked before it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Removal {
    pub running: bool,
    pub messages: u32,
    /// Side threads that still read this thread as their context.
    pub side: u32,
    /// Saved file changes that could be restored from this thread.
    pub changes: u32,
}

pub(crate) fn remove(db: &Connection, thread: i64) -> Result<()> {
    for sql in STEPS {
        db.execute(sql, [thread])?;
    }
    Ok(())
}

impl Store {
    /// What deleting a thread would take with it.
    /// # Errors
    /// Rejects an unknown thread.
    pub fn removal(&self, thread: i64) -> Result<Removal> {
        let db = self.db()?;
        let running = super::status(&db, thread)? == "running";
        Ok(db.query_row(
            "SELECT (SELECT count(*) FROM messages WHERE thread=?1),
             (SELECT count(*) FROM threads WHERE parent=?1),
             (SELECT count(*) FROM recovery_files f JOIN messages m ON m.id=f.prompt WHERE m.thread=?1)",
            [thread],
            |r| {
                Ok(Removal {
                    running,
                    messages: r.get(0)?,
                    side: r.get(1)?,
                    changes: r.get(2)?,
                })
            },
        )?)
    }

    /// Delete a thread's conversation and everything stored about it.
    /// # Errors
    /// Refuses a thread whose agent is running, here or in another process,
    /// and leaves everything in place when any part fails.
    pub fn delete_thread(&self, thread: i64) -> Result<()> {
        let _guard = self
            .lock(thread)
            .map_err(|_| crate::Error::Invalid("Stop the agent before deleting".into()))?;
        self.write(|db| {
            check(
                super::status(db, thread)? != "running",
                "Stop the agent before deleting this thread",
            )?;
            remove(db, thread)
        })
    }
}
