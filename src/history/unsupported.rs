//! T3 state without a P3 Code equivalent. Thread and project fields are kept
//! as data with credentials left out, and every key is counted so that what
//! still needs T3 stays visible instead of being dropped.
use crate::{Error, Result, Store, check};
use rusqlite::{Connection, OptionalExtension, params, types::ValueRef};
use serde::Serialize;
use serde_json::{Map, Value};
use std::collections::BTreeMap;

const MAX_KEYS: usize = 1024;
const MAX_STATE: usize = 1024 * 1024;

/// Columns and payload keys the importer already maps, or plain bookkeeping.
const MAPPED: [&str; 19] = [
    "thread_id",
    "project_id",
    "title",
    "default_provider",
    "created_at",
    "updated_at",
    "deleted_at",
    "payload_json",
    "provider_instance_id",
    "active_provider_thread_id",
    "workspace_root",
    "id",
    "projectId",
    "providerInstanceId",
    "modelSelection",
    "worktreePath",
    "createdAt",
    "updatedAt",
    "activeProviderThreadId",
];

/// Shares and tokens stay in T3. Only their presence is counted.
const SECRET: [&str; 3] = ["guestShare", "webhook_token", "webhook_secret"];

pub(super) type Tally = BTreeMap<String, usize>;

#[derive(Debug, Clone, Serialize)]
pub struct Unsupported {
    pub scope: String,
    pub key: String,
    pub count: i64,
}

fn tally(counts: &mut Tally, key: &str) -> Result<()> {
    if let Some(n) = counts.get_mut(key) {
        *n = n.saturating_add(1);
        return Ok(());
    }
    check(counts.len() < MAX_KEYS, "Too many unsupported T3 fields")?;
    counts.insert(key.to_owned(), 1);
    Ok(())
}

fn keep(state: &mut Map<String, Value>, counts: &mut Tally, key: &str, value: Value) -> Result<()> {
    if value.is_null() || MAPPED.contains(&key) {
        return Ok(());
    }
    tally(counts, key)?;
    if !SECRET.contains(&key) {
        state.insert(key.to_owned(), value);
    }
    Ok(())
}

fn column(value: ValueRef<'_>) -> Result<Value> {
    Ok(match value {
        ValueRef::Null => Value::Null,
        ValueRef::Blob(b) => Value::String(format!("{} bytes of binary data", b.len())),
        ValueRef::Integer(n) => n.into(),
        ValueRef::Real(n) => serde_json::Number::from_f64(n).map_or(Value::Null, Value::Number),
        ValueRef::Text(t) => Value::String(
            std::str::from_utf8(t)
                .map_err(|e| Error::Invalid(e.to_string()))?
                .to_owned(),
        ),
    })
}

/// Collect unmapped columns, and the unmapped keys of a JSON payload column.
fn state(row: &rusqlite::Row<'_>, names: &[String], counts: &mut Tally) -> Result<String> {
    let mut state = Map::new();
    for (index, name) in names.iter().enumerate().take(256) {
        let value = row.get_ref(index)?;
        if name == "payload_json" && value != ValueRef::Null {
            let raw = value.as_str().map_err(|e| Error::Invalid(e.to_string()))?;
            check(raw.len() <= MAX_STATE, "T3 payload exceeds 1 MiB")?;
            if let Value::Object(payload) = serde_json::from_str(raw)? {
                for (key, value) in payload.into_iter().take(256) {
                    keep(&mut state, counts, &key, value)?;
                }
            }
        } else {
            keep(&mut state, counts, name, column(value)?)?;
        }
    }
    let text = serde_json::to_string(&state)?;
    check(text.len() <= MAX_STATE, "T3 state exceeds 1 MiB")?;
    Ok(text)
}

fn preserve(src: &Connection, db: &Connection, sql: &str, save: &str) -> Result<Tally> {
    let mut stmt = src.prepare(sql)?;
    let names: Vec<String> = stmt.column_names().map(String::from).collect();
    let mut rows = stmt.query([])?;
    let mut write = db.prepare(save)?;
    let mut counts = Tally::new();
    for n in 0..=4096 {
        let Some(row) = rows.next()? else { break };
        check(n < 4096, "Too many T3 records with unsupported state")?;
        let key: String = row.get(0)?;
        write.execute(params![key, state(row, &names, &mut counts)?])?;
    }
    Ok(counts)
}

/// Replace one scope of the inventory. The inventory always mirrors the source.
pub(super) fn record(db: &Connection, scope: &str, counts: &Tally) -> Result<()> {
    db.execute("DELETE FROM t3_unsupported WHERE scope=?", [scope])?;
    let mut insert = db.prepare_cached("INSERT INTO t3_unsupported VALUES(?,?,?)")?;
    for (key, count) in counts.iter().take(MAX_KEYS) {
        let count = i64::try_from(*count).map_err(|_| Error::Invalid("Count overflow".into()))?;
        insert.execute(params![scope, key, count])?;
    }
    Ok(())
}

/// Keep unsupported thread and project state, then refresh the inventory.
pub(super) fn import(src: &Connection, db: &Connection) -> Result<usize> {
    let projects = preserve(
        src,
        db,
        "SELECT project_id,* FROM projection_projects WHERE deleted_at IS NULL ORDER BY rowid LIMIT 4097",
        "INSERT INTO t3_project_state(project,state) VALUES((SELECT id FROM projects WHERE source=?1),?2)
         ON CONFLICT(project) DO UPDATE SET state=excluded.state WHERE state IS NOT excluded.state",
    )?;
    record(db, "project", &projects)?;
    let threads = preserve(
        src,
        db,
        "SELECT t.thread_id,t.* FROM orchestration_v2_projection_threads t
         JOIN projection_projects p ON p.project_id=t.project_id
         WHERE t.deleted_at IS NULL AND p.deleted_at IS NULL ORDER BY t.rowid LIMIT 4097",
        "INSERT INTO t3_thread_state(thread,state) VALUES((SELECT id FROM threads WHERE source=?1),?2)
         ON CONFLICT(thread) DO UPDATE SET state=excluded.state WHERE state IS NOT excluded.state",
    )?;
    record(db, "thread", &threads)?;
    crate::threads::adopt_t3(db)?;
    let total: i64 = db.query_row("SELECT count(*) FROM t3_unsupported", [], |r| r.get(0))?;
    usize::try_from(total).map_err(|_| Error::Invalid("Count overflow".into()))
}

impl Store {
    /// List T3 settings and fields that P3 Code keeps only as data.
    /// # Errors
    /// Reports storage failures.
    pub fn t3_unsupported(&self) -> Result<Vec<Unsupported>> {
        let db = self.db()?;
        let mut stmt =
            db.prepare("SELECT scope,key,count FROM t3_unsupported ORDER BY scope,key LIMIT 8192")?;
        Ok(stmt
            .query_map([], |r| {
                Ok(Unsupported {
                    scope: r.get(0)?,
                    key: r.get(1)?,
                    count: r.get(2)?,
                })
            })?
            .collect::<rusqlite::Result<_>>()?)
    }

    /// Read the preserved T3 state of one `thread` or `project`.
    /// # Errors
    /// Rejects an unknown scope and reports storage failures.
    pub fn t3_state(&self, scope: &str, id: i64) -> Result<Option<Value>> {
        let sql = match scope {
            "thread" => "SELECT state FROM t3_thread_state WHERE thread=?",
            "project" => "SELECT state FROM t3_project_state WHERE project=?",
            _ => return Err(Error::Invalid("Use thread or project".into())),
        };
        let raw: Option<String> = self.db()?.query_row(sql, [id], |r| r.get(0)).optional()?;
        raw.map(|s| serde_json::from_str(&s).map_err(Error::from))
            .transpose()
    }
}
