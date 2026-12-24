use super::{Decision, Report, Result, check, engine, invalid};
use crate::Store;
use rusqlite::{Connection, OptionalExtension, params};
use serde::Serialize;

#[derive(Debug, Serialize, Clone, Default)]
pub struct Revision {
    pub id: i64,
    pub run: Option<i64>,
    pub instructions: String,
    pub created: i64,
    pub restored_from: Option<i64>,
}

#[derive(Debug, Serialize, Clone)]
pub struct Summary {
    pub id: i64,
    pub started: i64,
    pub model: String,
    pub winner: Option<String>,
}

#[derive(Debug, Serialize, Clone, Default)]
pub struct History {
    pub active: Revision,
    pub runs: Vec<Summary>,
    pub versions: Vec<Revision>,
}

#[derive(Debug, Serialize, Clone)]
pub struct Record {
    pub id: i64,
    pub digest: String,
    pub report: Report,
    pub decision: Decision,
}

pub(super) fn skill() -> String {
    blake3::hash(crate::organize::SKILL.as_bytes())
        .to_hex()
        .to_string()
}

fn revision(row: &rusqlite::Row<'_>) -> rusqlite::Result<Revision> {
    Ok(Revision {
        id: row.get(0)?,
        run: row.get(1)?,
        instructions: row.get(2)?,
        created: row.get(3)?,
        restored_from: row.get(4)?,
    })
}

pub(crate) fn active(db: &Connection) -> Result<Revision> {
    Ok(db
        .query_row(
            "SELECT id,run,instructions,created,restored_from FROM organizer_versions
        WHERE skill=? ORDER BY id DESC LIMIT 1",
            [skill()],
            revision,
        )
        .optional()?
        .unwrap_or_default())
}

fn digest(text: &str) -> String {
    blake3::hash(text.as_bytes()).to_hex().to_string()
}

fn load(db: &Connection, id: i64) -> Result<Record> {
    let (key, text): (String, String) = db.query_row(
        "SELECT digest,report FROM experiment_runs WHERE id=? AND length(report)<=131072",
        [id],
        |row| Ok((row.get(0)?, row.get(1)?)),
    )?;
    check(digest(&text) == key, "Experiment record changed")?;
    let report: Report = serde_json::from_str(&text)?;
    engine::validate(&report)?;
    Ok(Record {
        id,
        digest: key,
        decision: report.replay()?,
        report,
    })
}

impl Store {
    pub(super) fn save_experiment(&self, report: &Report) -> Result<Record> {
        engine::validate(report)?;
        let text = serde_json::to_string(report)?;
        check(text.len() <= 131_072, "Experiment record too large")?;
        self.write(|db| {
            let key = digest(&text);
            db.execute(
                "INSERT OR IGNORE INTO experiment_runs(digest,report) VALUES(?,?)",
                params![key, text],
            )?;
            let id = db.query_row(
                "SELECT id FROM experiment_runs WHERE digest=?",
                [key],
                |r| r.get(0),
            )?;
            load(db, id)
        })
    }

    /// # Errors
    /// Rejects a missing, damaged or inconsistent experiment.
    pub fn experiment(&self, id: i64) -> Result<Record> {
        load(&self.db()?, id)
    }

    /// # Errors
    /// Reports corrupt results or unavailable history.
    pub fn experiments(&self) -> Result<History> {
        let mut db = self.db()?;
        let tx = db.transaction()?;
        let mut list = tx.prepare("SELECT id FROM experiment_runs ORDER BY id DESC LIMIT 32")?;
        let mut runs = Vec::new();
        for row in list.query_map([], |row| row.get(0))? {
            let record = load(&tx, row?)?;
            runs.push(Summary {
                id: record.id,
                started: record.report.started,
                model: record.report.model,
                winner: record.decision.winner,
            });
        }
        let mut versions = tx.prepare(
            "SELECT id,run,instructions,created,restored_from FROM organizer_versions
          WHERE skill=? ORDER BY id DESC LIMIT 32",
        )?;
        let versions = versions
            .query_map([skill()], revision)?
            .collect::<rusqlite::Result<_>>()?;
        Ok(History {
            runs,
            active: active(&tx)?,
            versions,
        })
    }

    /// Install exactly the reviewed, confirmed naming guidance in this local store.
    /// # Errors
    /// Refuses stale approvals, unconfirmed proposals and modified records.
    pub fn approve_experiment(&self, id: i64, expected: &str) -> Result<Revision> {
        self.write(|db| {
            let record = load(db, id)?;
            let current = active(db)?;
            check(
                record.digest == expected
                    && record.report.skill == skill()
                    && current.id == record.report.version
                    && record
                        .report
                        .arm("base")
                        .is_some_and(|a| a.instruction == current.instructions),
                "The organizer or experiment changed. Run a new comparison.",
            )?;
            let winner = record
                .decision
                .winner
                .as_deref()
                .and_then(|s| record.report.arm(s))
                .ok_or_else(|| invalid("No confirmed improvement"))?;
            check(
                !winner.instruction.is_empty() && winner.instruction != current.instructions,
                "No change to apply",
            )?;
            db.execute(
                "INSERT INTO organizer_versions(run,instructions,previous,skill) VALUES(?,?,?,?)",
                params![id, winner.instruction, current.id, skill()],
            )?;
            active(db)
        })
    }

    /// Undo one approved update. The history remains available after rollback.
    /// # Errors
    /// Only the reviewed current revision can be undone.
    pub fn undo_experiment(&self, version: i64) -> Result<Revision> {
        self.write(|db| {
            let current = active(db)?;
            check(
                current.id == version && current.run.is_some() && current.restored_from.is_none(),
                "Select the active approved version to undo",
            )?;
            let old: i64 = db.query_row(
                "SELECT previous FROM organizer_versions WHERE id=?",
                [version],
                |r| r.get(0),
            )?;
            let previous = if old == 0 {
                Revision::default()
            } else {
                db.query_row(
                    "SELECT id,run,instructions,created,restored_from FROM organizer_versions
                    WHERE id=? AND skill=?",
                    params![old, skill()],
                    revision,
                )?
            };
            db.execute(
                "INSERT INTO organizer_versions(run,instructions,previous,skill,restored_from)
                VALUES(?,?,?,?,?)",
                params![previous.run, previous.instructions, version, skill(), old],
            )?;
            active(db)
        })
    }
}
