//! Provider sessions and outstanding T3 work, imported as inert records.
//!
//! Every open item imports as `paused`. Nothing here starts a provider,
//! answers a request, replays an effect or schedules a continuation. A later
//! import closes a paused record once T3 reports that the item finished.
use crate::{Result, check};
use rusqlite::{Connection, OptionalExtension, params};
use std::collections::HashSet;

const LIMIT: usize = 100_000;
const TERMINAL_GOALS: [&str; 5] = ["complete", "completed", "cancelled", "canceled", "failed"];

/// Live rows only: deleted conversations and projects never import.
const LIVE: &str = "JOIN orchestration_v2_projection_threads t ON t.thread_id=x.thread_id
 JOIN projection_projects p ON p.project_id=t.project_id
 WHERE t.deleted_at IS NULL AND p.deleted_at IS NULL";

/// Provider threads with their payload made safe for `json_extract`.
const PROVIDER: &str = "(SELECT thread_id,provider_thread_id,provider,status,updated_at,
 CASE WHEN json_valid(payload_json) THEN payload_json ELSE '{}' END j
 FROM orchestration_v2_projection_provider_threads)";

struct Kind {
    name: &'static str,
    table: &'static str,
    /// Every column the queries read. An older T3 without one of them
    /// skips this kind instead of failing the whole import.
    columns: &'static [&'static str],
    open: fn() -> String,
    status: Option<&'static str>,
    is_open: fn(&str) -> bool,
}

const PROVIDER_COLUMNS: &[&str] = &[
    "thread_id",
    "provider_thread_id",
    "provider",
    "status",
    "updated_at",
    "payload_json",
];

const KINDS: [Kind; 6] = [
    Kind {
        name: "run",
        table: "orchestration_v2_projection_runs",
        columns: &["thread_id", "run_id", "ordinal", "status", "payload_json", "requested_at"],
        open: runs,
        status: Some("SELECT status FROM orchestration_v2_projection_runs WHERE run_id=?"),
        is_open: |s| matches!(s, "queued" | "preparing" | "starting" | "running" | "waiting"),
    },
    Kind {
        name: "request",
        table: "orchestration_v2_projection_runtime_requests",
        columns: &["thread_id", "runtime_request_id", "kind", "status", "created_at"],
        open: requests,
        status: Some(
            "SELECT status FROM orchestration_v2_projection_runtime_requests WHERE runtime_request_id=?",
        ),
        is_open: |s| s == "pending",
    },
    Kind {
        name: "effect",
        table: "orchestration_v2_effect_outbox",
        columns: &["thread_id", "effect_id", "effect_type", "status", "attempt_count", "updated_at"],
        open: effects,
        status: Some("SELECT status FROM orchestration_v2_effect_outbox WHERE effect_id=?"),
        is_open: |s| matches!(s, "pending" | "running"),
    },
    Kind {
        name: "goal",
        table: "orchestration_v2_projection_provider_threads",
        columns: PROVIDER_COLUMNS,
        open: goals,
        status: Some(
            "SELECT CASE WHEN json_valid(payload_json) THEN json_extract(payload_json,'$.goal.status') END
             FROM orchestration_v2_projection_provider_threads WHERE provider_thread_id=?",
        ),
        is_open: |s| !TERMINAL_GOALS.contains(&s),
    },
    Kind {
        name: "background",
        table: "orchestration_v2_projection_provider_threads",
        columns: PROVIDER_COLUMNS,
        open: background,
        status: None,
        is_open: |_| false,
    },
    Kind {
        name: "resume",
        table: "orchestration_v2_projection_threads",
        columns: &["thread_id", "payload_json"],
        open: resumes,
        status: None,
        is_open: |_| false,
    },
];

fn runs() -> String {
    format!(
        "SELECT x.thread_id,x.run_id,'T3 run '||x.ordinal||' was '||x.status
          ||' when imported. BooCode did not send it again.'
          ||coalesce(' Prompt: '||substr((SELECT CASE WHEN json_valid(m.payload_json)
            THEN json_extract(m.payload_json,'$.text') END FROM orchestration_v2_projection_messages m
            WHERE m.message_id=CASE WHEN json_valid(x.payload_json)
              THEN json_extract(x.payload_json,'$.userMessageId') END),1,240),''),
          julianday(x.requested_at)
         FROM orchestration_v2_projection_runs x {LIVE}
          AND x.status IN ('queued','preparing','starting','running','waiting')
         ORDER BY x.rowid LIMIT {}",
        LIMIT.saturating_add(1)
    )
}

fn requests() -> String {
    format!(
        "SELECT x.thread_id,x.runtime_request_id,'A '||x.kind
          ||' request was waiting for an answer in T3 since '||x.created_at
          ||'. Answer it in T3. BooCode cannot reach that provider turn.',julianday(x.created_at)
         FROM orchestration_v2_projection_runtime_requests x {LIVE} AND x.status='pending'
         ORDER BY x.rowid LIMIT {}",
        LIMIT.saturating_add(1)
    )
}

fn effects() -> String {
    format!(
        "SELECT x.thread_id,x.effect_id,'T3 side effect '||x.effect_type||' was '||x.status
          ||' after '||x.attempt_count||' attempts. BooCode did not replay it.',julianday(x.updated_at)
         FROM orchestration_v2_effect_outbox x {LIVE} AND x.status IN ('pending','running')
         ORDER BY x.rowid LIMIT {}",
        LIMIT.saturating_add(1)
    )
}

fn goals() -> String {
    let terminal = TERMINAL_GOALS.map(|s| format!("'{s}'")).join(",");
    format!(
        "SELECT x.thread_id,x.provider_thread_id,'Goal, '
          ||coalesce(json_extract(x.j,'$.goal.status'),'open')||' in T3: '
          ||substr(coalesce(json_extract(x.j,'$.goal.objective'),''),1,2000),julianday(x.updated_at)
         FROM {PROVIDER} x {LIVE} AND json_type(x.j,'$.goal')='object'
          AND coalesce(json_extract(x.j,'$.goal.status'),'') NOT IN ({terminal})
         ORDER BY x.provider_thread_id LIMIT {}",
        LIMIT.saturating_add(1)
    )
}

fn background() -> String {
    format!(
        "SELECT x.thread_id,x.provider_thread_id||'/'||coalesce(json_extract(b.value,'$.taskId'),b.key),
          'Background '||coalesce(json_extract(b.value,'$.kind'),'task')
          ||' was still running under T3. BooCode cannot attach to it: '
          ||substr(coalesce(json_extract(b.value,'$.description'),json_extract(b.value,'$.command'),''),1,500),
          julianday(x.updated_at)
         FROM {PROVIDER} x,json_each(x.j,'$.pendingBackgroundTasks') b {LIVE} AND b.type='object'
         ORDER BY x.provider_thread_id,b.key LIMIT {}",
        LIMIT.saturating_add(1)
    )
}

fn resumes() -> String {
    format!(
        "SELECT x.thread_id,'limit/'||coalesce(json_extract(x.j,'$.limitRecovery.requestId'),x.thread_id),
          'T3 would continue this conversation after the usage limit resets at '
          ||json_extract(x.j,'$.limitRecovery.resetAt')||'. BooCode will not continue it automatically.',
          julianday(json_extract(x.j,'$.limitRecovery.resetAt'))
         FROM (SELECT thread_id,CASE WHEN json_valid(payload_json) THEN payload_json ELSE '{{}}' END j
           FROM orchestration_v2_projection_threads) x {LIVE}
          AND json_extract(x.j,'$.limitRecovery.autoResume') IS 1
          AND julianday(json_extract(x.j,'$.limitRecovery.resetAt'))>julianday('now')
         ORDER BY x.thread_id LIMIT {}",
        LIMIT.saturating_add(1)
    )
}

/// The record reopens as paused whenever T3 reports the item open again.
const PAUSE: &str = "INSERT INTO t3_work(thread,source,kind,status,detail,updated)
 VALUES((SELECT id FROM threads WHERE source=?1),?2,?3,'paused',?4,?5)
 ON CONFLICT(thread,source,kind) DO UPDATE SET status='paused',detail=excluded.detail,
  updated=excluded.updated
 WHERE t3_work.status!='paused' OR t3_work.detail IS NOT excluded.detail";

type Seen = HashSet<(&'static str, String)>;

/// The source has the kind's table and every column its queries read.
fn usable(src: &Connection, kind: &Kind) -> Result<bool> {
    if !src.table_exists(None, kind.table)? {
        return Ok(false);
    }
    for column in kind.columns {
        if !src.column_exists(None, kind.table, column)? {
            return Ok(false);
        }
    }
    Ok(true)
}

fn open_items(src: &Connection, db: &Connection, kind: &Kind, seen: &mut Seen) -> Result<usize> {
    let mut query = src.prepare(&(kind.open)())?;
    let mut rows = query.query([])?;
    let mut save = db.prepare_cached(PAUSE)?;
    let mut count = 0usize;
    for n in 0..=LIMIT {
        let Some(row) = rows.next()? else { break };
        check(n < LIMIT, "Too many outstanding T3 records")?;
        let thread: String = row.get(0)?;
        let source: String = row.get(1)?;
        let detail: Option<String> = row.get(2)?;
        let detail = detail.unwrap_or_else(|| format!("Outstanding T3 {}", kind.name));
        let updated: Option<f64> = row.get(3)?;
        check(
            source.len() <= 4096 && detail.len() <= 65536,
            "Oversized outstanding T3 record",
        )?;
        count = count
            .saturating_add(save.execute(params![thread, source, kind.name, detail, updated])?);
        seen.insert((kind.name, source));
    }
    Ok(count)
}

/// A paused record whose source is no longer open takes T3's final status.
fn close_finished(src: &Connection, db: &Connection, kind: &Kind, seen: &Seen) -> Result<usize> {
    let mut stmt = db.prepare(&format!(
        "SELECT id,source FROM t3_work WHERE kind=? AND status='paused' ORDER BY id LIMIT {}",
        LIMIT.saturating_add(1)
    ))?;
    let paused = stmt
        .query_map([kind.name], |r| {
            Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    check(paused.len() <= LIMIT, "Too many paused T3 records")?;
    let mut lookup = match kind.status {
        Some(sql) if usable(src, kind)? => Some(src.prepare(sql)?),
        _ => None,
    };
    let mut count = 0usize;
    for (id, source) in paused {
        if seen.contains(&(kind.name, source.clone())) {
            continue;
        }
        let status = match lookup.as_mut() {
            Some(stmt) => stmt
                .query_row([&source], |r| r.get::<_, Option<String>>(0))
                .optional()?
                .flatten(),
            None => None,
        };
        let status = match status {
            Some(s) if (kind.is_open)(&s) => continue,
            Some(s) if s.len() <= 128 => s,
            _ => "closed".to_owned(),
        };
        count = count.saturating_add(db.execute(
            "UPDATE t3_work SET status=? WHERE id=? AND status='paused'",
            params![status, id],
        )?);
    }
    Ok(count)
}

/// Import open runs, requests, effects, goals, background tasks and planned
/// continuations as paused history records.
pub(super) fn outstanding(src: &Connection, db: &Connection) -> Result<usize> {
    let mut seen = Seen::new();
    let mut count = 0usize;
    for kind in &KINDS {
        if usable(src, kind)? {
            count = count.saturating_add(open_items(src, db, kind, &mut seen)?);
        }
    }
    for kind in &KINDS {
        count = count.saturating_add(close_finished(src, db, kind, &seen)?);
    }
    Ok(count)
}

const SESSIONS: &str = "SELECT x.thread_id,x.provider_thread_id,
 coalesce(json_extract(x.j,'$.nativeThreadRef.driver'),x.provider),
 json_extract(x.j,'$.nativeThreadRef.nativeId'),x.status,julianday(x.updated_at)";

fn safe_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 256
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b':'))
}

/// Describe a provider-native session and how to resume it outside P3 Code.
fn session_detail(driver: &str, native: Option<&str>, status: &str) -> (&'static str, String) {
    let name = super::preferences::provider(driver);
    let mut detail = match native {
        Some(id) if safe_id(id) => {
            let hint = match driver {
                "codex" => format!(" Resume it outside BooCode with: codex resume {id}"),
                "claudeAgent" => format!(" Resume it outside BooCode with: claude --resume {id}"),
                _ => String::new(),
            };
            format!("{name} session {id}.{hint}")
        }
        _ => format!("{name} session without a usable native ID."),
    };
    if status == "active" {
        detail.push_str(" T3 still had it open when imported.");
    }
    let state = if native.is_some_and(safe_id) {
        "resumable"
    } else {
        "unavailable"
    };
    (state, detail)
}

fn save_session(db: &Connection, row: &rusqlite::Row<'_>) -> Result<usize> {
    let thread: String = row.get(0)?;
    let source: String = row.get(1)?;
    let driver: String = row.get(2)?;
    let native: Option<String> = row.get(3)?;
    let status: String = row.get(4)?;
    let updated: Option<f64> = row.get(5)?;
    check(
        source.len() <= 4096 && driver.len() <= 128 && status.len() <= 128,
        "Oversized T3 session record",
    )?;
    let moved: bool = db.query_row(
        "SELECT EXISTS(SELECT 1 FROM t3_work WHERE kind='session' AND source=?1
          AND thread!=(SELECT id FROM threads WHERE source=?2))",
        params![source, thread],
        |r| r.get(0),
    )?;
    check(
        !moved,
        "A T3 provider session moved to another conversation. Review the source before merging",
    )?;
    let (state, detail) = session_detail(&driver, native.as_deref(), &status);
    Ok(db
        .prepare_cached(
            "INSERT INTO t3_work(thread,source,kind,status,detail,updated)
         VALUES((SELECT id FROM threads WHERE source=?1),?2,'session',?3,?4,?5)
         ON CONFLICT(thread,source,kind) DO UPDATE SET status=excluded.status,
          detail=excluded.detail,updated=excluded.updated
         WHERE (t3_work.detail IS NOT excluded.detail OR t3_work.status IS NOT excluded.status)
          AND coalesce(excluded.updated,0)>=coalesce(t3_work.updated,0)",
        )?
        .execute(params![thread, source, state, detail, updated])?)
}

/// Record provider-native sessions. They stay resumable references only.
pub(super) fn sessions(src: &Connection, db: &Connection) -> Result<usize> {
    let table = "orchestration_v2_projection_provider_threads";
    if !src.table_exists(None, table)? || !src.column_exists(None, table, "payload_json")? {
        return Ok(0);
    }
    let mut query = src.prepare(&format!(
        "{SESSIONS} FROM {PROVIDER} x {LIVE} ORDER BY x.provider_thread_id LIMIT {}",
        LIMIT.saturating_add(1)
    ))?;
    let mut rows = query.query([])?;
    let mut count = 0usize;
    for n in 0..=LIMIT {
        let Some(row) = rows.next()? else { break };
        check(n < LIMIT, "Too many T3 provider sessions")?;
        count = count.saturating_add(save_session(db, row)?);
    }
    Ok(count)
}
