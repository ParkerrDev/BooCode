//! Staying in step with T3 Code while both are in use. What is new there
//! arrives here by itself: finished turns of threads that changed since the
//! last look. A thread that went on here is left alone from then on, unless
//! T3 Code has a copy of it from here: then both sides may go on with it.
use super::{
    ImportReport, Own, archive, copies, import_thread, only_own, pending, preferences, projects,
    turns,
};
use crate::{Result, Store};
use rusqlite::{Connection, OpenFlags, OptionalExtension, params};
use std::path::{Path, PathBuf};

/// How T3 Code is followed.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Follow {
    pub active: bool,
    /// The providers in T3 Code whose threads stay there.
    pub without: Vec<String>,
    since: String,
}

/// What one look brought.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Followed {
    /// Messages that were not here yet.
    pub messages: usize,
    /// Threads that could not be read. They are tried again once they change.
    pub skipped: usize,
}

struct Changed {
    key: String,
    title: String,
    updated: String,
}

impl Store {
    /// # Errors
    /// Returns storage errors.
    pub fn following(&self) -> Result<Follow> {
        let row = self
            .db()?
            .query_row(
                "SELECT active,since,without FROM t3_follow WHERE id=1",
                [],
                |r| Ok((r.get(0)?, r.get(1)?, r.get::<_, String>(2)?)),
            )
            .optional()?;
        let Some((active, since, without)) = row else {
            return Ok(Follow::default());
        };
        Ok(Follow {
            active,
            without: serde_json::from_str(&without)?,
            since,
        })
    }

    /// Follow T3 Code from now on, or stop. The first look after a change of
    /// what is left out goes through everything.
    /// # Errors
    /// Returns storage errors.
    pub fn follow(&self, active: bool, without: &[String]) -> Result<()> {
        let without = serde_json::to_string(without)?;
        self.change(
            "INSERT INTO t3_follow(id,active,without) VALUES(1,?1,?2)
             ON CONFLICT(id) DO UPDATE SET active=?1,without=?2,
              since=CASE WHEN without=?2 THEN since ELSE '' END",
            params![active, without],
        )
        .map(drop)
    }

    /// Threads of T3 Code whose thread was deleted here.
    pub(super) fn gone(&self) -> Result<Vec<String>> {
        let db = self.db()?;
        let mut read = db.prepare(
            "SELECT source FROM t3_gone UNION SELECT there FROM t3_copies
             WHERE thread NOT IN (SELECT id FROM threads) LIMIT 100000",
        )?;
        let rows = read.query_map([], |r| r.get(0))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Threads deleted here may come back with the next import.
    pub(crate) fn forget_gone(&self) -> Result<()> {
        // Of a thread and its copies only the fullest one comes back.
        self.write(|db| {
            db.execute_batch(
                "DELETE FROM t3_gone;
                 DELETE FROM t3_copies WHERE state='current'
                  AND thread NOT IN (SELECT id FROM threads)",
            )?;
            Ok(())
        })
    }

    /// Bring over what is new in T3 Code, when it is followed.
    /// # Errors
    /// Reports a database that cannot be read. One damaged thread is skipped.
    pub fn catch_up(&self, home: &Path) -> Result<Followed> {
        let follow = self.following()?;
        let path = database(home);
        if !follow.active || !path.is_file() {
            return Ok(Followed::default());
        }
        let mut source = open(&path)?;
        let read = source.transaction()?;
        if !turns::known(&read)? {
            return Ok(Followed::default());
        }
        let own = Own {
            without: follow.without.clone(),
            gone: self.gone()?,
            since: Some(follow.since.clone()),
            shared: copies::shared(&self.db()?)?,
        };
        only_own(&read, &own)?;
        let changed = changed(&read)?;
        let Some(last) = changed.last() else {
            return Ok(Followed::default());
        };
        // Nothing but the newest from the last look, seen again.
        if changed.len() == 1 && last.updated == follow.since {
            return Ok(Followed::default());
        }
        let config = preferences::Config::read(&path, self.configured()?)?;
        let files = archive::Files::open(&path, true)?;
        self.write(|db| {
            copies::hide(&read, db)?;
            projects(&read, db, true)?;
            let (done, since) = bring(&read, db, (&config, &files), &changed)?;
            pending::sessions(&read, db)?;
            db.execute(
                "UPDATE t3_follow SET since=? WHERE id=1 AND active AND since=?",
                [&since, &follow.since],
            )?;
            Ok(done)
        })
    }
}

pub(super) fn database(home: &Path) -> PathBuf {
    home.join(".t3/userdata/statev2.sqlite")
}

/// T3 Code's database, only to read.
pub(super) fn open(path: &Path) -> Result<Connection> {
    let source = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    source.pragma_update(None, "trusted_schema", false)?;
    source.busy_timeout(std::time::Duration::from_secs(2))?;
    Ok(source)
}

/// The latest change there is.
pub(super) fn newest(src: &Connection) -> Result<Option<String>> {
    let table = "orchestration_v2_projection_threads";
    if !src.column_exists(None, table, "updated_at")? {
        return Ok(None);
    }
    let sql = format!("SELECT max(updated_at) FROM {table}");
    Ok(src.query_row(&sql, [], |r| r.get(0))?)
}

/// Everything up to here was brought by an import.
pub(super) fn reached(db: &Connection, since: &str) -> Result<()> {
    db.execute(
        "UPDATE t3_follow SET since=? WHERE id=1 AND active",
        [since],
    )?;
    Ok(())
}

/// The threads that changed, the oldest change first.
fn changed(src: &Connection) -> Result<Vec<Changed>> {
    let mut stmt = src.prepare(
        "SELECT t.thread_id,t.title,t.updated_at FROM orchestration_v2_projection_threads t
         JOIN projection_projects p USING(project_id)
         WHERE t.deleted_at IS NULL AND p.deleted_at IS NULL ORDER BY t.updated_at LIMIT 4096",
    )?;
    let rows = stmt.query_map([], |r| {
        Ok(Changed {
            key: r.get(0)?,
            title: r.get(1)?,
            updated: r.get(2)?,
        })
    })?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// Every change, each on its own. Returns also how far this look went: not
/// past a thread that is at work here, which is read once it is done.
fn bring(
    src: &Connection,
    db: &Connection,
    from: (&preferences::Config, &archive::Files),
    changed: &[Changed],
) -> Result<(Followed, String)> {
    let mut done = Followed::default();
    let mut since = String::new();
    let mut held = false;
    let mut began = std::time::Instant::now();
    for thread in changed {
        if began.elapsed() >= super::BREATH {
            crate::store::breathe(db)?;
            began = std::time::Instant::now();
        }
        let at = copies::standing(db, &thread.key)?.unwrap_or_default();
        let ours = at.local && !at.shared;
        held = held || (at.running && !ours);
        if !held {
            since.clone_from(&thread.updated);
        }
        if ours || at.running {
            continue;
        }
        db.execute_batch("SAVEPOINT one")?;
        let brought = if at.shared {
            copies::take(src, db, from.1, (&thread.key, at.thread))
        } else {
            one(src, db, from, thread)
        };
        if let Ok(messages) = brought {
            done.messages = done.messages.saturating_add(messages);
        } else {
            db.execute_batch("ROLLBACK TO one")?;
            done.skipped = done.skipped.saturating_add(1);
        }
        db.execute_batch("RELEASE one")?;
    }
    if since.is_empty() {
        // Everything new waits for the first one, so look from there again.
        since = changed.first().map_or_default(|t| t.updated.clone());
    }
    Ok((done, since))
}

fn one(
    src: &Connection,
    db: &Connection,
    (config, files): (&preferences::Config, &archive::Files),
    thread: &Changed,
) -> Result<usize> {
    let mut stmt = src.prepare_cached(
        "SELECT t.thread_id,t.project_id,t.title,t.default_provider,p.title,p.workspace_root,
          json_extract(t.payload_json,'$.worktreePath'),json_extract(t.payload_json,'$.modelSelection')
         FROM orchestration_v2_projection_threads t JOIN projection_projects p USING(project_id)
         WHERE t.thread_id=?",
    )?;
    let mut rows = stmt.query([&thread.key])?;
    let Some(row) = rows.next()? else {
        return Ok(0);
    };
    let adapter: String = row.get(3)?;
    let names = (
        thread.key.as_str(),
        thread.title.as_str(),
        config.profile_name(&adapter),
    );
    let (id, _) = import_thread(db, row, names, true)?;
    if let Some(json) = row.get::<_, Option<String>>(7)? {
        config.set_model(db, id, &adapter, &json)?;
    }
    entitle(db, (&thread.key, id), &thread.title)?;
    let mut report = ImportReport::default();
    turns::thread(src, db, (&thread.key, id, false), files, &mut report)?;
    Ok(report.imported)
}

/// Follow a new title, unless the person gave the thread another one here.
pub(super) fn entitle(db: &Connection, (key, thread): (&str, i64), title: &str) -> Result<()> {
    db.prepare_cached(
        "UPDATE threads SET title=?2 WHERE id=?3 AND title<>?2
          AND title=(SELECT title FROM t3_titles WHERE source=?1)",
    )?
    .execute(params![key, title, thread])?;
    db.prepare_cached(
        "INSERT INTO t3_titles VALUES(?1,?2) ON CONFLICT(source) DO UPDATE SET title=?2",
    )?
    .execute([key, title])?;
    Ok(())
}
