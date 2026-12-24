//! Back to a first start, and back from there. Everything is put aside in
//! `backups`, inside of the workspace folder. Nothing outside of it is
//! touched and nothing of the person's is deleted.
use super::{
    earlier,
    moves::{self, Moves},
};
use crate::{Error, Result, Store, check, lock::Lock};
use rusqlite::{Connection, OpenFlags};
use std::{
    fs::{self, DirBuilder, File, TryLockError},
    os::unix::fs::DirBuilderExt,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

/// What the installer put here, and folders whose place matters.
const STAYS: [&str; 17] = [
    "backups",
    "install.json",
    "integrations",
    "openair",
    "crash",
    "key.lua",
    "refresh-watchers",
    "added-widget",
    "skills",
    "agents",
    "market",
    "Projects",
    "scratch",
    "worktrees",
    "ports.lock",
    "upstream.lock",
    moves::LIST,
];

/// The most setups that are kept. After that the person clears some.
pub const KEPT: usize = 20;
/// A setup nothing was ever done in. The next one takes its place, so
/// starting over again and again does not fill the backups.
const UNUSED: &str = "backups/unused";
/// Room a first start needs for its own files.
const ROOM: u64 = 64 << 20;
/// How long a check by the clock may take before it counts as being in the way.
const PATIENCE: Duration = Duration::from_secs(10);

/// How the lock of a thread or page that is open in a terminal ends.
const SEAT: &str = ".seat";

fn stays(name: &str) -> bool {
    STAYS.contains(&name) || name.starts_with("bindings.before")
}

/// What is in a folder and is part of a setup.
fn parts(folder: &Path) -> Result<Vec<String>> {
    let mut names = Vec::new();
    for entry in fs::read_dir(folder)?.take(65_536) {
        let name = entry?.file_name();
        names.extend(name.into_string().ok().filter(|n| !stays(n)));
    }
    Ok(names)
}

/// Who holds a lock, in words, and whether it lets go by itself.
fn holder(name: &str) -> (&'static str, bool) {
    if name.starts_with("desktop-") || name.starts_with("terminal-") {
        ("Close BooCode first. It is open in a window", false)
    } else if name.ends_with(SEAT) {
        ("Close BooCode first. It is open in a terminal", false)
    } else if name.starts_with("thread-") || name == "ports.lock" {
        ("An agent is still working. Stop it first", false)
    } else {
        ("BooCode is syncing or checking. Try again soon", true)
    }
}

/// Every lock there is, those of the terminals in a folder of their own.
fn locks(folder: &Path) -> Result<Vec<PathBuf>> {
    let mut found = Vec::new();
    for (place, end) in [(folder.to_owned(), ".lock"), (folder.join("seats"), SEAT)] {
        let entries = match fs::read_dir(place) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
            entries => entries?,
        };
        for entry in entries.take(65_536) {
            let entry = entry?;
            if entry.file_name().to_string_lossy().ends_with(end) {
                found.push(entry.path());
            }
        }
    }
    Ok(found)
}

/// Take every lock a window, terminal, sync or turn holds while it works.
fn hold(folder: &Path) -> Result<Vec<Lock>> {
    let began = Instant::now();
    let mut held = Vec::new();
    for path in locks(folder)? {
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        let (words, passes) = holder(&name);
        loop {
            match Lock::acquire(File::options().write(true).open(&path)?) {
                Ok(lock) => break held.push(lock),
                Err(TryLockError::Error(error)) => return Err(error.into()),
                Err(TryLockError::WouldBlock) => {
                    check(passes && began.elapsed() < PATIENCE, words)?;
                }
            }
            std::thread::sleep(Duration::from_millis(100));
        }
    }
    Ok(held)
}

/// See that nobody else has this database open, and leave all that was written
/// in its one file.
fn close(path: &Path) -> Result<()> {
    if !path.is_file() {
        return Ok(());
    }
    let db = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_WRITE)?;
    db.busy_timeout(Duration::from_secs(5))?;
    db.pragma_update(None, "locking_mode", "exclusive")?;
    db.execute_batch("BEGIN EXCLUSIVE; COMMIT")
        .map_err(|_| Error::Invalid("Something still uses BooCode here. Close it first".into()))?;
    let left: i64 = db.query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |r| r.get(0))?;
    check(left == 0, "BooCode could not finish writing. Try again")
}

/// Every lock, and both databases closed.
fn quiet(folder: &Path) -> Result<Vec<Lock>> {
    let held = hold(folder)?;
    close(&folder.join("state.db"))?;
    close(&folder.join("pairing.db"))?;
    Ok(held)
}

/// A first start that has no room would leave the person with no app at all.
fn room(folder: &Path) -> Result<()> {
    let stat = rustix::fs::statvfs(folder).map_err(std::io::Error::from)?;
    check(
        stat.f_bavail.saturating_mul(stat.f_frsize) >= ROOM,
        "The disk is full. Free 64 MB first",
    )
}

fn now() -> Result<u64> {
    let now = time::OffsetDateTime::now_utc();
    let year = u64::try_from(now.year()).map_err(|_| Error::Invalid("Check the clock".into()))?;
    let parts = [
        now.month().into(),
        now.day(),
        now.hour(),
        now.minute(),
        now.second(),
    ];
    Ok(parts.into_iter().fold(year, |all, part| {
        all.saturating_mul(100).saturating_add(part.into())
    }))
}

/// A folder of its own for this setup, always after the ones before it.
fn place(folder: &Path) -> Result<PathBuf> {
    let last = earlier::moments(folder).first().copied().unwrap_or(0);
    for moment in (now()?.max(last.saturating_add(1))..).take(64) {
        let place = Path::new("backups").join(earlier::name(moment));
        match DirBuilder::new().mode(0o700).create(folder.join(&place)) {
            Ok(()) => return Ok(place),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => (),
            Err(e) => return Err(e.into()),
        }
    }
    Err(Error::Invalid("Try again in a minute".into()))
}

/// The one place for a setup nobody used. What was in it had nothing in it.
fn unused(folder: &Path) -> Result<PathBuf> {
    let place = PathBuf::from(UNUSED);
    match fs::remove_dir_all(folder.join(&place)) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e.into()),
        _ => DirBuilder::new().mode(0o700).create(folder.join(&place))?,
    }
    Ok(place)
}

/// Everything of this setup, on its way to `target`.
fn away(folder: &Path, target: &Path) -> Result<Moves> {
    let names = parts(folder)?.into_iter();
    Ok(names.map(|n| (n.clone().into(), target.join(n))).collect())
}

fn home() -> Result<PathBuf> {
    Store::home().ok_or_else(|| Error::Invalid("Set HOME".into()))
}

/// Put this machine's `BooCode` back to a first start. The old setup, with its
/// threads, goes to `backups/setup-DATE`, which is returned. [`undo`] brings
/// it back. One that nothing was done in is not kept.
/// # Errors
/// Refuses while anything of `BooCode` is running, and puts everything back
/// when a part cannot be moved.
pub fn reset() -> Result<Option<PathBuf>> {
    put_aside(&home()?)
}

/// Bring a setup from before a reset back as it was, the latest or the one
/// from `moment`.
/// # Errors
/// Refuses when there is none, when something new would be lost, and while
/// anything of `BooCode` is running.
pub fn undo(moment: Option<u64>) -> Result<()> {
    bring_back(&home()?, moment)
}

pub(super) fn put_aside(folder: &Path) -> Result<Option<PathBuf>> {
    let finished = moves::finish(folder)?;
    if finished && !folder.join("state.db").exists() {
        let last = earlier::moments(folder).first().copied();
        return Ok(last.map(|at| folder.join("backups").join(earlier::name(at))));
    }
    check(
        folder.join("state.db").is_file(),
        "BooCode is already at its first start",
    )?;
    room(folder)?;
    let _held = quiet(folder)?;
    DirBuilder::new()
        .mode(0o700)
        .recursive(true)
        .create(folder.join("backups"))?;
    let blank = earlier::untouched(folder);
    let target = if blank {
        unused(folder)?
    } else {
        check(
            earlier::moments(folder).len() < KEPT,
            "20 earlier setups are kept. Delete some from the backups folder first",
        )?;
        place(folder)?
    };
    let done = away(folder, &target).and_then(|moves| moves::run(folder, &moves));
    if done.is_err() {
        // Only an empty one goes.
        let _gone = fs::remove_dir(folder.join(&target));
    }
    done.map(|()| (!blank).then(|| folder.join(target)))
}

pub(super) fn bring_back(folder: &Path, moment: Option<u64>) -> Result<()> {
    moves::finish(folder)?;
    let known = earlier::moments(folder);
    let wanted = moment.map_or(known.first(), |m| known.iter().find(|k| **k == m));
    let wanted = wanted.ok_or_else(|| Error::Invalid("There is no such earlier setup".into()))?;
    let _held = quiet(folder)?;
    check(
        earlier::untouched(folder),
        "There is something new in BooCode. Reset it first, then bring the earlier one back",
    )?;
    let from = Path::new("backups").join(earlier::name(*wanted));
    let mut moves = away(folder, &unused(folder)?)?;
    let names = parts(&folder.join(&from))?.into_iter();
    moves.extend(names.map(|n| (from.join(&n), n.into())));
    moves::run(folder, &moves)?;
    // It has nothing in it any more.
    let _gone = fs::remove_dir(folder.join(from));
    Ok(())
}
