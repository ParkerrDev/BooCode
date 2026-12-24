//! What the sidebar shows and changes about a thread besides its messages:
//! its title, project, group, pin, snooze and archive, and the facts that
//! make up a row.
mod blank;
mod facts;
mod place;
mod projects;
mod remove;
mod snooze;
#[cfg(test)]
mod tests;

pub use facts::{Facts, Sidebar};
pub use place::Place;
pub use projects::ProjectRemoval;
pub(crate) use projects::remove as drop_project;
pub use remove::Removal;
pub use snooze::Wake;

use crate::{Error, Result, Store, check};
use rusqlite::{Connection, OptionalExtension, params};

/// The next thread's number, which a deleted thread never gives up.
macro_rules! next_thread {
    () => {
        "(SELECT 1+max(coalesce((SELECT max(id) FROM threads),0),coalesce((SELECT max(thread) FROM deleted_threads),0)))"
    };
}
pub(crate) use next_thread;

const MAX_TITLE: usize = 256;
const MAX_GROUP: usize = 32;

/// One change to where a thread sits in the sidebar.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mark {
    Pin(bool),
    Settle(bool),
    Archive(bool),
    /// Hide the thread until a Unix time, or until it is woken by hand.
    Snooze(Option<i64>),
    Wake,
    Unread(bool),
}

/// A thread's place before a [`Mark`], which undoes it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Before {
    pinned: Option<i64>,
    settled: Option<i64>,
    archived: Option<i64>,
    snoozed: Option<i64>,
    wake: Option<i64>,
}

/// When a [`Store::move_thread`] takes effect.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Moved {
    Now,
    /// Once the agent working in it ends its turn.
    WhenDone,
}

fn status(db: &Connection, thread: i64) -> Result<String> {
    db.query_row("SELECT status FROM threads WHERE id=?", [thread], |r| {
        r.get(0)
    })
    .optional()?
    .ok_or_else(|| Error::Invalid("This thread is no longer in this workspace".into()))
}

fn before(db: &Connection, thread: i64) -> Result<Before> {
    Ok(db
        .query_row(
            "SELECT pinned,settled,archived,snoozed,wake FROM thread_state WHERE thread=?",
            [thread],
            |r| {
                Ok(Before {
                    pinned: r.get(0)?,
                    settled: r.get(1)?,
                    archived: r.get(2)?,
                    snoozed: r.get(3)?,
                    wake: r.get(4)?,
                })
            },
        )
        .optional()?
        .unwrap_or_default())
}

/// As in T3 Code, settling unpins and wakes a thread, and pinning brings a
/// settled or snoozed one back.
fn change(mark: Mark) -> &'static str {
    match mark {
        Mark::Pin(true) => {
            "pinned=coalesce(pinned,unixepoch()),settled=NULL,snoozed=NULL,wake=NULL"
        }
        Mark::Pin(false) => "pinned=NULL",
        Mark::Settle(true) => "settled=unixepoch(),pinned=NULL,snoozed=NULL,wake=NULL",
        Mark::Settle(false) => "settled=NULL",
        Mark::Archive(true) => "archived=unixepoch()",
        Mark::Archive(false) => "archived=NULL",
        Mark::Snooze(_) => "snoozed=unixepoch(),wake=?2",
        Mark::Wake => "snoozed=NULL,wake=NULL",
        Mark::Unread(true) => "unread=1",
        // Reading a thread also acknowledges that its snooze ran out.
        Mark::Unread(false) => {
            "unread=0,snoozed=CASE WHEN wake<=unixepoch() THEN NULL ELSE snoozed END,
             wake=CASE WHEN wake<=unixepoch() THEN NULL ELSE wake END"
        }
    }
}

/// Take over the pins, snoozes and archive kept from T3 Code. A thread that
/// already has a place here keeps it.
pub(crate) fn adopt_t3(db: &Connection) -> Result<()> {
    db.execute(
        "INSERT OR IGNORE INTO thread_state(thread,pinned,settled,archived,snoozed,wake)
         SELECT thread,unixepoch(state->>'$.pinnedAt'),
          CASE state->>'$.settledOverride' WHEN 'settled' THEN unixepoch(state->>'$.settledAt') END,
          unixepoch(state->>'$.archivedAt'),
          CASE WHEN unixepoch(state->>'$.snoozedUntil')>unixepoch()
           THEN coalesce(unixepoch(state->>'$.snoozedAt'),unixepoch()) END,
          CASE WHEN unixepoch(state->>'$.snoozedUntil')>unixepoch()
           AND state->>'$.snoozedUntil'<'9999' THEN unixepoch(state->>'$.snoozedUntil') END
         FROM t3_thread_state WHERE json_valid(state)
          AND coalesce(state->>'$.pinnedAt',state->>'$.settledAt',state->>'$.archivedAt',
           state->>'$.snoozedUntil') IS NOT NULL",
        [],
    )?;
    Ok(())
}

impl Store {
    /// Pin, settle, archive, snooze or mark a thread. Returns its earlier
    /// place for [`Store::restore_thread`].
    /// # Errors
    /// Rejects an unknown thread, a past wake time, archiving or marking a
    /// running thread, and snoozing one that waits for an answer.
    pub fn mark_thread(&self, thread: i64, mark: Mark) -> Result<Before> {
        self.write(|db| {
            let running = status(db, thread)? == "running";
            let wake = match mark {
                Mark::Archive(true) => {
                    check(!running, "Stop the agent before archiving this thread")?;
                    None
                }
                Mark::Unread(true) => {
                    check(!running, "This thread is still running")?;
                    None
                }
                Mark::Snooze(wake) => {
                    let waiting: bool = db.query_row(
                        "SELECT EXISTS(SELECT 1 FROM bs_permissions WHERE thread=? AND decision IS NULL)",
                        [thread],
                        |r| r.get(0),
                    )?;
                    check(!waiting, "Answer the pending approval before snoozing")?;
                    let now: i64 = db.query_row("SELECT unixepoch()", [], |r| r.get(0))?;
                    check(
                        wake.is_none_or(|at| at > now),
                        "That snooze time has passed. Choose another time.",
                    )?;
                    wake
                }
                _ => None,
            };
            let old = before(db, thread)?;
            db.execute(
                "INSERT OR IGNORE INTO thread_state(thread) VALUES(?)",
                [thread],
            )?;
            let sql = format!(
                "UPDATE thread_state SET {} WHERE thread=?1 AND ?2 IS ?2",
                change(mark)
            );
            db.execute(&sql, params![thread, wake])?;
            Ok(old)
        })
    }

    /// Put a thread back where it was before a [`Store::mark_thread`].
    /// # Errors
    /// Rejects an unknown thread.
    pub fn restore_thread(&self, thread: i64, old: &Before) -> Result<()> {
        self.write(|db| {
            status(db, thread)?;
            db.execute(
                "INSERT INTO thread_state(thread,pinned,settled,archived,snoozed,wake)
                 VALUES(?,?,?,?,?,?) ON CONFLICT(thread) DO UPDATE SET pinned=excluded.pinned,
                  settled=excluded.settled,archived=excluded.archived,
                  snoozed=excluded.snoozed,wake=excluded.wake",
                params![
                    thread,
                    old.pinned,
                    old.settled,
                    old.archived,
                    old.snoozed,
                    old.wake
                ],
            )?;
            Ok(())
        })
    }

    /// Whether a thread was deleted, here or by another process.
    /// # Errors
    /// Returns storage errors.
    pub fn thread_deleted(&self, thread: i64) -> Result<bool> {
        Ok(self.db()?.query_row(
            "SELECT EXISTS(SELECT 1 FROM deleted_threads WHERE thread=?)",
            [thread],
            |r| r.get(0),
        )?)
    }

    /// Ask whichever process runs a thread to stop its turn.
    /// # Errors
    /// Reports a thread that is not running or already stops.
    pub fn stop_thread(&self, thread: i64) -> Result<()> {
        let turn: Option<String> = self
            .db()?
            .query_row(
                "SELECT turn FROM live_turns WHERE thread=?",
                [thread],
                |r| r.get(0),
            )
            .optional()?;
        let turn = turn.ok_or_else(|| Error::Invalid("This thread is not running".into()))?;
        self.stop_turn(thread, &turn, crate::Origin::Local)
    }

    /// Give a thread a new title.
    /// # Errors
    /// Rejects an unknown thread and an empty, long or multi-line title.
    pub fn rename_thread(&self, thread: i64, title: &str) -> Result<()> {
        let title = title.trim();
        check(!title.is_empty(), "Enter a title")?;
        check(
            title.chars().count() <= MAX_TITLE && !title.chars().any(char::is_control),
            "Use one line of up to 256 characters",
        )?;
        self.write(|db| {
            status(db, thread)?;
            db.execute(
                "UPDATE threads SET title=? WHERE id=?",
                params![title, thread],
            )?;
            Ok(())
        })
    }

    /// Put a thread in a sidebar group, or take it out of its group.
    /// # Errors
    /// Rejects an unknown thread and an unusable group name.
    pub fn group_thread(&self, thread: i64, group: Option<&str>) -> Result<()> {
        let group = group.map(str::trim);
        check(
            group.is_none_or(|g| {
                !g.is_empty() && g.chars().count() <= MAX_GROUP && !g.chars().any(char::is_control)
            }),
            "Use a group name of up to 32 characters",
        )?;
        self.write(|db| {
            status(db, thread)?;
            match group {
                Some(name) => db.execute(
                    "INSERT OR REPLACE INTO thread_groups VALUES(?,?)",
                    params![thread, name],
                )?,
                None => db.execute("DELETE FROM thread_groups WHERE thread=?", [thread])?,
            };
            Ok(())
        })
    }

    /// Move a thread and its side threads to another project. They then work
    /// in that project's folder. While one of them runs, the move waits for it.
    /// # Errors
    /// Rejects an unknown project and a side thread on its own.
    pub fn move_thread(&self, thread: i64, project: i64) -> Result<Moved> {
        let _guard = if self.inspect(thread)?.running() {
            None
        } else {
            Some(self.lock(thread)?)
        };
        self.write(|db| {
            status(db, thread)?;
            let (side, deep): (bool, bool) = db.query_row(
                "SELECT (SELECT parent FROM threads WHERE id=?1) IS NOT NULL,
                 EXISTS(SELECT 1 FROM threads c JOIN threads g ON g.parent=c.id WHERE c.parent=?1)",
                [thread],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )?;
            check(!side, "A side thread stays in its parent's project")?;
            check(!deep, "Its side threads have side threads of their own")?;
            let known: bool = db.query_row(
                "SELECT EXISTS(SELECT 1 FROM projects WHERE id=?)",
                [project],
                |r| r.get(0),
            )?;
            check(known, "That project is no longer in this workspace")?;
            db.execute("DELETE FROM thread_groups WHERE thread=?", [thread])?;
            db.execute(
                "INSERT OR REPLACE INTO thread_moves VALUES(?,?)",
                params![thread, project],
            )?;
            // Moves it now when nothing in it runs. See `move_when_idle`.
            db.execute("UPDATE threads SET status=status WHERE id=?", [thread])?;
            let waits: bool = db.query_row(
                "SELECT EXISTS(SELECT 1 FROM thread_moves WHERE thread=?)",
                [thread],
                |r| r.get(0),
            )?;
            Ok(if waits { Moved::WhenDone } else { Moved::Now })
        })
    }

    /// Keep a project at the top of the sidebar, or let it go back.
    /// # Errors
    /// Rejects an unknown project.
    pub fn pin_project(&self, project: i64, on: bool) -> Result<()> {
        self.write(|db| {
            if on {
                db.execute(
                    "INSERT OR IGNORE INTO project_pins VALUES(?,unixepoch())",
                    [project],
                )?;
            } else {
                db.execute("DELETE FROM project_pins WHERE project=?", [project])?;
            }
            Ok(())
        })
    }
}
