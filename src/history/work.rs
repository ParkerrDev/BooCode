use crate::{Result, Store, check};
use rusqlite::{Connection, params};
use serde::{Deserialize, Serialize};

const PLANS: &str = "
SELECT a.thread_id,a.plan_id,a.status,a.payload_json,NULL,julianday(json_extract(a.payload_json,'$.updatedAt'))
FROM orchestration_v2_projection_plans a
JOIN orchestration_v2_projection_threads t USING(thread_id)
JOIN projection_projects p USING(project_id)
WHERE t.deleted_at IS NULL AND p.deleted_at IS NULL ORDER BY a.rowid LIMIT 100001";

const AGENTS: &str = "
SELECT a.thread_id,a.subagent_id,a.status,coalesce(json_extract(a.payload_json,'$.title'),a.provider),
 CASE WHEN cp.project_id IS NOT NULL THEN c.thread_id END,julianday(json_extract(a.payload_json,'$.updatedAt'))
FROM orchestration_v2_projection_subagents a
JOIN orchestration_v2_projection_threads t USING(thread_id)
JOIN projection_projects p USING(project_id)
LEFT JOIN orchestration_v2_projection_threads c ON c.thread_id=a.child_thread_id AND c.deleted_at IS NULL
LEFT JOIN projection_projects cp ON cp.project_id=c.project_id AND cp.deleted_at IS NULL
WHERE t.deleted_at IS NULL AND p.deleted_at IS NULL ORDER BY a.rowid LIMIT 100001";

#[derive(Deserialize)]
struct Plan {
    explanation: Option<String>,
    steps: Vec<Step>,
}

#[derive(Deserialize)]
struct Step {
    text: String,
    status: String,
}

fn plan(raw: &str) -> Result<String> {
    check(raw.len() <= 65536, "T3 plan is too large")?;
    let plan: Plan = serde_json::from_str(raw)?;
    check(plan.steps.len() <= 128, "T3 plan has too many steps")?;
    let mut lines = Vec::from_iter(plan.explanation);
    for step in plan.steps {
        lines.push(format!("{} · {}", step.status, step.text));
    }
    Ok(lines.join("\n"))
}

fn copy(src: &Connection, db: &Connection, kind: &str, sql: &str) -> Result<usize> {
    let mut query = src.prepare(sql)?;
    let mut rows = query.query([])?;
    let mut save = db.prepare(
        "INSERT INTO t3_work(thread,source,kind,status,detail,child,updated)
         VALUES((SELECT id FROM threads WHERE source=?),?,?,?,?,(SELECT id FROM threads WHERE source=?),?)
         ON CONFLICT(thread,source,kind) DO UPDATE SET status=excluded.status,detail=excluded.detail,
           updated=excluded.updated,child=coalesce(excluded.child,t3_work.child)
         WHERE excluded.updated>coalesce(t3_work.updated,-1)
           OR (excluded.updated IS NULL AND t3_work.updated IS NULL
             AND t3_work.status NOT IN ('completed','cancelled','failed','interrupted')
             AND (excluded.status!=t3_work.status OR excluded.detail!=t3_work.detail
               OR (excluded.child IS NOT NULL AND excluded.child IS NOT t3_work.child)))",
    )?;
    let mut count = 0usize;
    for n in 0..=100_000 {
        let Some(row) = rows.next()? else { break };
        check(n < 100_000, "Too many historical work records")?;
        let thread: String = row.get(0)?;
        let source: String = row.get(1)?;
        let status: String = row.get(2)?;
        let raw: String = row.get(3)?;
        let child: Option<String> = row.get(4)?;
        let updated: Option<f64> = row.get(5)?;
        check(child.as_deref() != Some(&thread), "Circular T3 task link")?;
        let detail = if kind == "plan" { plan(&raw)? } else { raw };
        check(
            source.len() <= 4096 && status.len() <= 128 && detail.len() <= 65536,
            "Oversized T3 work record",
        )?;
        count = count.saturating_add(save.execute(params![
            thread, source, kind, status, detail, child, updated
        ])?);
    }
    Ok(count)
}

pub(super) fn import(src: &Connection, db: &Connection) -> Result<usize> {
    let mut count = 0usize;
    if src.table_exists(None, "orchestration_v2_projection_plans")? {
        count = copy(src, db, "plan", PLANS)?;
    }
    if src.table_exists(None, "orchestration_v2_projection_subagents")? {
        count = count.saturating_add(copy(src, db, "agent", AGENTS)?);
    }
    Ok(count)
}

#[derive(Debug, Clone, Serialize)]
pub struct PastWork {
    pub id: i64,
    pub kind: String,
    pub status: String,
    pub detail: String,
    pub related: Option<i64>,
    #[serde(skip)]
    pub link: Option<crate::Thread>,
}

impl Store {
    /// Read imported plans and both directions of historical agent links.
    /// # Errors
    /// Returns an error for invalid pagination or inaccessible storage.
    pub fn past_work(&self, thread: i64, before: Option<i64>) -> Result<Vec<PastWork>> {
        check(before.is_none_or(|n| n > 0), "Invalid work cursor")?;
        let db = self.db()?;
        let mut stmt = db.prepare(
            "SELECT w.id,CASE WHEN w.child=?1 THEN 'parent' ELSE w.kind END,w.status,
              CASE WHEN w.child=?1 THEN t.title ELSE w.detail END,
              CASE WHEN w.child=?1 THEN w.thread ELSE w.child END
             FROM t3_work w JOIN threads t ON t.id=w.thread
             WHERE (w.thread=?1 OR w.child=?1) AND w.id<?2 ORDER BY w.id DESC LIMIT 25",
        )?;
        let entries = stmt.query_map(params![thread, before.unwrap_or(i64::MAX)], |row| {
            Ok(PastWork {
                id: row.get(0)?,
                kind: row.get(1)?,
                status: row.get(2)?,
                detail: row.get(3)?,
                related: row.get(4)?,
                link: None,
            })
        })?;
        let mut page = entries.collect::<rusqlite::Result<Vec<_>>>()?;
        for entry in page.iter_mut().take(25) {
            if let Some(id) = entry.related {
                entry.link = Some(Self::stored_thread(&db, id)?);
            }
        }
        Ok(page)
    }
}
