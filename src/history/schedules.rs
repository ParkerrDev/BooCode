//! T3 scheduled tasks, kept as paused records. P3 Code has no scheduler,
//! so an imported task never runs, and webhook credentials stay in T3.
use crate::{Result, Store, check};
use rusqlite::{Connection, OptionalExtension, params};
use serde::Serialize;
use serde_json::Value;

const LIMIT: usize = 4096;
const TABLE: &str = "scheduled_tasks";

#[derive(Debug, Clone, Serialize)]
pub struct Schedule {
    pub id: i64,
    pub project: i64,
    pub thread: Option<i64>,
    pub title: String,
    pub prompt: String,
    pub schedule: Value,
    pub mode: String,
    /// Whether T3 had the task enabled. P3 Code never runs it either way.
    pub enabled_in_t3: bool,
    /// T3 had a webhook trigger. Its token and secret were not imported.
    pub webhook: bool,
    pub next_run: Option<String>,
    pub last_status: String,
    pub runs: i64,
}

fn json(raw: &str, what: &str) -> Result<String> {
    check(raw.len() <= 65536, what)?;
    let value: Value = serde_json::from_str(raw)?;
    Ok(serde_json::to_string(&value)?)
}

fn query(src: &Connection) -> Result<String> {
    let mode = if src.column_exists(None, TABLE, "thread_mode")? {
        "s.thread_mode"
    } else {
        "'new_thread'"
    };
    let webhook = if src.column_exists(None, TABLE, "webhook_token")? {
        "s.webhook_token IS NOT NULL"
    } else {
        "0"
    };
    Ok(format!(
        "SELECT s.task_id,s.project_id,s.thread_id,s.title,s.prompt,s.schedule_json,{mode},
          s.model_selection_json,s.enabled,{webhook},s.next_run_at,s.last_run_at,
          s.last_run_status,s.run_count,s.updated_at
         FROM {TABLE} s JOIN projection_projects p ON p.project_id=s.project_id
         WHERE p.deleted_at IS NULL ORDER BY s.rowid LIMIT {}",
        LIMIT.saturating_add(1)
    ))
}

const SAVE: &str =
    "INSERT INTO t3_schedules(project,thread,source,title,prompt,schedule,mode,model,
  enabled,webhook,next_run,last_run,last_status,runs,updated)
 SELECT id,(SELECT id FROM threads WHERE source=?2),
  ?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15 FROM projects WHERE source=?1
 ON CONFLICT(source) DO UPDATE SET thread=coalesce(excluded.thread,t3_schedules.thread),
  title=excluded.title,prompt=excluded.prompt,schedule=excluded.schedule,mode=excluded.mode,
  model=excluded.model,enabled=excluded.enabled,webhook=excluded.webhook,
  next_run=excluded.next_run,last_run=excluded.last_run,last_status=excluded.last_status,
  runs=excluded.runs,updated=excluded.updated
 WHERE julianday(excluded.updated)>julianday(t3_schedules.updated)";

fn save(db: &Connection, row: &rusqlite::Row<'_>) -> Result<usize> {
    let source: String = row.get(0)?;
    let project: String = row.get(1)?;
    let title: String = row.get(3)?;
    let prompt: String = row.get(4)?;
    let mode: String = row.get(6)?;
    let status: String = row.get(12)?;
    check(
        source.len() <= 4096
            && title.len() <= 4096
            && prompt.len() <= 4_194_304
            && mode.len() <= 64
            && status.len() <= 128,
        "Oversized T3 scheduled task",
    )?;
    let schedule = json(&row.get::<_, String>(5)?, "T3 schedule is too large")?;
    let model = json(&row.get::<_, String>(7)?, "T3 schedule model is too large")?;
    let count = db.prepare_cached(SAVE)?.execute(params![
        project,
        row.get::<_, Option<String>>(2)?,
        source,
        title,
        prompt,
        schedule,
        mode,
        model,
        row.get::<_, bool>(8)?,
        row.get::<_, bool>(9)?,
        row.get::<_, Option<String>>(10)?,
        row.get::<_, Option<String>>(11)?,
        status,
        row.get::<_, i64>(13)?,
        row.get::<_, String>(14)?,
    ])?;
    let place: Option<(bool, String)> = db
        .query_row(
            "SELECT s.project<>p.id,coalesce(json_extract(p.roots,'$[0]'),'')
             FROM t3_schedules s,projects p WHERE s.source=?1 AND p.source=?2",
            params![source, project],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?;
    // Its project was left out.
    let Some((moved, root)) = place else {
        return Ok(0);
    };
    // One without a project went to the others like it after its first import.
    check(
        !moved || crate::scratch::loose(&root),
        "A T3 scheduled task moved to another project. Review the source before merging",
    )?;
    Ok(count)
}

/// Copy scheduled tasks as paused records without webhook credentials.
pub(super) fn import(src: &Connection, db: &Connection) -> Result<usize> {
    if !src.table_exists(None, TABLE)? {
        return Ok(0);
    }
    let mut stmt = src.prepare(&query(src)?)?;
    let mut rows = stmt.query([])?;
    let mut count = 0usize;
    for n in 0..=LIMIT {
        let Some(row) = rows.next()? else { break };
        check(n < LIMIT, "Too many T3 scheduled tasks")?;
        count = count.saturating_add(save(db, row)?);
    }
    Ok(count)
}

impl Store {
    /// Read imported T3 scheduled tasks, optionally for one project.
    /// # Errors
    /// Reports storage failures and corrupt saved schedules.
    pub fn t3_schedules(&self, project: Option<i64>) -> Result<Vec<Schedule>> {
        let db = self.db()?;
        let mut stmt = db.prepare(
            "SELECT id,project,thread,title,prompt,schedule,mode,enabled,webhook,next_run,
              last_status,runs FROM t3_schedules WHERE ?1 IS NULL OR project=?1
             ORDER BY id LIMIT 4096",
        )?;
        let rows = stmt.query_map([project], |r| {
            Ok((
                Schedule {
                    id: r.get(0)?,
                    project: r.get(1)?,
                    thread: r.get(2)?,
                    title: r.get(3)?,
                    prompt: r.get(4)?,
                    schedule: Value::Null,
                    mode: r.get(6)?,
                    enabled_in_t3: r.get(7)?,
                    webhook: r.get(8)?,
                    next_run: r.get(9)?,
                    last_status: r.get(10)?,
                    runs: r.get(11)?,
                },
                r.get::<_, String>(5)?,
            ))
        })?;
        let mut list = Vec::new();
        for row in rows {
            let (mut item, raw) = row?;
            item.schedule = serde_json::from_str(&raw)?;
            list.push(item);
        }
        Ok(list)
    }
}
