//! Which secrets got out, or nearly did: one JSON line each, in
//! `~/.local/state/keep/exposures.jsonl`. Names, places and times only, never
//! a value.

use crate::item::Item;
use crate::paths;
use nix::fcntl::{Flock, FlockArg};
use serde::{Deserialize, Serialize};
use std::io::Write as _;
use std::path::PathBuf;

/// The most lines kept. The oldest go first.
const MOST: usize = 500;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Exposure {
    pub at: String,
    pub name: String,
    pub label: String,
    /// Where it was seen: "a message", "Bash output".
    pub place: String,
    /// A model saw it. When false it was stopped on the way.
    pub reached: bool,
}

fn file() -> PathBuf {
    paths::state_dir().join("exposures.jsonl")
}

/// Hold the record while it is read, changed and written back: a hook, a
/// tool and the app can each note something at the same moment.
fn hold() -> std::io::Result<Flock<std::fs::File>> {
    paths::private_dir(&paths::state_dir())?;
    let lock = std::fs::File::create(file().with_extension("lock"))?;
    Flock::lock(lock, FlockArg::LockExclusive).map_err(|(_, e)| e.into())
}

fn write(rows: &[Exposure]) -> std::io::Result<()> {
    use std::os::unix::fs::OpenOptionsExt as _;
    let path = file();
    let tmp = path.with_extension("tmp");
    let mut out = std::fs::OpenOptions::new()
        .create(true)
        .write(true)
        .truncate(true)
        .mode(0o600)
        .open(&tmp)?;
    let skip = rows.len().saturating_sub(MOST);
    for row in rows.iter().skip(skip) {
        writeln!(out, "{}", serde_json::to_string(row)?)?;
    }
    std::fs::rename(tmp, path)
}

/// Every exposure that was not dealt with yet, oldest first.
#[must_use]
pub fn list() -> Vec<Exposure> {
    let text = std::fs::read_to_string(file()).unwrap_or_default();
    text.lines()
        .filter_map(|line| serde_json::from_str(line).ok())
        .collect()
}

/// Note that `items` were seen in `place`.
///
/// # Errors
///
/// When the record cannot be written.
pub fn record(items: &[&Item], place: &str, reached: bool) -> std::io::Result<()> {
    if items.is_empty() {
        return Ok(());
    }
    let _held = hold()?;
    let mut rows = list();
    for item in items {
        rows.push(Exposure {
            at: crate::audit::now(),
            name: item.name.clone(),
            label: item.label.clone(),
            place: crate::item::one_line(place),
            reached,
        });
    }
    write(&rows)
}

/// Drop what is noted about `name`: the person changed it, or knows.
///
/// # Errors
///
/// When the record cannot be written.
pub fn settle(name: &str) -> std::io::Result<()> {
    let _held = hold()?;
    let mut rows = list();
    let before = rows.len();
    rows.retain(|r| r.name != name);
    if rows.len() == before {
        return Ok(());
    }
    write(&rows)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_exposure_stays_until_it_is_settled() {
        let one = Item::new("exposed-one", "One");
        let two = Item::new("exposed-two", "Two");
        record(&[&one, &two], "a message", false).unwrap();
        record(&[&one], "a reply", true).unwrap();
        let of = |name: &str| list().iter().filter(|r| r.name == name).count();
        assert_eq!((of("exposed-one"), of("exposed-two")), (2, 1));
        settle("exposed-one").unwrap();
        assert_eq!((of("exposed-one"), of("exposed-two")), (0, 1));
    }
}
