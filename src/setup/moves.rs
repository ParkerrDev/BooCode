//! Files put aside, or back, all together or not at all. What is about to
//! move is written down first, so a move that was cut short by a crash or a
//! power cut is finished the next time the workspace opens.
use crate::{Error, Result, check, lock::Lock};
use std::{
    fs::{self, File, TryLockError},
    io::{Read, Write},
    path::{Component, Path, PathBuf},
};

/// The list, while its files are moving.
pub(super) const LIST: &str = "reset.json";
const LIMIT: u64 = 32 << 20;

/// From and to, both inside of the workspace folder.
pub(super) type Moves = Vec<(PathBuf, PathBuf)>;

fn there(path: &Path) -> bool {
    path.symlink_metadata().is_ok()
}

/// One move. It is left out when it was done before.
fn carry(folder: &Path, from: &Path, to: &Path) -> Result<()> {
    let (from, to) = (folder.join(from), folder.join(to));
    if there(&from) && !there(&to) {
        fs::rename(from, to)?;
    }
    Ok(())
}

/// Everything that was moved is on the disk before the list goes.
fn settle(folder: &Path, moves: &Moves) -> Result<()> {
    let mut folders: Vec<_> = moves
        .iter()
        .flat_map(|(from, to)| [from.parent(), to.parent()])
        .flatten()
        .collect();
    folders.sort_unstable();
    folders.dedup();
    for inside in folders {
        File::open(folder.join(inside))?.sync_all()?;
    }
    fs::remove_file(folder.join(LIST))?;
    File::open(folder)?.sync_all()?;
    Ok(())
}

/// Move all of them. When one cannot be moved, the ones before it go back.
pub(super) fn run(folder: &Path, moves: &Moves) -> Result<()> {
    let mut list = tempfile::NamedTempFile::new_in(folder)?;
    list.write_all(&serde_json::to_vec(moves)?)?;
    list.as_file().sync_all()?;
    // Whoever finds the list can tell that it is being worked on.
    let _held = Lock::acquire(list.reopen()?).map_err(|_| busy())?;
    list.persist_noclobber(folder.join(LIST))
        .map_err(|e| e.error)?;
    File::open(folder)?.sync_all()?;
    for (done, (from, to)) in moves.iter().enumerate() {
        if let Err(error) = carry(folder, from, to) {
            for (from, to) in moves.iter().take(done).rev() {
                carry(folder, to, from)?;
            }
            settle(folder, moves)?;
            return Err(error);
        }
    }
    settle(folder, moves)
}

fn busy() -> Error {
    Error::Invalid("BooCode is being reset. Try again in a moment".into())
}

/// Finish what was cut short. False when there was nothing to finish.
/// # Errors
/// Says so while another process is still at it.
pub(crate) fn finish(folder: &Path) -> Result<bool> {
    let place = folder.join(LIST);
    if !there(&place) {
        return Ok(false);
    }
    let Ok(list) = File::open(&place) else {
        return Ok(false);
    };
    let _held = Lock::acquire(list.try_clone()?).map_err(|e| match e {
        TryLockError::WouldBlock => busy(),
        TryLockError::Error(e) => e.into(),
    })?;
    // It was done while this one waited its turn.
    if !there(&place) {
        return Ok(false);
    }
    let mut body = Vec::new();
    list.take(LIMIT).read_to_end(&mut body)?;
    let moves: Moves = serde_json::from_slice(&body)?;
    let inside = |path: &Path| path.components().all(|c| matches!(c, Component::Normal(_)));
    check(
        moves.iter().all(|(from, to)| inside(from) && inside(to)),
        "The list of files to move is damaged",
    )?;
    for (from, to) in &moves {
        carry(folder, from, to)?;
    }
    settle(folder, &moves)?;
    Ok(true)
}
