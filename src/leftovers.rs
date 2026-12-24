//! What agents left on the disk: build files, checkouts and folders of their
//! own in hidden places. Everything is measured and explained, so a person
//! can tell what is safe to clear without opening it.
mod clear;
mod git;
mod scan;
#[cfg(test)]
mod tests;

pub use clear::Cleared;
pub(crate) use clear::trash;

use crate::{Result, Store};
use rusqlite::OptionalExtension;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Kind {
    /// A tool makes it again when it is needed.
    Build,
    /// A checkout with nothing of its own.
    Copy,
    /// A checkout with changes or commits that are nowhere else.
    Unsaved,
    /// Files that belong to no repository.
    Loose,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Verdict {
    Safe,
    /// Only the person can tell.
    Look,
    /// Something works in it.
    Busy,
}

/// A folder that can go by itself.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Part {
    pub path: PathBuf,
    pub bytes: u64,
    /// When anything in it last changed.
    pub used: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Item {
    pub path: PathBuf,
    /// The folder it belongs to, as a person would name it.
    pub name: String,
    pub kind: Kind,
    pub verdict: Verdict,
    pub why: String,
    pub bytes: u64,
    pub used: i64,
    /// What goes when it is cleared.
    pub parts: Vec<Part>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Found {
    /// The largest first.
    pub items: Vec<Item>,
    /// The disk compresses files, so they take less room than their sizes say.
    #[serde(default)]
    pub packed: bool,
}

impl Found {
    #[must_use]
    pub fn bytes(&self, verdict: Verdict) -> u64 {
        self.items
            .iter()
            .filter(|i| i.verdict == verdict)
            .fold(0, |sum, i| sum.saturating_add(i.bytes))
    }
}

/// Room on the disk that holds this workspace, in bytes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Room {
    pub total: u64,
    pub free: u64,
}

fn now() -> i64 {
    crate::mcp::now()
}

impl Store {
    /// # Errors
    /// Reports a disk that cannot be read.
    pub fn room(&self) -> Result<Room> {
        let stat = rustix::fs::statvfs(self.directory())
            .map_err(|e| crate::Error::Io(std::io::Error::from(e)))?;
        Ok(Room {
            total: stat.f_blocks.saturating_mul(stat.f_frsize),
            free: stat.f_bavail.saturating_mul(stat.f_frsize),
        })
    }

    /// What the last look found, and when that was.
    /// # Errors
    /// Returns storage errors.
    pub fn leftovers(&self) -> Result<Option<(i64, Found)>> {
        let saved: Option<(i64, String)> = self
            .db()?
            .query_row("SELECT at,found FROM leftovers WHERE id=1", [], |r| {
                Ok((r.get(0)?, r.get(1)?))
            })
            .optional()?;
        // One an older version wrote is looked up again.
        Ok(saved.and_then(|(at, found)| Some((at, serde_json::from_str(&found).ok()?))))
    }

    fn save_leftovers(&self, found: &Found) -> Result<()> {
        self.change(
            "INSERT INTO leftovers VALUES(1,?,?) ON CONFLICT(id)
             DO UPDATE SET at=excluded.at,found=excluded.found",
            rusqlite::params![now(), serde_json::to_string(found)?],
        )
        .map(drop)
    }
}
