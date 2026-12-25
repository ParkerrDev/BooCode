//! T3 Code's turns, folded as they were there: the prompt, the last answer,
//! and between them one closed line with the commands and the words on the way.
use super::{Content, ImportReport, archive, copies, message};
use crate::{
    Error, Result, check,
    work::{self, NOTE, Tool, ToolState},
};
use rusqlite::{Connection, OptionalExtension, params};
use serde::Deserialize;
use serde_json::Value;
use std::collections::BTreeMap;

const MAX_MESSAGES: u32 = 1_000_000;
/// Calls of one turn that get a line, the newest ones. As for turns made here.
const CALLS: u32 = 1024;
/// Calls whose command and output are kept, the newest of a turn.
const BODIES: u32 = 64;
const MAX_ITEMS: u32 = 200_000;

/// Whether this T3 Code keeps what a folded turn is made of.
pub(super) fn known(src: &Connection) -> Result<bool> {
    let columns: i64 = src.query_row(
        "SELECT (SELECT count(*) FROM pragma_table_info('orchestration_v2_projection_turn_items')
           WHERE name IN ('run_id','ordinal','payload_json'))
          +(SELECT count(*) FROM pragma_table_info('orchestration_v2_projection_runs')
           WHERE name IN ('run_id','thread_id','status','requested_at','completed_at'))
          +(SELECT count(*) FROM pragma_table_info('orchestration_v2_projection_messages')
           WHERE name='run_id')",
        [],
        |r| r.get(0),
    )?;
    Ok(columns == 9)
}

struct Line {
    id: String,
    role: String,
    run: Option<String>,
    at: Option<i64>,
    content: Content,
}

struct Run {
    status: String,
    elapsed_ms: i64,
}

impl Run {
    fn over(&self) -> bool {
        matches!(
            self.status.as_str(),
            "completed" | "failed" | "interrupted" | "cancelled"
        )
    }
}

fn runs(src: &Connection, thread: &str) -> Result<BTreeMap<String, Run>> {
    let mut stmt = src.prepare_cached(
        "SELECT run_id,status,CAST(coalesce(max(0,round((julianday(completed_at)-julianday(requested_at))*86400000.0)),0) AS INTEGER)
         FROM orchestration_v2_projection_runs WHERE thread_id=? LIMIT 100000",
    )?;
    let rows = stmt.query_map([thread], |r| {
        Ok((
            r.get(0)?,
            Run {
                status: r.get(1)?,
                elapsed_ms: r.get(2)?,
            },
        ))
    })?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

fn lines(src: &Connection, thread: &str, report: &mut ImportReport) -> Result<Vec<Line>> {
    let mut stmt = src.prepare_cached(
        "SELECT message_id,role,run_id,unixepoch(created_at),payload_json,streaming
         FROM orchestration_v2_projection_messages
         WHERE thread_id=? AND role IN ('user','assistant') ORDER BY created_at,rowid LIMIT ?",
    )?;
    let mut rows = stmt.query(params![thread, MAX_MESSAGES.saturating_add(1)])?;
    let mut lines = Vec::new();
    for seen in 0..=MAX_MESSAGES {
        let Some(row) = rows.next()? else { break };
        check(seen < MAX_MESSAGES, "Too many messages in an import thread")?;
        let raw = row
            .get_ref(4)?
            .as_str()
            .map_err(|e| Error::Invalid(e.to_string()))?;
        check(raw.len() <= 4_194_304, "Message payload exceeds 4 MiB")?;
        let content: Content = serde_json::from_str(raw)?;
        if row.get::<_, bool>(5)? || content.empty() {
            report.incomplete = report.incomplete.saturating_add(1);
            continue;
        }
        lines.push(Line {
            id: row.get(0)?,
            role: row.get(1)?,
            run: row.get(2)?,
            at: row.get(3)?,
            content,
        });
    }
    Ok(lines)
}

fn here(db: &Connection, message: &str) -> Result<bool> {
    Ok(db
        .prepare_cached("SELECT EXISTS(SELECT 1 FROM messages WHERE source=?)")?
        .query_row([message], |r| r.get(0))?)
}

/// Whether the turn this belongs to was taken back.
fn undone(runs: &BTreeMap<String, Run>, line: &Line) -> bool {
    let run = line.run.as_ref().and_then(|run| runs.get(run));
    run.is_some_and(|run| run.status == "rolled_back")
}

/// Whether every one of the person's threads is here with all they wrote in
/// it. `src` must show only their own threads.
pub(super) fn complete(src: &Connection, db: &Connection) -> Result<bool> {
    let ids = src
        .prepare(
            "SELECT t.thread_id FROM orchestration_v2_projection_threads t
             JOIN projection_projects p USING(project_id)
             WHERE t.deleted_at IS NULL AND p.deleted_at IS NULL LIMIT 4097",
        )?
        .query_map([], |r| r.get(0))?
        .collect::<rusqlite::Result<Vec<String>>>()?;
    let whole = known(src)?;
    for id in &ids {
        let kept: bool = db
            .prepare_cached(
                "SELECT EXISTS(SELECT 1 FROM threads WHERE source=?1
                  OR id=(SELECT thread FROM t3_copies WHERE there=?1))",
            )?
            .query_row([id], |r| r.get(0))?;
        if !kept || !whole {
            return Ok(false);
        }
        let runs = runs(src, id)?;
        let made = copies::made(db, id)?;
        for line in lines(src, id, &mut ImportReport::default())? {
            if made && copies::sent(id, &line.id) {
                continue;
            }
            if line.role == "user" && !undone(&runs, &line) && !here(db, &line.id)? {
                return Ok(false);
            }
        }
    }
    Ok(true)
}

/// The prompt and the answer of each turn that is over. A turn whose words on
/// the way are here already, from an earlier import, stays as it is.
fn folded(
    db: &Connection,
    runs: &BTreeMap<String, Run>,
    lines: &[Line],
) -> Result<BTreeMap<String, (String, String)>> {
    let mut turns: BTreeMap<String, (Option<String>, Vec<&Line>)> = BTreeMap::new();
    for line in lines {
        let Some(run) = line
            .run
            .as_ref()
            .filter(|id| runs.get(*id).is_some_and(Run::over))
        else {
            continue;
        };
        let turn = turns.entry(run.clone()).or_default();
        if line.role == "user" {
            turn.0.get_or_insert_with(|| line.id.clone());
        } else {
            turn.1.push(line);
        }
    }
    let mut done = BTreeMap::new();
    for (run, (prompt, answers)) in turns {
        let (Some(prompt), Some((last, before))) = (prompt, answers.split_last()) else {
            continue;
        };
        let mut old = false;
        for line in before {
            old = old || here(db, &line.id)?;
        }
        if !old {
            done.insert(run, (prompt, last.id.clone()));
        }
    }
    Ok(done)
}

/// Bring one thread over. Turns that were taken back in T3 stay out, and so
/// do those still going there unless `open` asks for them: half a turn would
/// never be folded.
pub(super) fn thread(
    src: &Connection,
    db: &Connection,
    (key, id, open): (&str, i64, bool),
    files: &archive::Files,
    report: &mut ImportReport,
) -> Result<()> {
    let runs = runs(src, key)?;
    let mut lines = lines(src, key, report)?;
    if copies::made(db, key)? {
        lines.retain(|line| !copies::sent(key, &line.id));
    }
    lines.retain(|line| {
        let run = line.run.as_ref().and_then(|run| runs.get(run));
        !undone(&runs, line) && (open || run.is_none_or(Run::over))
    });
    let folded = folded(db, &runs, &lines)?;
    let mut kept: BTreeMap<&str, i64> = BTreeMap::new();
    for line in &lines {
        let turn = line.run.as_ref().and_then(|run| folded.get(run));
        if line.role == "assistant" && turn.is_some_and(|(_, reply)| *reply != line.id) {
            continue;
        }
        let body = line.content.text.as_deref().unwrap_or_default();
        let (saved, fresh) = message(db, id, &line.id, &line.role, body)?;
        report.imported = report.imported.saturating_add(usize::from(fresh));
        db.prepare_cached(
            "INSERT OR IGNORE INTO message_times(message,at) SELECT ?1,?2 WHERE ?2 IS NOT NULL",
        )?
        .execute(params![saved, line.at])?;
        let attached = line.content.attachments.as_deref().unwrap_or_default();
        files.store(db, saved, attached, report)?;
        kept.insert(&line.id, saved);
    }
    for (run, (prompt, reply)) in &folded {
        if let (Some(prompt), Some(answer), Some(ran)) = (
            kept.get(prompt.as_str()),
            kept.get(reply.as_str()),
            runs.get(run),
        ) {
            let turn = Turn {
                thread: id,
                name: name(run),
                elapsed_ms: ran.elapsed_ms.min(i64::from(u32::MAX)),
                messages: (*prompt, *answer),
            };
            turn.save(src, db, (key, run, reply))?;
        }
    }
    Ok(())
}

/// Turns here have a name of 32 hex digits.
fn name(run: &str) -> String {
    let mut name = blake3::hash(run.as_bytes()).to_hex().to_string();
    name.truncate(32);
    name
}

struct Turn {
    thread: i64,
    name: String,
    elapsed_ms: i64,
    messages: (i64, i64),
}

impl Turn {
    fn save(&self, src: &Connection, db: &Connection, from: (&str, &str, &str)) -> Result<()> {
        let taken: Option<i64> = db
            .query_row(
                "SELECT 1 FROM reply_turns WHERE turn=?1 OR prompt=?2 OR reply=?3 LIMIT 1",
                params![self.name, self.messages.0, self.messages.1],
                |r| r.get(0),
            )
            .optional()?;
        if taken.is_some() {
            return Ok(());
        }
        let (rows, calls) = done(src, from)?;
        db.execute(
            "INSERT INTO reply_turns(turn,thread,prompt,reply,elapsed_ms,tools) VALUES(?,?,?,?,?,?)",
            params![
                self.name,
                self.thread,
                self.messages.0,
                self.messages.1,
                self.elapsed_ms,
                calls
            ],
        )?;
        for row in rows.iter().rev() {
            self.line(db, row)?;
        }
        Ok(())
    }

    fn line(&self, db: &Connection, (tool, updated): &(Tool, String)) -> Result<()> {
        let source = format!("local:{}:{}", self.name, tool.number.saturating_sub(1));
        db.prepare_cached(
            "INSERT INTO activity(thread,source,kind,status,title,updated) VALUES(?,?,'tool_call',?,?,?)",
        )?
        .execute(params![self.thread, source, tool.state.stored(), tool.name, updated])?;
        let id = db.last_insert_rowid();
        db.prepare_cached(
            "INSERT INTO tool_details(activity,detail,elapsed_ms,number) VALUES(?,?,?,?)",
        )?
        .execute(params![id, tool.detail, tool.elapsed_ms, tool.number])?;
        work::keep(db, id, &tool.body)
    }
}

/// What a turn did, the newest first, and how many calls it made in all.
fn done(
    src: &Connection,
    (thread, run, reply): (&str, &str, &str),
) -> Result<(Vec<(Tool, String)>, u32)> {
    let mut stmt = src.prepare_cached(
        "SELECT type,status,payload_json,updated_at FROM orchestration_v2_projection_turn_items
         WHERE thread_id=? AND run_id=? AND type IN ('command_execution','dynamic_tool',
          'file_change','web_search','file_search','subagent','todo_list','assistant_message')
         ORDER BY ordinal DESC LIMIT ?",
    )?;
    let mut rows = stmt.query(params![thread, run, MAX_ITEMS])?;
    let (mut found, mut calls) = (Vec::new(), 0_u32);
    for _ in 0..MAX_ITEMS {
        let Some(row) = rows.next()? else { break };
        let kind: String = row.get(0)?;
        let note = kind == "assistant_message";
        if !note {
            calls = calls.saturating_add(1);
            if calls > CALLS {
                continue;
            }
        }
        let raw = row
            .get_ref(2)?
            .as_str()
            .map_err(|e| Error::Invalid(e.to_string()))?;
        let state = state(&row.get::<_, String>(1)?);
        if let Some(tool) = read(&kind, state, raw, reply, note || calls <= BODIES)? {
            found.push((tool, row.get(3)?));
        }
    }
    let total = found.len();
    for (index, (tool, _)) in found.iter_mut().enumerate() {
        tool.number = u32::try_from(total.saturating_sub(index)).unwrap_or(u32::MAX);
    }
    Ok((found, calls))
}

fn state(status: &str) -> ToolState {
    match status {
        "completed" => ToolState::Completed,
        "failed" => ToolState::Failed,
        "declined" | "denied" => ToolState::Declined,
        _ => ToolState::Interrupted,
    }
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
struct Item {
    message_id: String,
    text: String,
    title: Option<String>,
    tool_name: Option<String>,
    input: Value,
    output: Value,
    file_name: String,
    diff_str: Option<String>,
    operation: Option<String>,
    patterns: Vec<String>,
    pattern: Option<String>,
    prompt: String,
    result: Option<String>,
    steps: Value,
    exit_code: Option<i64>,
    started_at: Option<String>,
    completed_at: Option<String>,
}

fn read(kind: &str, state: ToolState, raw: &str, reply: &str, whole: bool) -> Result<Option<Tool>> {
    let item: Item = serde_json::from_str(raw)?;
    if kind == "assistant_message" && (item.message_id == reply || item.text.trim().is_empty()) {
        return Ok(None);
    }
    let named = |name: &str, detail: &str| Tool::new(name, state).describe(detail);
    let title = item.title.as_deref().unwrap_or_default();
    let asked = work::asked(&item.input);
    let mut tool = match kind {
        "assistant_message" => named(NOTE, work::first_line(&item.text)).carry("", &item.text),
        "command_execution" => {
            let exit = item.exit_code.map(|code| format!("Exit {code}"));
            named("Bash", exit.as_deref().unwrap_or_default())
                .carry(&asked, &work::answered(&item.output))
        }
        "file_change" => {
            let made = item.operation.as_deref() == Some("create");
            let leaf = item.file_name.rsplit('/').next().unwrap_or_default();
            named(if made { "Write" } else { "Edit" }, leaf)
                .carry(&item.file_name, "")
                .changed(item.diff_str.as_deref().unwrap_or_default())
        }
        "web_search" => named("WebSearch", "").carry(&item.patterns.join("\n"), ""),
        "file_search" => named("Grep", "").carry(item.pattern.as_deref().unwrap_or(title), ""),
        "subagent" => {
            named("Agent", title).carry(&item.prompt, item.result.as_deref().unwrap_or_default())
        }
        "todo_list" => named("TodoWrite", "")
            .carry(&work::asked(&serde_json::json!({"todos": item.steps})), ""),
        _ => {
            let name = item.tool_name.as_deref().unwrap_or(title);
            named(name, "").carry(&asked, &work::answered(&item.output))
        }
    };
    tool.elapsed_ms = took(item.started_at.as_deref(), item.completed_at.as_deref());
    if kind == "assistant_message" {
        tool.elapsed_ms = None;
    }
    if !whole {
        tool.body.output.clear();
    }
    Ok(Some(tool))
}

fn took(from: Option<&str>, to: Option<&str>) -> Option<u32> {
    let at = |text: &str| {
        time::OffsetDateTime::parse(text, &time::format_description::well_known::Rfc3339)
            .ok()
            .map(time::OffsetDateTime::unix_timestamp_nanos)
    };
    let gap = at(to?)?.checked_sub(at(from?)?)?;
    u32::try_from(gap / 1_000_000).ok()
}
