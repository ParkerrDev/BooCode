//! Small choices that are a number: on or off, or how many days.
use crate::{Result, Store};
use rusqlite::{Connection, OptionalExtension};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Switch {
    /// Agents are told who else works and hear what the others say.
    Aware,
    /// Agents and what they start give way to everything else.
    Gentle,
    /// Days a thread's scratch folder stays after its last turn. Below zero
    /// it stays.
    ScratchDays,
    /// Days after which unused build files go by themselves. Zero is never.
    BuildDays,
    /// The person's edits of refined prompts teach the next ones.
    RefineLearns,
    /// Refining sees the end of the open thread.
    RefineThread,
}

impl Switch {
    pub const ALL: [Self; 6] = [
        Self::Aware,
        Self::Gentle,
        Self::ScratchDays,
        Self::BuildDays,
        Self::RefineLearns,
        Self::RefineThread,
    ];

    fn stored(self) -> (&'static str, i64) {
        match self {
            Self::Aware => ("aware", 1),
            Self::Gentle => ("gentle", 1),
            Self::ScratchDays => ("scratch-days", 3),
            Self::BuildDays => ("build-days", 0),
            Self::RefineLearns => ("refine-learns", 1),
            Self::RefineThread => ("refine-thread", 0),
        }
    }

    /// What it is until someone changes it.
    #[must_use]
    pub fn start(self) -> i64 {
        self.stored().1
    }

    pub(crate) fn read(self, db: &Connection) -> Result<i64> {
        let (name, start) = self.stored();
        Ok(db
            .query_row("SELECT value FROM switches WHERE name=?", [name], |r| {
                r.get(0)
            })
            .optional()?
            .unwrap_or(start))
    }

    pub(crate) fn on(self, db: &Connection) -> Result<bool> {
        Ok(self.read(db)? != 0)
    }
}

impl Store {
    /// # Errors
    /// Returns storage errors.
    pub fn switches(&self) -> Result<std::collections::BTreeMap<Switch, i64>> {
        let db = self.db()?;
        Switch::ALL
            .into_iter()
            .map(|s| Ok((s, s.read(&db)?)))
            .collect()
    }

    /// # Errors
    /// Returns storage errors.
    pub fn switch(&self, switch: Switch) -> Result<i64> {
        switch.read(&self.db()?)
    }

    /// # Errors
    /// Returns storage errors.
    pub fn set_switch(&self, switch: Switch, value: i64) -> Result<()> {
        self.change(
            "INSERT INTO switches VALUES(?,?) ON CONFLICT(name) DO UPDATE SET value=excluded.value",
            rusqlite::params![switch.stored().0, value],
        )
        .map(drop)
    }
}
