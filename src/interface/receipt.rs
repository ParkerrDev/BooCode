// Each sync direction has an independent chain. Remember just its last link.
use super::{Settings, Snapshot, Store};
use crate::{Result, check};
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Stamp {
    pub pair: [u8; 32],
    pub previous: [u8; 16],
    pub request: [u8; 16],
}

#[derive(Clone, Copy)]
pub enum Side {
    Sender,
    Receiver,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Receipt {
    pub request: [u8; 16],
    // None means the request was retired without committing the proposed edit.
    pub accepted_provider: Option<bool>,
}

#[derive(Clone, Copy)]
pub struct Commit {
    pub side: Side,
    pub stamp: Stamp,
    pub accepted_provider: bool,
}

fn read(db: &Connection, side: Side, pair: &[u8; 32]) -> Result<Option<Receipt>> {
    Ok(db
        .query_row(
            "SELECT request,accepted_provider FROM preference_receipts WHERE sender=? AND pair=?",
            params![matches!(side, Side::Sender), pair],
            |r| {
                Ok(Receipt {
                    request: r.get(0)?,
                    accepted_provider: r.get(1)?,
                })
            },
        )
        .optional()?)
}

impl Stamp {
    fn validate(self, current: Option<Receipt>) -> Result<()> {
        check(
            self.request != [0; 16]
                && self.request != self.previous
                && self.previous == current.map_or([0; 16], |r| r.request),
            "Settings exchange changed. Check the paired computers before retrying.",
        )
    }

    fn record(self, db: &Connection, side: Side, accepted: Option<bool>) -> Result<()> {
        let sender = matches!(side, Side::Sender);
        let saved = db.execute(
            "INSERT INTO preference_receipts(sender,pair,request,accepted_provider)
             SELECT ?1,?2,?3,?4 WHERE EXISTS(
                SELECT 1 FROM preference_receipts WHERE sender=?1 AND pair=?2
             ) OR (SELECT count(*) FROM preference_receipts WHERE sender=?1)<2048
             ON CONFLICT(sender,pair) DO UPDATE SET request=excluded.request,
                accepted_provider=excluded.accepted_provider",
            params![sender, self.pair, self.request, accepted],
        )?;
        check(saved == 1, "Too many settings sync peers")
    }
}

impl Store {
    /// Return the last local decision for this direction of a settings exchange.
    /// # Errors
    /// Reports storage errors.
    pub fn preference_receipt(&self, side: Side, pair: &[u8; 32]) -> Result<Option<Receipt>> {
        read(&self.db()?, side, pair)
    }

    /// Settle an interrupted request. A late delivery cannot revive a cancelled edit.
    /// # Errors
    /// Rejects unrelated or superseded requests without modifying the stored result.
    pub fn settle_preferences(&self, side: Side, stamp: Stamp) -> Result<Option<bool>> {
        self.write(|db| {
            let current = read(db, side, &stamp.pair)?;
            if let Some(saved) = current
                && saved.request == stamp.request
            {
                return Ok(saved.accepted_provider);
            }
            stamp.validate(current)?;
            stamp.record(db, side, None)?;
            Ok(None)
        })
    }

    /// Record the exact request and the preferences together, including unchanged values.
    /// # Errors
    /// Rejects stale requests, invalid values, contention and storage errors.
    pub fn commit_preferences(
        &self,
        expected: &Settings,
        next: &Settings,
        ui: Option<&Snapshot>,
        commit: Commit,
    ) -> Result<bool> {
        let Commit {
            side,
            stamp,
            accepted_provider: accepted,
        } = commit;
        self.write(|db| {
            stamp.validate(read(db, side, &stamp.pair)?)?;
            if !self.apply_preferences_in(db, expected, next, ui)? {
                return Ok(false);
            }
            stamp.record(db, side, Some(accepted))?;
            Ok(true)
        })
    }
}
