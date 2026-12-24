//! Replay synthetic saved activity through the original desktop store.
use anyhow::{Context, Result, ensure};
use omarchycode::Store;
use rusqlite::{Connection, functions::FunctionFlags, params};
use std::io::{self, Read};

type Details = (String, Option<u32>, u32);
type Event = (i64, i64, String, String, String, String, Option<Details>);
type Record = (String, u32, u32, u32, Vec<Event>);

fn populate(db: &mut Connection, thread: i64, record: &Record) -> Result<()> {
    let (turn, elapsed, total, issues, events) = record;
    ensure!(events.len() <= 2048 && *issues <= *total);
    let tx = db.transaction()?;
    tx.execute(
        "INSERT INTO messages(thread,role,body) VALUES(?,'user','question')",
        [thread],
    )?;
    let prompt = tx.last_insert_rowid();
    tx.execute(
        "INSERT INTO messages(thread,role,body) VALUES(?,'assistant','answer')",
        [thread],
    )?;
    tx.execute(
        "INSERT INTO reply_turns(turn,thread,prompt,reply,elapsed_ms,tools) VALUES(?,?,?,?,?,?)",
        params![turn, thread, prompt, tx.last_insert_rowid(), elapsed, total],
    )?;
    tx.execute(
        "INSERT INTO turn_issues(turn,problems) VALUES(?,?)",
        params![turn, issues],
    )?;
    for (id, owner, source, kind, status, name, details) in events {
        tx.execute(
            "INSERT INTO activity(id,thread,source,kind,status,title,updated) VALUES(?,?,?,?,?,?,'')",
            params![id, owner, source, kind, status, name],
        )?;
        if let Some((detail, ms, number)) = details {
            tx.execute(
                "INSERT INTO tool_details(activity,detail,elapsed_ms,number) VALUES(?,?,?,?)",
                params![id, detail, ms, number],
            )?;
        }
    }
    tx.commit()?;
    Ok(())
}

fn main() -> Result<()> {
    let record: Record = serde_json::from_reader(io::stdin().lock().take(1_048_576))?;
    let dir = tempfile::tempdir()?;
    let store = Store::at(dir.path())?;
    let thread = store.thread(1, "Codex", None)?;
    let other = store.thread(1, "Codex", None)?;
    ensure!((thread, other) == (1, 2));
    let mut db = Connection::open(dir.path().join("state.db"))?;
    db.create_scalar_function("reusable", 1, FunctionFlags::SQLITE_UTF8, |ctx| {
        Ok(ctx
            .get_raw(0)
            .as_str()
            .is_ok_and(|text| omarchycode::validate_body(text).is_ok()))
    })?;
    populate(&mut db, thread, &record)?;
    let (messages, _) = store.desktop_page(thread, None)?;
    let work = messages
        .last()
        .and_then(|m| m.work.as_ref())
        .context("Missing saved work")?;
    let tools = store.reply_tools(thread, &work.turn)?;
    ensure!(tools.len() <= 64);
    let calls: Vec<_> = tools
        .iter()
        .map(|tool| {
            (
                tool.number,
                format!("{:?}", tool.state),
                tool.elapsed_ms,
                &tool.name,
                &tool.detail,
            )
        })
        .collect();
    serde_json::to_writer(
        io::stdout().lock(),
        &(&work.turn, work.elapsed_ms, work.tools, work.issues, calls),
    )?;
    Ok(())
}
