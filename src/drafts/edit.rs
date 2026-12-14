use super::{Draft, PAGE};
use crate::{Error, Result, Store, check, validate_body};
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};

#[derive(Deserialize)]
#[serde(tag = "op", rename_all = "lowercase", deny_unknown_fields)]
pub enum DraftOp {
    List { before: i64 },
    Save { body: String },
    Edit { id: String, body: String },
    Remove { id: String },
    Undo { id: String },
    Forget { id: String },
}

#[derive(Clone, Debug, Serialize)]
pub struct DraftUndo {
    pub id: String,
    pub edit: bool,
}

#[derive(Serialize)]
pub struct DraftPage {
    pub rows: Vec<Draft>,
    pub undo: Option<DraftUndo>,
}

impl Store {
    /// Update one project and read the resulting page in the same transaction.
    /// # Errors
    /// Rejects stale versions, invalid text and expired undo requests.
    pub fn manage_drafts(&self, project: i64, op: DraftOp) -> Result<DraftPage> {
        self.write(|db| {
            let mut before = 0;
            db.execute("DELETE FROM draft_undo WHERE expires<=unixepoch()", [])?;
            match op {
                DraftOp::List { before: cursor } => before = cursor,
                DraftOp::Save { body } => save(db, project, &body)?,
                DraftOp::Edit { id, body } => revise(db, project, &id, Some(&body))?,
                DraftOp::Remove { id } => revise(db, project, &id, None)?,
                DraftOp::Undo { id } => undo(db, project, &id)?,
                DraftOp::Forget { id } => forget(db, project, &id)?,
            }
            let rows = list(db, project, before)?;
            let undo = db.query_row(
                "SELECT original,replacement IS NOT NULL FROM draft_undo WHERE project=? AND expires>unixepoch()",
                [project], |r| Ok(DraftUndo {id:r.get(0)?, edit:r.get(1)?})
            ).optional()?;
            Ok(DraftPage { rows, undo })
        })
    }
}

pub(super) fn list(db: &Connection, project: i64, before: i64) -> Result<Vec<Draft>> {
    check(before >= 0, "Invalid draft cursor")?;
    let mut stmt = db.prepare(
        "SELECT d.seq,d.draft,d.body,EXISTS(
           SELECT 1 FROM draft_families f JOIN project_drafts s USING(draft)
           WHERE f.family=v.family AND s.project=d.project AND s.draft<>d.draft AND s.body IS NOT NULL)
         FROM project_drafts d LEFT JOIN draft_families v USING(draft)
         WHERE d.project=?1 AND d.body IS NOT NULL
         AND (?2=0 OR d.seq<?2) ORDER BY d.seq DESC LIMIT ?3",
    )?;
    Ok(stmt
        .query_map(params![project, before, PAGE], |r| {
            Ok(Draft {
                seq: r.get(0)?,
                id: r.get(1)?,
                body: r.get(2)?,
                parallel: r.get(3)?,
            })
        })?
        .collect::<rusqlite::Result<_>>()?)
}

pub(super) fn save(db: &Connection, project: i64, body: &str) -> Result<()> {
    validate_body(body)?;
    db.execute(
        "INSERT INTO project_drafts(project,body) SELECT ?1,?2 WHERE NOT EXISTS
         (SELECT 1 FROM project_drafts WHERE project=?1 AND body=?2)",
        params![project, body],
    )?;
    Ok(())
}

pub(super) fn remove(db: &Connection, project: i64, id: &str) -> Result<()> {
    let changed = db.execute(
        "INSERT OR REPLACE INTO project_drafts(project,draft,body)
         SELECT project,draft,NULL FROM project_drafts WHERE project=? AND draft=? AND body IS NOT NULL",
        params![project,id])?;
    check(
        changed == 1,
        "Draft changed elsewhere. Save a copy to keep this text.",
    )
}

fn insert(db: &Connection, project: i64, body: &str, family: &str) -> Result<String> {
    validate_body(body)?;
    let id = db.query_row(
        "INSERT INTO project_drafts(project,body) VALUES(?,?) RETURNING draft",
        params![project, body],
        |r| r.get::<_, String>(0),
    )?;
    db.execute(
        "INSERT INTO draft_families(draft,family) VALUES(?,?)",
        params![id, family],
    )?;
    Ok(id)
}

// Retire only the version the editor actually saw. Siblings from an offline
// device have distinct IDs, so neither clock ordering nor a retry can erase them.
fn revise(db: &Connection, project: i64, id: &str, body: Option<&str>) -> Result<()> {
    let row = db.query_row(
        "SELECT body,coalesce(family,draft) FROM project_drafts LEFT JOIN draft_families USING(draft)
         WHERE project=? AND draft=? AND body IS NOT NULL", params![project,id],
        |r| Ok((r.get::<_,String>(0)?,r.get::<_,String>(1)?)),
    ).optional()?;
    let (old, family) = row.ok_or_else(|| {
        Error::Invalid("Draft changed elsewhere. Save a copy to keep this text.".into())
    })?;
    if body == Some(&old) {
        return Ok(());
    }
    remove(db, project, id)?;
    let next = body
        .map(|text| insert(db, project, text, &family))
        .transpose()?;
    db.execute(
        "INSERT OR REPLACE INTO draft_undo(project,original,replacement,family,body,expires)
         VALUES(?,?,?,?,?,unixepoch()+600)",
        params![project, id, next, family, old],
    )?;
    Ok(())
}

fn forget(db: &Connection, project: i64, id: &str) -> Result<()> {
    let count = db.execute(
        "DELETE FROM draft_undo WHERE project=? AND original=?",
        params![project, id],
    )?;
    check(count == 1, "Undo expired. Reopen project drafts.")
}

fn undo(db: &Connection, project: i64, id: &str) -> Result<()> {
    let row = db
        .query_row(
            "SELECT body,family,replacement FROM draft_undo
         WHERE project=? AND original=? AND expires>unixepoch()",
            params![project, id],
            |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, Option<String>>(2)?,
                ))
            },
        )
        .optional()?;
    let (body, family, next) =
        row.ok_or_else(|| Error::Invalid("Undo expired. Reopen project drafts.".into()))?;
    forget(db, project, id)?;
    if let Some(next) = next {
        remove(db, project, &next)?;
    }
    insert(db, project, &body, &family)?;
    Ok(())
}
