//! Which threads of T3 Code hold a thread of this workspace. A copy this app
//! made there leads back to its thread here, so nothing it sent comes back as
//! something new, and nothing said there is missed.
use super::{ImportReport, archive, follow, turns};
use crate::Result;
use rusqlite::{Connection, OptionalExtension, params};

/// What a thread `t` says at this moment: how many messages, the last one and
/// how often they were edited.
pub(super) const MARK: &str = "(SELECT printf('%d:%d:%d',count(*),coalesce(max(m.id),0),
  coalesce(sum(v.version),0)) FROM messages m LEFT JOIN message_versions v ON v.message=m.id
  WHERE m.thread=t.id AND m.role IN ('user','assistant'))";
/// Copies this app made, and any whose thread was deleted here.
const MADE: &str =
    "FROM t3_copies c LEFT JOIN threads t ON t.id=c.thread WHERE t.source IS NOT c.there";

/// How a thread of T3 Code stands here.
#[derive(Default)]
pub(super) struct Standing {
    pub thread: i64,
    /// The person wrote in it here.
    pub local: bool,
    pub running: bool,
    /// Both sides go on with it.
    pub shared: bool,
}

/// None for a thread that is not here yet.
pub(super) fn standing(db: &Connection, key: &str) -> Result<Option<Standing>> {
    Ok(db
        .prepare_cached(
            "SELECT t.id,EXISTS(SELECT 1 FROM messages WHERE thread=t.id AND source IS NULL),
              t.status='running',EXISTS(SELECT 1 FROM t3_copies WHERE there=?1)
             FROM threads t WHERE t.source=?1
              OR t.id=(SELECT thread FROM t3_copies WHERE there=?1) LIMIT 1",
        )?
        .query_row([key], |r| {
            Ok(Standing {
                thread: r.get(0)?,
                local: r.get(1)?,
                running: r.get(2)?,
                shared: r.get(3)?,
            })
        })
        .optional()?)
}

pub(super) fn mark(db: &Connection, thread: i64) -> Result<String> {
    Ok(db
        .prepare_cached(&format!("SELECT {MARK} FROM threads t WHERE t.id=?"))?
        .query_row([thread], |r| r.get(0))?)
}

/// Whether this app put the thread there.
pub(super) fn made(db: &Connection, key: &str) -> Result<bool> {
    Ok(db
        .prepare_cached(&format!("SELECT EXISTS(SELECT 1 {MADE} AND c.there=?)"))?
        .query_row([key], |r| r.get(0))?)
}

/// Whether a message of such a thread is one this app sent along. T3 Code
/// numbers those after the thread.
pub(super) fn sent(key: &str, message: &str) -> bool {
    message
        .strip_prefix(key)
        .and_then(|rest| rest.strip_prefix(':'))
        .is_some_and(|n| n.len() >= 6 && n.bytes().all(|b| b.is_ascii_digit()))
}

/// Every thread there that stands for a living one here.
pub(super) fn shared(db: &Connection) -> Result<Vec<String>> {
    let sql = "SELECT there FROM t3_copies WHERE thread IN (SELECT id FROM threads) LIMIT 100000";
    let mut read = db.prepare(sql)?;
    let rows = read.query_map([], |r| r.get(0))?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// Add the turns that are only there yet. A copy that was complete stays so.
pub(super) fn take(
    src: &Connection,
    db: &Connection,
    files: &archive::Files,
    (key, thread): (&str, i64),
) -> Result<usize> {
    let before = mark(db, thread)?;
    let mut report = ImportReport::default();
    turns::thread(src, db, (key, thread, false), files, &mut report)?;
    if report.imported > 0 {
        let after = mark(db, thread)?;
        let whole = db.execute(
            "UPDATE t3_copies SET mark=?3 WHERE there=?1 AND state='current' AND mark=?2",
            params![key, before, after],
        )?;
        if whole == 0 {
            // It went on after it was put away, so it is put away once more.
            let sql = "UPDATE t3_copies SET state='old' WHERE there=? AND state='archived'";
            db.execute(sql, [key])?;
        }
    }
    let title: Option<String> = src
        .query_row(
            "SELECT title FROM main.orchestration_v2_projection_threads WHERE thread_id=?",
            [key],
            |r| r.get(0),
        )
        .optional()?;
    let leads: bool = db.query_row(
        "SELECT NOT EXISTS(SELECT 1 FROM t3_copies WHERE thread=?1 AND state='current' AND there<>?2)",
        params![thread, key],
        |r| r.get(0),
    )?;
    if let Some(title) = title.filter(|_| leads) {
        follow::entitle(db, (key, thread), &title)?;
    }
    Ok(report.imported)
}

/// Bring what was said in the copies during a whole import.
pub(super) fn gather(src: &Connection, db: &Connection, files: &archive::Files) -> Result<usize> {
    let mut read = db.prepare(&format!(
        "SELECT c.there,c.thread {MADE} AND t.status<>'running' LIMIT 100000"
    ))?;
    let all: Vec<(String, i64)> = read
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<rusqlite::Result<_>>()?;
    let mut taken = 0_usize;
    for (key, thread) in &all {
        taken = taken.saturating_add(take(src, db, files, (key, *thread))?);
    }
    Ok(taken)
}

/// Hide the copies from every query that follows, as they are no threads of
/// their own. The table stands in for T3's on this connection only.
pub(super) fn hide(src: &Connection, db: &Connection) -> Result<()> {
    let mut read = db.prepare(&format!("SELECT c.there {MADE} LIMIT 100000"))?;
    let keys: Vec<String> = read
        .query_map([], |r| r.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    if keys.is_empty() {
        return Ok(());
    }
    src.execute_batch(
        "CREATE TEMP TABLE IF NOT EXISTS orchestration_v2_projection_threads AS
         SELECT * FROM main.orchestration_v2_projection_threads",
    )?;
    src.execute(
        "DELETE FROM temp.orchestration_v2_projection_threads
         WHERE thread_id IN (SELECT value FROM json_each(?))",
        [serde_json::to_string(&keys)?],
    )?;
    Ok(())
}

/// Whether an agent is at work in this thread there.
pub(super) fn busy(src: &Connection, key: &str) -> Result<bool> {
    Ok(src
        .prepare_cached(
            "SELECT EXISTS(SELECT 1 FROM orchestration_v2_projection_runs WHERE thread_id=?
              AND status NOT IN ('completed','failed','interrupted','cancelled','rolled_back'))",
        )?
        .query_row([key], |r| r.get(0))?)
}
