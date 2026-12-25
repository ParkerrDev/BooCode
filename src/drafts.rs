//! Explicit project saves. Live pane state and attachments stay on this device.
mod edit;
use crate::{Error, Result, Store, check, validate_body};
pub use edit::{DraftOp, DraftPage, DraftUndo};
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

const PROJECT_LIMIT: u16 = 2048;
const SYNC_BATCH: u16 = 32;
const SYNC_BYTES: usize = 384 * 1024;
pub const PAGE: u16 = 64;

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub struct Draft {
    pub seq: i64,
    pub id: String,
    pub body: String,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub parallel: bool,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Change {
    pub seq: i64,
    project: String,
    id: String,
    body: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub family: Option<String>,
}

type Projects = BTreeMap<String, i64>;

fn projects(db: &Connection) -> Result<Projects> {
    let mut stmt = db.prepare(
        "SELECT name,min(id) FROM projects WHERE coalesce(source,'') NOT GLOB 'away:*'
         GROUP BY name HAVING count(*)=1 LIMIT ?",
    )?;
    let rows = stmt
        .query_map([PROJECT_LIMIT + 1], |r| {
            let name: String = r.get(0)?;
            Ok((
                blake3::hash(name.as_bytes()).to_hex().to_string(),
                r.get(1)?,
            ))
        })?
        .collect::<rusqlite::Result<Projects>>()?;
    check(
        rows.len() <= usize::from(PROJECT_LIMIT),
        "Too many projects for draft sync",
    )?;
    Ok(rows)
}

fn eligible(db: &Connection, shared: &[String]) -> Result<BTreeMap<i64, String>> {
    check(
        shared.len() <= usize::from(PROJECT_LIMIT),
        "Too many shared projects",
    )?;
    let local = projects(db)?;
    let mut matched = BTreeMap::new();
    for key in shared {
        let id = local
            .get(key)
            .ok_or_else(|| Error::Invalid("Project changed. Sync again.".into()))?;
        matched.insert(*id, key.clone());
    }
    Ok(matched)
}

impl Store {
    /// Save text without starting a provider or modifying the sent prompt catalog.
    /// # Errors
    /// Rejects invalid text and missing projects.
    pub fn save_draft(&self, project: i64, body: &str) -> Result<()> {
        self.write(|db| edit::save(db, project, body))
    }

    /// # Errors
    /// Fails if the draft is no longer in the selected project.
    pub fn remove_draft(&self, project: i64, id: &str) -> Result<()> {
        self.write(|db| edit::remove(db, project, id))
    }

    /// Read up to one phone-sized page, newest saves first.
    /// # Errors
    /// Returns storage and invalid cursor errors.
    pub fn project_drafts(&self, project: i64, before: i64) -> Result<Vec<Draft>> {
        edit::list(&self.db()?, project, before)
    }

    /// Sorted hashes of project names that identify one local project.
    /// # Errors
    /// Returns storage errors or an oversized project list.
    pub fn draft_projects(&self) -> Result<Vec<String>> {
        Ok(projects(&self.db()?)?.into_keys().collect())
    }

    /// # Errors
    /// Rejects stale project mappings and invalid change cursors.
    pub fn draft_changes(&self, shared: &[String], after: i64) -> Result<Vec<Change>> {
        check(after >= 0, "Invalid draft cursor")?;
        let mut db = self.db()?;
        let tx = db.transaction()?;
        let mapped = eligible(&tx, shared)?;
        let ids = serde_json::to_string(&mapped.keys().collect::<Vec<_>>())?;
        let mut stmt = tx.prepare(
            "SELECT seq,project,draft,body,family FROM project_drafts LEFT JOIN draft_families USING(draft)
             WHERE seq>? AND project IN (SELECT value FROM json_each(?))
             ORDER BY seq LIMIT ?",
        )?;
        let mut rows = stmt.query(params![after, ids, SYNC_BATCH])?;
        let mut page = Vec::new();
        let mut bytes = 0usize;
        for _ in 0..SYNC_BATCH {
            let Some(row) = rows.next()? else { break };
            let body: Option<String> = row.get(3)?;
            bytes = bytes.saturating_add(body.as_ref().map_or(0, String::len));
            if bytes > SYNC_BYTES {
                break;
            }
            let project = mapped
                .get(&row.get::<_, i64>(1)?)
                .ok_or_else(|| Error::Invalid("Missing project".into()))?
                .clone();
            page.push(Change {
                seq: row.get(0)?,
                project,
                id: row.get(2)?,
                body,
                family: row.get(4)?,
            });
        }
        Ok(page)
    }

    /// Merge immutable saves. Removal always wins over an older copy.
    /// # Errors
    /// Rejects malformed, conflicting and out-of-order pages atomically.
    pub fn import_drafts(&self, shared: &[String], after: i64, changes: &[Change]) -> Result<i64> {
        check(
            after >= 0 && changes.len() <= usize::from(SYNC_BATCH),
            "Invalid draft page",
        )?;
        self.write(|db| {
            let mapped = eligible(db, shared)?;
            let mut next = after;
            let mut bytes = 0usize;
            for row in changes {
                check(
                    row.seq > next
                        && row.id.len() == 32
                        && row.id.bytes().all(|b| b.is_ascii_hexdigit()),
                    "Invalid draft change",
                )?;
                let (&project, _) = mapped
                    .iter()
                    .find(|(_, name)| **name == row.project)
                    .ok_or_else(|| Error::Invalid("Unexpected draft project".into()))?;
                if let Some(body) = &row.body {
                    validate_body(body)?;
                    bytes = bytes.saturating_add(body.len());
                    check(bytes <= SYNC_BYTES, "Draft page too large")?;
                }
                merge(db, project, row)?;
                next = row.seq;
            }
            Ok(next)
        })
    }
}

fn merge(db: &Connection, project: i64, change: &Change) -> Result<()> {
    if let Some(family) = &change.family {
        check(
            change.body.is_some()
                && family.len() == 32
                && family != &change.id
                && family.bytes().all(|b| b.is_ascii_hexdigit()),
            "Invalid draft family",
        )?;
    }
    let existing: Option<(i64, Option<String>, Option<String>)> = db
        .query_row(
            "SELECT project,body,family FROM project_drafts LEFT JOIN draft_families USING(draft) WHERE draft=?",
            [&change.id],
            |r| Ok((r.get(0)?, r.get(1)?,r.get(2)?)),
        )
        .optional()?;
    if let Some((owner, body, family)) = existing {
        check(owner == project, "Saved draft belongs to another project")?;
        if body.is_none() {
            return Ok(());
        }
        if body == change.body {
            if change.family.is_none() || family == change.family {
                return Ok(());
            }
            check(family.is_none(), "Conflicting draft family")?;
            // An older peer sent the text first. Advance the cursor once so other peers learn its origin.
        } else {
            check(change.body.is_none(), "Conflicting draft contents")?;
        }
    }
    db.execute(
        "INSERT OR REPLACE INTO project_drafts(project,draft,body) VALUES(?,?,?)",
        params![project, change.id, change.body],
    )?;
    if let Some(family) = &change.family {
        db.execute(
            "INSERT INTO draft_families(draft,family) VALUES(?,?)",
            params![change.id, family],
        )?;
    }
    Ok(())
}
