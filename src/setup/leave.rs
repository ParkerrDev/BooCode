//! Emptying T3 Code after its threads are here. This is the only code that
//! removes anything of T3 Code's, and it goes only once every thread is known
//! to be saved in this workspace and nothing else has the database open.
use super::t3;
use crate::{Error, Result, Store, check};
use rusqlite::{Connection, OpenFlags};
use std::{fs, path::Path, time::Duration};

impl Store {
    /// Bring over what is new, then empty T3 Code. Settings, accounts,
    /// projects, checkouts and worktrees stay. Returns the bytes given back,
    /// or none when T3 Code is open and has to be closed first.
    /// # Errors
    /// Removes nothing when any thread, message or check of the saved copy is
    /// off.
    pub fn leave_t3(&self, home: &Path) -> Result<Option<u64>> {
        if t3::open(home) {
            return Ok(None);
        }
        let path = t3::database(home)
            .ok_or_else(|| Error::Invalid("T3 Code has no threads here".into()))?;
        let source = Connection::open_with_flags(&path, OpenFlags::SQLITE_OPEN_READ_WRITE)?;
        source.busy_timeout(Duration::from_secs(2))?;
        if !alone(&source) {
            return Ok(None);
        }
        let before = version(&source)?;
        self.follow(false, &[])?;
        self.take_over(&path, &[], &|_| ())?;
        self.verify(&source)?;
        // From here nobody else can write to it, and nobody did meanwhile.
        if source.execute_batch("BEGIN EXCLUSIVE").is_err()
            || version(&source)? != before
            || t3::open(home)
        {
            return Ok(None);
        }
        let files = t3::files(home);
        let bytes = t3::bytes(&files);
        for file in &files {
            fs::remove_file(file)?;
        }
        settle(&path);
        Ok(Some(bytes))
    }

    /// Every one of the person's threads is here, with what they wrote, and
    /// this workspace's own file is sound.
    fn verify(&self, source: &Connection) -> Result<()> {
        let db = self.writer()?;
        db.query_row("PRAGMA wal_checkpoint(FULL)", [], |_| Ok(()))?;
        let sound: String = db.query_row("PRAGMA quick_check(1)", [], |r| r.get(0))?;
        check(sound == "ok", "The saved copy did not pass its check")?;
        check(
            self.has_all(source)?,
            "A thread is not in BooCode yet, so nothing was removed",
        )
    }
}

/// Leaving the shared journal needs the database to oneself.
fn alone(db: &Connection) -> bool {
    let mode = db.query_row("PRAGMA journal_mode=DELETE", [], |r| r.get::<_, String>(0));
    mode.is_ok_and(|mode| mode == "delete")
}

/// Giving back gigabytes keeps the disk busy for a while. Wait for it here, so
/// it does not hold up what the person does next.
fn settle(path: &Path) {
    #[cfg(target_os = "linux")]
    if let Some(folder) = path.parent().and_then(|dir| fs::File::open(dir).ok()) {
        let _settled = rustix::fs::syncfs(folder);
    }
    #[cfg(not(target_os = "linux"))]
    let _ = path;
}

fn version(db: &Connection) -> Result<i64> {
    Ok(db.query_row("PRAGMA data_version", [], |r| r.get(0))?)
}
