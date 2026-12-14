//! Native race strategy adapted from Auto Hillclimb. See integrations/auto-hillclimb/LICENSE.
mod engine;
mod hermes;
mod race;
mod storage;
mod suite;
#[cfg(test)]
mod tests;

use crate::{Result, check, rpc::invalid};
use serde::{Deserialize, Serialize};

pub use engine::{Progress, call_limit};
pub use hermes::hermes;
pub(crate) use storage::active;
pub use storage::{History, Record, Revision, Summary};

pub const UPSTREAM: &str = "1da494de0621c10528195fbbfa1a4795b098dad3";
pub const LICENSE: &str = include_str!("../integrations/auto-hillclimb/LICENSE");

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Cell {
    pub case: String,
    pub passed: u32,
    pub total: u32,
    pub gates: bool,
    pub missed: Vec<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Arm {
    pub id: String,
    pub instruction: String,
    pub cells: Vec<Cell>,
    pub tokens: Option<u64>,
    pub elapsed_ms: u64,
}

impl Arm {
    #[must_use]
    pub fn score(&self) -> u32 {
        self.cells
            .iter()
            .take(128)
            .fold(0u32, |sum, c| sum.saturating_add(c.passed))
    }

    #[must_use]
    pub fn possible(&self) -> u32 {
        self.cells
            .iter()
            .take(128)
            .fold(0u32, |sum, c| sum.saturating_add(c.total))
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Report {
    pub target: String,
    pub model: String,
    pub skill: String,
    pub version: i64,
    pub started: i64,
    pub epochs: u8,
    pub calls: u32,
    pub call_limit: u32,
    pub tokens: Option<u64>,
    pub arms: Vec<Arm>,
    pub held_out: Vec<Arm>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Decision {
    pub noise: u32,
    pub development: Vec<Option<String>>,
    pub winner: Option<String>,
    pub reason: String,
}

impl Report {
    #[must_use]
    pub fn arm(&self, id: &str) -> Option<&Arm> {
        self.arms.iter().take(16).find(|a| a.id == id)
    }

    /// Recompute every keep decision from the saved trials without calling a model.
    /// # Errors
    /// Rejects missing controls, mismatched cases and incomplete results.
    pub fn replay(&self) -> Result<Decision> {
        race::replay(self)
    }
}
