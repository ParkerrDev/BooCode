use crate::{Result, Store, check};
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};

// A plan is ordered by the run that last reported it, so a later turn's update
// replaces an earlier one and an older copy of the database cannot undo it.
const PLANS: &str = "
SELECT a.thread_id,a.plan_id,a.status,a.payload_json,NULL,julianday(r.requested_at),c.ordinal,r.ordinal
FROM orchestration_v2_projection_plans a
JOIN orchestration_v2_projection_threads t USING(thread_id)
JOIN projection_projects p USING(project_id)
LEFT JOIN orchestration_v2_projection_runs c
 ON c.run_id=json_extract(a.payload_json,'$.runId') AND c.thread_id=a.thread_id
LEFT JOIN orchestration_v2_projection_runs r
 ON r.run_id=coalesce(json_extract(a.payload_json,'$.reportedByRunId'),json_extract(a.payload_json,'$.runId'))
 AND r.thread_id=a.thread_id
WHERE t.deleted_at IS NULL AND p.deleted_at IS NULL ORDER BY a.rowid LIMIT 100001";

const PLANS_WITHOUT_RUNS: &str = "
SELECT a.thread_id,a.plan_id,a.status,a.payload_json,NULL,NULL,NULL,NULL
FROM orchestration_v2_projection_plans a
JOIN orchestration_v2_projection_threads t USING(thread_id)
JOIN projection_projects p USING(project_id)
WHERE t.deleted_at IS NULL AND p.deleted_at IS NULL ORDER BY a.rowid LIMIT 100001";

const AGENTS: &str = "
SELECT a.thread_id,a.subagent_id,a.status,coalesce(json_extract(a.payload_json,'$.title'),a.provider),
 CASE WHEN cp.project_id IS NOT NULL THEN c.thread_id END,julianday(json_extract(a.payload_json,'$.updatedAt')),NULL,NULL
FROM orchestration_v2_projection_subagents a
JOIN orchestration_v2_projection_threads t USING(thread_id)
JOIN projection_projects p USING(project_id)
LEFT JOIN orchestration_v2_projection_threads c ON c.thread_id=a.child_thread_id AND c.deleted_at IS NULL
LEFT JOIN projection_projects cp ON cp.project_id=c.project_id AND cp.deleted_at IS NULL
WHERE t.deleted_at IS NULL AND p.deleted_at IS NULL ORDER BY a.rowid LIMIT 100001";

#[derive(Deserialize)]
struct Plan {
    explanation: Option<String>,
    steps: Option<Vec<Step>>,
    markdown: Option<String>,
}

#[derive(Deserialize)]
struct Step {
    text: String,
    status: String,
}

/// A todo list becomes one line per step; a proposed plan keeps its Markdown.
fn plan(raw: &str) -> Result<String> {
    check(raw.len() <= 65536, "T3 plan is too large")?;
    let plan: Plan = serde_json::from_str(raw)?;
    let mut lines = Vec::from_iter(plan.explanation);
    let steps = plan.steps.unwrap_or_default();
    check(steps.len() <= 128, "T3 plan has too many steps")?;
    for step in steps {
        lines.push(format!("{} · {}", step.status, step.text));
    }
    lines.extend(plan.markdown);
    Ok(lines.join("\n"))
}

const SAVE: &str = "
INSERT INTO t3_work(thread,source,kind,status,detail,child,updated)
VALUES((SELECT id FROM threads WHERE source=?),?,?,?,?,(SELECT id FROM threads WHERE source=?),?)
ON CONFLICT(thread,source,kind) DO UPDATE SET status=excluded.status,detail=excluded.detail,
  updated=excluded.updated,child=coalesce(excluded.child,t3_work.child)
WHERE excluded.updated>coalesce(t3_work.updated,-1)
  OR (excluded.updated IS t3_work.updated
    AND t3_work.status NOT IN ('completed','cancelled','failed','interrupted')
    AND (excluded.status!=t3_work.status OR excluded.detail!=t3_work.detail
      OR (excluded.child IS NOT NULL AND excluded.child IS NOT t3_work.child)))
RETURNING id";

/// The turn that created a plan and the turn that last reported it, as T3 numbers them.
const TURNS: &str = "
INSERT INTO t3_work_turns(work,created,reported) VALUES(?,?,?)
ON CONFLICT(work) DO UPDATE SET created=excluded.created,reported=excluded.reported";

fn copy(src: &Connection, db: &Connection, kind: &str, sql: &str) -> Result<usize> {
    let mut query = src.prepare(sql)?;
    let mut rows = query.query([])?;
    let mut save = db.prepare(SAVE)?;
    let mut turns = db.prepare(TURNS)?;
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
        let created: Option<i64> = row.get(6)?;
        let reported: Option<i64> = row.get(7)?;
        check(child.as_deref() != Some(&thread), "Circular T3 task link")?;
        let detail = if kind == "plan" { plan(&raw)? } else { raw };
        check(
            source.len() <= 4096 && status.len() <= 128 && detail.len() <= 65536,
            "Oversized T3 work record",
        )?;
        let saved: Option<i64> = save
            .query_row(
                params![thread, source, kind, status, detail, child, updated],
                |r| r.get(0),
            )
            .optional()?;
        let Some(work) = saved else { continue };
        if kind == "plan" {
            turns.execute(params![work, created, reported])?;
        }
        count = count.saturating_add(1);
    }
    Ok(count)
}

pub(super) fn import(src: &Connection, db: &Connection) -> Result<usize> {
    let mut count = 0usize;
    if src.table_exists(None, "orchestration_v2_projection_plans")? {
        let runs = src.table_exists(None, "orchestration_v2_projection_runs")?;
        count = copy(
            src,
            db,
            "plan",
            if runs { PLANS } else { PLANS_WITHOUT_RUNS },
        )?;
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
    /// The T3 turn that wrote a plan.
    pub created_turn: Option<i64>,
    /// The T3 turn that sent the plan's latest update. A later turn can update a plan.
    pub reported_turn: Option<i64>,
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
              CASE WHEN w.child=?1 THEN w.thread ELSE w.child END,u.created,u.reported
             FROM t3_work w JOIN threads t ON t.id=w.thread LEFT JOIN t3_work_turns u ON u.work=w.id
             WHERE (w.thread=?1 OR w.child=?1) AND w.id<?2 ORDER BY w.id DESC LIMIT 25",
        )?;
        let entries = stmt.query_map(params![thread, before.unwrap_or(i64::MAX)], |row| {
            Ok(PastWork {
                id: row.get(0)?,
                kind: row.get(1)?,
                status: row.get(2)?,
                detail: row.get(3)?,
                related: row.get(4)?,
                created_turn: row.get(5)?,
                reported_turn: row.get(6)?,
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
